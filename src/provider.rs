use serde_json::{json, Value};
use tokio::{io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines}, process::{Child, ChildStdin, ChildStdout, Command}, time::{timeout, Duration}};
use std::process::Stdio;

type R<T> = Result<T, String>;
struct Codex { _child: Child, input: ChildStdin, output: Lines<BufReader<ChildStdout>>, next: u64 }
impl Codex {
    async fn start() -> R<Self> {
        let work = std::env::temp_dir();
        let mut cmd = Command::new("codex");
        cmd.args(["app-server", "-c", "model_provider=\"openai\""])
            .current_dir(work).env_remove("OPENAI_API_KEY").env_remove("CODEX_API_KEY").env_remove("CODEX_ACCESS_TOKEN").env_remove("XAI_API_KEY").env_remove("GROK_API_KEY").env_remove("OMNI_LOCAL_TOKEN").env_remove("OMNI_VAULT_PASSPHRASE")
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
        let mut child = cmd.spawn().map_err(|_| "Install the official Codex CLI first".to_string())?;
        let input = child.stdin.take().ok_or("No stdin")?;
        let output = BufReader::new(child.stdout.take().ok_or("No stdout")?).lines();
        let mut c = Self { _child: child, input, output, next: 1 };
        c.call("initialize", json!({"clientInfo":{"name":"omni","version":env!("CARGO_PKG_VERSION")}})).await?;
        c.send(json!({"method":"initialized","params":{}})).await?;
        Ok(c)
    }
    async fn send(&mut self, value: Value) -> R<()> {
        let mut bytes = value.to_string().into_bytes(); bytes.push(b'\n');
        self.input.write_all(&bytes).await.map_err(|_| "Codex transport write failed".into())
    }
    async fn recv(&mut self) -> R<Value> {
        loop {
            let line = self.output.next_line().await.map_err(|_| "Codex transport read failed")?.ok_or("Codex disconnected")?;
            if let Ok(v) = serde_json::from_str::<Value>(&line) { return Ok(v); }
        }
    }
    async fn call(&mut self, method: &str, params: Value) -> R<Value> {
        let id = self.next; self.next += 1;
        self.send(json!({"id":id,"method":method,"params":params})).await?;
        loop {
            let v = self.recv().await?;
            if v.get("method").is_some() && v.get("id").is_some() {
                return Err("Unexpected provider approval request; stopped safely".into());
            }
            if v["id"].as_u64() == Some(id) {
                if v.get("error").is_some() { return Err(format!("Codex rejected {method}")); }
                return Ok(v["result"].clone());
            }
        }
    }
    async fn subscription(&mut self) -> R<Value> {
        let a = self.call("account/read", json!({"refreshToken":false})).await?;
        if a["account"]["type"] != "chatgpt" { return Err("ChatGPT subscription login required; API keys are not accepted".into()); }
        Ok(json!({"authenticated":true,"billing_mode":"subscription","plan":a["account"]["planType"]}))
    }
}
pub async fn status() -> R<Value> {
    timeout(Duration::from_secs(15), async { Codex::start().await?.subscription().await })
        .await.map_err(|_| "Provider timed out")?
}
pub async fn quota() -> R<Value> {
    timeout(Duration::from_secs(20), async {
        let mut c = Codex::start().await?;
        c.subscription().await?;
        let v = c.call("account/rateLimits/read", json!({})).await?;
        Ok(json!({"rateLimits":v["rateLimits"],"rateLimitsByLimitId":v["rateLimitsByLimitId"]}))
    }).await.map_err(|_| "Provider timed out")?
}
pub async fn generate(prompt: &str) -> R<(Vec<u8>, &'static str)> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    if prompt.trim().is_empty() || prompt.len() > 16000 { return Err("Invalid prompt".into()); }
    timeout(Duration::from_secs(600), async {
        let work = tempfile::tempdir().map_err(|_| "Cannot create isolated workspace")?;
        let mut c = Codex::start().await?;
        c.subscription().await?;
        let thread = c.call("thread/start", json!({"cwd":work.path(),"ephemeral":true,"approvalPolicy":"never","sandbox":"read-only","modelProvider":"openai"})).await?;
        let id = thread["thread"]["id"].as_str().ok_or("Missing thread id")?;
        c.call("turn/start", json!({"threadId":id,"input":[{"type":"text","text":format!("Use only the native image generation tool to produce one image. Do not run shell commands, read files, or use other tools. Image description:\n{prompt}")}]})).await?;
        let mut image = None;
        loop {
            let v = c.recv().await?;
            if v.get("method").is_some() && v.get("id").is_some() { return Err("Unexpected provider approval request; stopped safely".into()); }
            if v["params"]["threadId"].as_str() != Some(id) { continue; }
            if v["method"] == "item/completed" && v["params"]["item"]["type"] == "imageGeneration" {
                if let Some(data) = v["params"]["item"]["result"].as_str() {
                    if data.len() > 48 * 1024 * 1024 { return Err("Image exceeds local size limit".into()); }
                    if let Ok(bytes) = STANDARD.decode(data) { image = Some(bytes); }
                }
            }
            if v["method"] == "turn/completed" {
                if v["params"]["turn"]["status"] != "completed" { return Err("Generation did not complete".into()); }
                let bytes = image.ok_or("Provider returned no native image bytes")?;
                let mime = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") { "image/png" }
                    else if bytes.starts_with(b"\xff\xd8\xff") { "image/jpeg" }
                    else if bytes.starts_with(b"RIFF") && bytes.get(8..12)==Some(b"WEBP") { "image/webp" }
                    else { return Err("Unsupported image data".into()); };
                return Ok((bytes,mime));
            }
        }
    }).await.map_err(|_| "Generation timed out")?
}
