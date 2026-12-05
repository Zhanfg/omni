mod provider;
use axum::{Router, Json, extract::{State, Request, Path}, http::{StatusCode, header}, middleware::{self, Next}, response::{IntoResponse, Response}, routing::{get, post}};
use serde_json::{json, Value};
use std::{path::PathBuf, sync::Arc};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use uuid::Uuid;
#[derive(Clone)]
struct App { token: Arc<String>, dir: PathBuf, gate: Arc<tokio::sync::Semaphore> }
fn err(code: StatusCode, s: impl Into<String>) -> Response { (code, Json(json!({"error":s.into()}))).into_response() }
fn providers() -> Value { json!({"providers":[{"id":"openai","adapter":"codex-app-server","capabilities":["image.generate"],"verification":"experimental"},{"id":"grok","capabilities":[],"status":"not_implemented"}]}) }
fn home() -> Result<PathBuf,String> {
    let p = std::env::var_os("OMNI_HOME").map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(|p|PathBuf::from(p).join(".omni")))
        .ok_or("No home directory")?;
    if !p.is_absolute() { return Err("OMNI_HOME must be absolute".into()); }
    std::fs::create_dir_all(&p).map_err(|_|"Cannot create data directory")?;
    #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; std::fs::set_permissions(&p,std::fs::Permissions::from_mode(0o700)).map_err(|_|"Cannot secure data directory")?; }
    Ok(p)
}
async fn image(app: &App, v: Value) -> Result<Value,String> {
    if v.get("provider").is_some_and(|x|x.as_str()!=Some("openai")) || v.get("billing_mode").is_some_and(|x|x.as_str()!=Some("subscription")) { return Err("Unsupported provider or billing mode".into()); }
    let prompt = v["prompt"].as_str().ok_or("prompt required")?;
    let _permit = app.gate.try_acquire().map_err(|_|"Another generation is running")?;
    let (bytes,mime) = provider::generate(prompt).await?;
    let id = Uuid::new_v4().to_string();
    let ext = match mime { "image/png"=>"png", "image/jpeg"=>"jpg", _=>"webp" };
    let name = format!("{id}.{ext}");
    let path = app.dir.join(&name);
    let mut opts=tokio::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)] { opts.mode(0o600); }
    let mut file=opts.open(&path).await.map_err(|_|"Cannot create image")?;
    file.write_all(&bytes).await.map_err(|_|"Cannot write image")?;
    Ok(json!({"id":name,"mime_type":mime,"path":path,"bytes":bytes.len(),"billing_mode":"subscription","provider":"openai"}))
}
async fn auth(State(s): State<App>, request: Request, next: Next) -> Response {
    if request.headers().contains_key(header::ORIGIN) { return err(StatusCode::FORBIDDEN,"Browser origin denied"); }
    let host = request.headers().get(header::HOST).and_then(|x|x.to_str().ok()).unwrap_or("");
    if host != "127.0.0.1:18360" { return err(StatusCode::FORBIDDEN,"Loopback host required"); }
    let expected = format!("Bearer {}",s.token);
    if request.headers().get(header::AUTHORIZATION).and_then(|x|x.to_str().ok()) != Some(expected.as_str()) { return err(StatusCode::UNAUTHORIZED,"Local bearer token required"); }
    next.run(request).await
}
async fn result(r:Result<Value,String>)->Response { match r { Ok(v)=>Json(v).into_response(), Err(e)=>err(StatusCode::BAD_REQUEST,e) } }
async fn read_asset(s:&App,id:&str)->Result<(Vec<u8>, &'static str),String> {
    let (uuid,ext)=id.split_once('.').ok_or("Unknown asset")?;
    Uuid::parse_str(uuid).map_err(|_|"Unknown asset")?;
    let mime=match ext {"png"=>"image/png","jpg"=>"image/jpeg","webp"=>"image/webp",_=>return Err("Unknown asset".into())};
    let p=s.dir.join(id);
    let meta=tokio::fs::symlink_metadata(&p).await.map_err(|_|"Unknown asset")?;
    if !meta.is_file() || meta.len()>36*1024*1024 {return Err("Unknown or oversized asset".into());}
    let bytes=tokio::fs::read(p).await.map_err(|_|"Unknown asset")?;
    Ok((bytes,mime))
}
async fn asset(State(s):State<App>,Path(id):Path<String>)->Response {
    match read_asset(&s,&id).await {Ok((b,mime))=>([(header::CONTENT_TYPE,mime)],b).into_response(),Err(e)=>err(StatusCode::NOT_FOUND,e)}
}
fn rpc(id:Value,r:Value)->Value {json!({"jsonrpc":"2.0","id":id,"result":r})}
async fn mcp(app:App) -> Result<(),String> {
    let mut lines=BufReader::new(tokio::io::stdin()).lines(); let mut out=tokio::io::stdout();
    while let Some(line)=lines.next_line().await.map_err(|_|"stdin error")? {
        let v:Value=match serde_json::from_str(&line) {Ok(v)=>v,Err(_)=>{out.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":null,\"error\":{\"code\":-32700,\"message\":\"Parse error\"}}\n").await.map_err(|_|"stdout error")?;continue}};
        let Some(id)=v.get("id").cloned() else {continue};
        let res=match v["method"].as_str().unwrap_or("") {
            "initialize"=>rpc(id,json!({"protocolVersion":"2025-06-18","capabilities":{"tools":{}},"serverInfo":{"name":"omni","version":env!("CARGO_PKG_VERSION")}})),
            "ping"=>rpc(id,json!({})),
            "tools/list"=>rpc(id,json!({"tools":[
                {"name":"provider_list","description":"List local provider adapters","inputSchema":{"type":"object"}},
                {"name":"provider_status","description":"Check ChatGPT subscription status","inputSchema":{"type":"object"}},
                {"name":"provider_quota","description":"Read Codex rate limits","inputSchema":{"type":"object"}},
                {"name":"asset_read","description":"Read an existing image asset up to 4 MiB as MCP image content","inputSchema":{"type":"object","properties":{"id":{"type":"string"}},"required":["id"]}},
                {"name":"image_generate","description":"Generate one image using signed-in ChatGPT subscription (experimental)","inputSchema":{"type":"object","properties":{"prompt":{"type":"string"},"provider":{"type":"string","enum":["openai"]}},"required":["prompt"]}}
            ]})),
            "tools/call"=>{
                let args=v["params"]["arguments"].clone();
                let name=v["params"]["name"].as_str().unwrap_or("");
                if name=="asset_read" {
                    let response=match read_asset(&app,args["id"].as_str().unwrap_or("")).await {
                        Ok((b,mime)) if b.len()<=4*1024*1024=>{
                            use base64::{Engine,engine::general_purpose::STANDARD};
                            rpc(id,json!({"content":[{"type":"image","data":STANDARD.encode(b),"mimeType":mime}]}))
                        },
                        Ok(_)=>rpc(id,json!({"isError":true,"content":[{"type":"text","text":"Image exceeds 4 MiB; use the local asset path"}]})),
                        Err(e)=>rpc(id,json!({"isError":true,"content":[{"type":"text","text":e}]}))
                    };
                    out.write_all(format!("{response}\n").as_bytes()).await.map_err(|_|"stdout error")?;out.flush().await.map_err(|_|"stdout error")?;continue;
                }
                let r=match name {
                    "provider_list"=>Ok(providers()),"provider_status"=>provider::status().await,"provider_quota"=>provider::quota().await,
                    "image_generate"=>image(&app,args).await,_=>Err("Unknown tool".into())
                };
                match r {Ok(x)=>rpc(id,json!({"content":[{"type":"text","text":x.to_string()}],"structuredContent":x})),Err(e)=>rpc(id,json!({"isError":true,"content":[{"type":"text","text":e}]}))}
            },
            _=>json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Method not found"}})
        };
        out.write_all(format!("{res}\n").as_bytes()).await.map_err(|_|"stdout error")?;out.flush().await.map_err(|_|"stdout error")?;
    } Ok(())
}
#[tokio::main]
async fn main() -> Result<(),String> {
    let command=std::env::args().nth(1).unwrap_or_else(||"help".into());
    if command=="--version" {println!("omni {}",env!("CARGO_PKG_VERSION"));return Ok(())}
    if command=="login" || command=="logout" {
        if std::env::args().nth(2).as_deref()!=Some("openai") {return Err("Only openai supported".into())}
        let mut cmd=tokio::process::Command::new("codex");cmd.arg(command).env_remove("OPENAI_API_KEY").env_remove("CODEX_API_KEY");
        let s=cmd.status().await.map_err(|_|"Install official Codex CLI first")?;return if s.success(){Ok(())}else{Err("Official client exited with error".into())}
    }
    if !["serve","mcp","status","quota","doctor"].contains(&command.as_str()) {println!("OMNI: serve | mcp | login openai | logout openai | status | quota | doctor | --version");return Ok(())}
    let app=App{token:Arc::new(String::new()),dir:home()?,gate:Arc::new(tokio::sync::Semaphore::new(1))};
    match command.as_str() {
        "mcp"=>mcp(app).await,
        "status"|"doctor"=>{println!("{}",provider::status().await?);Ok(())},
        "quota"=>{println!("{}",provider::quota().await?);Ok(())},
        "serve"=>{
            let token=std::env::var("OMNI_LOCAL_TOKEN").map_err(|_|"Set OMNI_LOCAL_TOKEN to a random local secret (at least 32 characters)")?;
            if token.len()<32 {return Err("Local secret too short".into())}
            let app=App{token:Arc::new(token),..app};
            let router=Router::new()
                .route("/health",get(||async{Json(json!({"ok":true}))}))
                .route("/v1/providers",get(||async{Json(providers())}))
                .route("/v1/auth/status",get(||async{result(provider::status().await).await}))
                .route("/v1/quota",get(||async{result(provider::quota().await).await}))
                .route("/v1/images/generations",post(|State(s):State<App>,Json(v):Json<Value>|async move{result(image(&s,v).await).await}))
                .route("/v1/assets/{id}",get(asset))
                .layer(middleware::from_fn_with_state(app.clone(),auth)).with_state(app);
            let listener=tokio::net::TcpListener::bind("127.0.0.1:18360").await.map_err(|_|"Cannot bind local port")?;
            eprintln!("OMNI listening on 127.0.0.1:18360");
            axum::serve(listener,router).await.map_err(|_|"REST server failed".into())
        },_=>Ok(())
    }
}
#[cfg(test)]
mod tests {use super::*; #[test] fn provider_registry(){assert_eq!(providers()["providers"][0]["id"],"openai");} #[test] fn rpc_id(){assert_eq!(rpc(json!(7),json!({}))["id"],7);}}
