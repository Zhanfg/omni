//! Official CLI authentication and non-generating ACP status probe.
use serde_json::{json,Value};
use std::process::Stdio;
use tokio::{io::{AsyncBufReadExt,AsyncWriteExt,BufReader},process::Command,time::{timeout,Duration}};
fn command(provider:&str)->Result<Command,String>{
    let bin=match provider{"openai"=>"codex","grok"=>"grok",_=>return Err("Unsupported official CLI".into())};
    let mut c=Command::new(bin);
    for key in ["OPENAI_API_KEY","CODEX_API_KEY","CODEX_ACCESS_TOKEN","XAI_API_KEY","GROK_API_KEY","OMNI_LOCAL_TOKEN","OMNI_VAULT_PASSPHRASE","OMNI_OAUTH_ALLOWED_TOOLS","OMNI_MEDIA_MAP"]{c.env_remove(key);}
    c.kill_on_drop(true);
    Ok(c)
}
pub async fn interactive(provider:&str,verb:&str,device:bool)->Result<(),String>{
    let mut c=command(provider)?;
    match (provider,verb,device){
        ("grok","login",true)=>{c.args(["login","--device-auth"]);},
        ("openai","login",true)=>{c.args(["login","--device-auth"]);},
        (_,"login",false)=>{c.arg("login");},
        (_,"logout",false)=>{c.arg("logout");},
        ("grok","interactive",false)=>{},
        _=>return Err("Unsupported CLI operation or flag".into())
    }
    let s=c.status().await.map_err(|_|"Install the official provider CLI on this device")?;
    if s.success(){Ok(())}else{Err("Official CLI operation failed".into())}
}
async fn grok_status()->Result<Value,String>{
    let mut c=command("grok")?;
    let cwd=tempfile::tempdir().map_err(|_|"Cannot create isolated CLI workspace")?;
    let mut child=c.args(["--no-auto-update","agent","stdio"]).current_dir(cwd.path())
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_|"Install the official Grok CLI")?;
    let mut input=child.stdin.take().ok_or("Missing CLI input")?;
    let mut lines=BufReader::new(child.stdout.take().ok_or("Missing CLI output")?).lines();
    async fn send(w:&mut tokio::process::ChildStdin,v:Value)->Result<(),String>{
        w.write_all(format!("{v}\n").as_bytes()).await.map_err(|_|"CLI disconnected".to_owned())
    }
    async fn response(r:&mut tokio::io::Lines<BufReader<tokio::process::ChildStdout>>,id:u64)->Result<Value,String>{
        for _ in 0..128{
            let line=r.next_line().await.map_err(|_|"CLI read failed")?.ok_or("CLI disconnected")?;
            if line.len()>1024*1024{return Err("CLI message too large".into())}
            let Ok(v)=serde_json::from_str::<Value>(&line) else{continue};
            if v.get("method").is_some()&&v.get("id").is_some(){return Err("Unexpected CLI approval request; stopped".into())}
            if v["id"].as_u64()==Some(id){
                if v.get("error").is_some(){return Err("Official CLI authentication rejected".into())}
                return Ok(v["result"].clone())
            }
        }
        Err("No CLI response".into())
    }
    send(&mut input,json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":1,"clientCapabilities":{"fs":{"readTextFile":false,"writeTextFile":false},"terminal":false}}})).await?;
    let init=response(&mut lines,1).await?;
    let cached=init["authMethods"].as_array().is_some_and(|a|a.iter().any(|v|v["id"]=="cached_token"));
    if !cached{return Err("Cached-token authentication unavailable; run omni login grok locally".into())}
    send(&mut input,json!({"jsonrpc":"2.0","id":2,"method":"authenticate","params":{"methodId":"cached_token","_meta":{"headless":true}}})).await?;
    response(&mut lines,2).await?;
    Ok(json!({"channel":"grok.build","authentication":"official_cli_cached_token_accepted","generation_verified":false,"billing_verified":false}))
}
pub async fn status(provider:&str)->Result<Value,String>{
    match provider{
        "openai"=>crate::provider::status().await,
        "grok"=>timeout(Duration::from_secs(25),grok_status()).await.map_err(|_|"Official CLI status probe timed out")?,
        _=>Err("Unsupported official CLI".into())
    }
}
