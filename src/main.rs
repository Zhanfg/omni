mod provider;
mod cli;
mod bridge;
mod jobs;
mod media;
mod route;
use axum::{Router, Json, extract::{State, Request, Path}, http::{StatusCode, header}, middleware::{self, Next}, response::{IntoResponse, Response}, routing::{get, post}};
use serde_json::{json, Value};
use std::{path::PathBuf, sync::Arc};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
#[derive(Clone)]
struct App { token: Arc<String>, dir: PathBuf, gate: Arc<tokio::sync::Semaphore>, bridge: bridge::Bridge, jobs: jobs::Jobs }
fn err(code: StatusCode, s: impl Into<String>) -> Response { (code, Json(json!({"error":s.into()}))).into_response() }
fn providers() -> Value {
    serde_json::from_str(include_str!("../providers/catalog.json")).expect("valid compiled provider catalog")
}
fn home() -> Result<PathBuf,String> {
    let p = std::env::var_os("OMNI_HOME").map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(|p|PathBuf::from(p).join(".omni")))
        .ok_or("No home directory")?;
    if !p.is_absolute() { return Err("OMNI_HOME must be absolute".into()); }
    std::fs::create_dir_all(&p).map_err(|_|"Cannot create data directory")?;
    #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; std::fs::set_permissions(&p,std::fs::Permissions::from_mode(0o700)).map_err(|_|"Cannot secure data directory")?; }
    Ok(p)
}
async fn codex_image(app: &App, v: Value) -> Result<Value,String> {
    if v.get("provider").is_some_and(|x|x.as_str()!=Some("openai")) || v.get("billing_mode").is_some_and(|x|x.as_str()!=Some("subscription")) { return Err("Unsupported provider or billing mode".into()); }
    if v.get("channel").is_some_and(|x|!matches!(x.as_str(),Some("openai.codex-app-server"|"auto"))) {return Err("Channel requires its own explicit tool mapping; no implicit fallback".into())}
    for key in ["aspect_ratio","quality","count","size","model","reference_asset","duration","format"]{
        if v.get(key).is_some(){return Err(format!("Parameter {key} is not supported by this experimental channel"))}
    }
    let prompt = v["prompt"].as_str().ok_or("prompt required")?;
    let _permit = app.gate.try_acquire().map_err(|_|"Another generation is running")?;
    let (bytes,mime) = provider::generate(prompt).await?;
    let mut a=media::save(&app.dir,&bytes,mime).await?;
    a["billing_mode"]=json!("subscription");a["provider"]=json!("openai");a["channel"]=json!("openai.codex-app-server");
    Ok(a)
}
async fn image(app:&App,mut v:Value)->Result<Value,String>{
    if !v.is_object() {return Err("Image request must be an object".into())}
    if v.get("type").is_some_and(|t|t!="image"){return Err("Image endpoint requires image type".into())}
    v["type"]=json!("image");route::generate(app,v).await
}
async fn auth(State(s): State<App>, request: Request, next: Next) -> Response {
    if request.headers().get(header::ORIGIN).is_some_and(|v|v.to_str().ok()!=Some("http://127.0.0.1:18360")) {return err(StatusCode::FORBIDDEN,"Foreign browser origin denied");}
    let host = request.headers().get(header::HOST).and_then(|x|x.to_str().ok()).unwrap_or("");
    if host != "127.0.0.1:18360" { return err(StatusCode::FORBIDDEN,"Loopback host required"); }
    if request.method()==axum::http::Method::GET && matches!(request.uri().path(),"/ui"|"/ui.js"){return next.run(request).await;}
    let expected = format!("Bearer {}",s.token);
    if request.headers().get(header::AUTHORIZATION).and_then(|x|x.to_str().ok()) != Some(expected.as_str()) { return err(StatusCode::UNAUTHORIZED,"Local bearer token required"); }
    let mut response=next.run(request).await;
    response.headers_mut().insert(header::CACHE_CONTROL,header::HeaderValue::from_static("no-store"));
    response
}
async fn bridge_call(app:&App,args:Value)->Result<Value,String>{
    let v=app.bridge.call("call",args).await?;
    media::materialize(&app.dir,v).await
}
async fn ui_page()->Response {
    ([(header::CONTENT_TYPE,"text/html; charset=utf-8"),
      (header::CACHE_CONTROL,"no-store"),
      (header::CONTENT_SECURITY_POLICY,"default-src 'none'; script-src 'self'; style-src 'unsafe-inline'; connect-src 'self'; img-src blob:; media-src blob:; frame-ancestors 'none'; base-uri 'none'; form-action 'none'"),
      (header::X_CONTENT_TYPE_OPTIONS,"nosniff")],include_str!("../ui/index.html")).into_response()
}
async fn ui_script()->Response {
    ([(header::CONTENT_TYPE,"application/javascript; charset=utf-8"),(header::CACHE_CONTROL,"no-store"),(header::X_CONTENT_TYPE_OPTIONS,"nosniff")],include_str!("../ui/ui.js")).into_response()
}
async fn result(r:Result<Value,String>)->Response { match r { Ok(v)=>Json(v).into_response(), Err(e)=>err(StatusCode::BAD_REQUEST,e) } }
async fn read_asset(s:&App,id:&str)->Result<(Vec<u8>, &'static str),String>{media::read(&s.dir,id).await}
async fn asset(State(s):State<App>,Path(id):Path<String>)->Response {
    match read_asset(&s,&id).await {Ok((b,mime))=>([(header::CONTENT_TYPE,mime),(header::X_CONTENT_TYPE_OPTIONS,"nosniff")],b).into_response(),Err(e)=>err(StatusCode::NOT_FOUND,e)}
}
async fn asset_import(State(s):State<App>,headers:axum::http::HeaderMap,body:axum::body::Bytes)->Response{
    let mime=headers.get(header::CONTENT_TYPE).and_then(|v|v.to_str().ok()).unwrap_or("");
    result(media::save(&s.dir,&body,mime).await).await
}
fn rpc(id:Value,r:Value)->Value {json!({"jsonrpc":"2.0","id":id,"result":r})}
async fn rpc_message(app:&App,v:Value)->Option<Value>{
    if !v.is_object()||v["jsonrpc"]!="2.0"||!v["method"].is_string(){return Some(json!({"jsonrpc":"2.0","id":null,"error":{"code":-32600,"message":"Invalid Request"}}));}
    let id=v.get("id").cloned()?;
        let res=match v["method"].as_str().unwrap_or("") {
            "initialize"=>rpc(id,json!({"protocolVersion":if v["params"]["protocolVersion"]=="2025-11-25"{"2025-11-25"}else{"2025-06-18"},"capabilities":{"tools":{}},"serverInfo":{"name":"omni","version":env!("CARGO_PKG_VERSION")}})),
            "ping"=>rpc(id,json!({})),
            "tools/list"=>rpc(id,json!({"tools":[
                {"name":"provider_list","description":"List local provider adapters","inputSchema":{"type":"object"}},
                {"name":"provider_status","description":"Check ChatGPT subscription status","inputSchema":{"type":"object"}},
                {"name":"provider_quota","description":"Read Codex rate limits","inputSchema":{"type":"object"}},
                {"name":"asset_read","description":"Read a local image or audio asset up to 4 MiB; video and larger files use local paths","inputSchema":{"type":"object","properties":{"id":{"type":"string"}},"required":["id"]}},
                {"name":"image_generate","description":"Generate one image using signed-in ChatGPT subscription (experimental)","inputSchema":{"type":"object","properties":{"prompt":{"type":"string"},"provider":{"type":"string","enum":["openai"]},"channel":{"type":"string","enum":["openai.codex-app-server","auto"]}},"required":["prompt"]}},
                {"name":"channel_tools","description":"Discover available tools from an authorized official provider channel","inputSchema":{"type":"object","properties":{"channel":{"type":"string"},"account":{"type":"string"}},"required":["channel"]}},
                {"name":"channel_call","description":"Invoke a locally allowlisted official provider tool; consumes account credits if approved","inputSchema":{"type":"object","properties":{"channel":{"type":"string"},"account":{"type":"string"},"tool":{"type":"string"},"arguments":{"type":"object"},"allow_credits":{"type":"boolean"}},"required":["channel","tool","arguments","allow_credits"]}},
                {"name":"media_generate","description":"Generate image/video/audio/music using an explicitly mapped and authorized channel; account credits require explicit opt-in","inputSchema":{"type":"object","properties":{"type":{"type":"string","enum":["image","video","audio","music"]},"channel":{"type":"string"},"account":{"type":"string"},"billing_mode":{"type":"string","enum":["subscription","account_credits"]},"allow_credits":{"type":"boolean"},"prompt":{"type":"string"},"aspect_ratio":{"type":"string"},"duration":{"type":"number"},"quality":{"type":"string"},"count":{"type":"integer"},"size":{"type":"string"},"model":{"type":"string"},"format":{"type":"string"}},"required":["type","prompt"]}},
                {"name":"job_submit","description":"Submit a local image, media or channel_tool job; REST jobs retain sanitized local history; stdio jobs are process-local","inputSchema":{"type":"object","properties":{"kind":{"type":"string","enum":["image","media","channel_tool"]},"request":{"type":"object"}},"required":["kind","request"]}},
                {"name":"job_status","description":"Read a job and its result","inputSchema":{"type":"object","properties":{"id":{"type":"string"}},"required":["id"]}},
                {"name":"job_cancel","description":"Cancel a queued job only","inputSchema":{"type":"object","properties":{"id":{"type":"string"}},"required":["id"]}}
            ]})),
            "tools/call"=>{
                let args=v["params"]["arguments"].clone();
                let name=v["params"]["name"].as_str().unwrap_or("");
                if name=="asset_read" {
                    let response=match read_asset(&app,args["id"].as_str().unwrap_or("")).await {
                        Ok((b,mime)) if b.len()<=4*1024*1024&&(mime.starts_with("image/")||mime.starts_with("audio/"))=>{
                            use base64::{Engine,engine::general_purpose::STANDARD};
                            rpc(id,json!({"content":[{"type":if mime.starts_with("audio/"){"audio"}else{"image"},"data":STANDARD.encode(b),"mimeType":mime}]}))
                        },
                        Ok(_)=>rpc(id,json!({"isError":true,"content":[{"type":"text","text":"Use local asset path or authenticated REST for video or assets exceeding 4 MiB"}]})),
                        Err(e)=>rpc(id,json!({"isError":true,"content":[{"type":"text","text":e}]}))
                    };
                    return Some(response);
                }
                let r=match name {
                    "provider_list"=>Ok(providers()),"provider_status"=>provider::status().await,"provider_quota"=>provider::quota().await,
                    "image_generate"=>image(&app,args).await,
                    "media_generate"=>route::generate(app,args).await,
                    "channel_tools"=>app.bridge.call("tools",args).await,
                    "channel_call"=>bridge_call(&app,args).await,
                    "job_submit"=>app.jobs.submit(app.clone(),args),
                    "job_status"=>app.jobs.get(args["id"].as_str().unwrap_or("")),
                    "job_cancel"=>app.jobs.cancel(args["id"].as_str().unwrap_or("")),
                    _=>Err("Unknown tool".into())
                };
                match r {
                    Ok(x) if name=="channel_call" && x["result"]["content"].is_array()=>{
                        let mut result=x["result"].clone();
                        // Keep the standard upstream MCP media content; discard nonstandard metadata.
                        let mut clean=json!({"content":result["content"].take(),"structuredContent":{"assets":x["assets"],"media_warnings":x["media_warnings"],"external_resource_links":x["external_resource_links"]}});
                        if result["structuredContent"].is_object(){clean["structuredContent"]["provider_result"]=result["structuredContent"].take();}
                        if result["isError"]==true{clean["isError"]=json!(true);}
                        rpc(id,clean)
                    },
                    Ok(x) if name=="job_status"=>rpc(id,json!({"content":[{"type":"text","text":format!("Job {}: {}",x["id"],x["status"])}],"structuredContent":x})),
                    Ok(x)=>rpc(id,json!({"content":[{"type":"text","text":x.to_string()}],"structuredContent":x})),
                    Err(e)=>rpc(id,json!({"isError":true,"content":[{"type":"text","text":e}]}))
                }
            },
            _=>json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Method not found"}})
        };
    Some(res)
}
async fn mcp(app:App)->Result<(),String>{
    let mut lines=BufReader::new(tokio::io::stdin()).lines();let mut out=tokio::io::stdout();
    while let Some(line)=lines.next_line().await.map_err(|_|"stdin error")?{
        let res=match serde_json::from_str::<Value>(&line){
            Ok(v)=>rpc_message(&app,v).await,
            Err(_)=>Some(json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}}))
        };
        if let Some(res)=res{out.write_all(format!("{res}\n").as_bytes()).await.map_err(|_|"stdout error")?;out.flush().await.map_err(|_|"stdout error")?;}
    }
    Ok(())
}
async fn mcp_http(State(s):State<App>,Json(v):Json<Value>)->Response{
    // Stateless Streamable HTTP: JSON responses, no server-initiated SSE/session IDs.
    match rpc_message(&s,v).await{
        Some(r)=>([(header::CACHE_CONTROL,"no-store")],Json(r)).into_response(),
        None=>StatusCode::ACCEPTED.into_response()
    }
}
#[tokio::main]
async fn main() -> Result<(),String> {
    let command=std::env::args().nth(1).unwrap_or_else(||"help".into());
    if command=="--version" {println!("omni {}",env!("CARGO_PKG_VERSION"));return Ok(())}
    if matches!(command.as_str(),"login"|"logout"|"cli"){
        let args:Vec<String>=std::env::args().skip(2).collect();
        let provider=args.first().map(String::as_str).ok_or("Choose openai or grok")?;
        if args.len()>2||args.get(1).is_some_and(|x|x!="--device-auth"){return Err("Unknown CLI flag".into())}
        let verb=if command=="cli"{"interactive"}else{command.as_str()};
        return cli::interactive(provider,verb,args.len()==2).await
    }
    if command=="cli-status"{
        let provider=std::env::args().nth(2).ok_or("Choose openai or grok")?;
        println!("{}",cli::status(&provider).await?);return Ok(())
    }
    if !["serve","mcp","status","quota","doctor"].contains(&command.as_str()) {println!("OMNI: serve | mcp | login openai|grok | logout openai|grok | cli grok | cli-status openai|grok | status | quota | doctor | --version");return Ok(())}
    let app=App{token:Arc::new(String::new()),dir:home()?,gate:Arc::new(tokio::sync::Semaphore::new(1)),bridge:bridge::Bridge::default(),jobs:jobs::Jobs::default()};
    match command.as_str() {
        "mcp"=>mcp(app).await,
        "status"|"doctor"=>{println!("{}",provider::status().await?);Ok(())},
        "quota"=>{println!("{}",provider::quota().await?);Ok(())},
        "serve"=>{
            let token=std::env::var("OMNI_LOCAL_TOKEN").map_err(|_|"Set OMNI_LOCAL_TOKEN to a random local secret (at least 32 characters)")?;
            if token.len()<32 {return Err("Local secret too short".into())}
            // Bind before loading history: one REST runtime per loopback endpoint.
            let listener=tokio::net::TcpListener::bind("127.0.0.1:18360").await.map_err(|_|"Cannot bind local port")?;
            let app=App{token:Arc::new(token),jobs:jobs::Jobs::recover(&app.dir)?,..app};
            let router=Router::new()
                 .route("/health",get(||async{Json(json!({"ok":true}))}))
                .route("/ui",get(ui_page)).route("/ui.js",get(ui_script))
                .route("/mcp",post(mcp_http))
                .route("/v1/cli/status",post(|Json(v):Json<Value>|async move{result(cli::status(v["provider"].as_str().unwrap_or("")).await).await}))
                .route("/v1/channels",get(|State(s):State<App>|async move{result(s.bridge.call("channels",json!({})).await).await}))
                .route("/v1/channels/auth/begin",post(|State(s):State<App>,Json(v):Json<Value>|async move{result(s.bridge.call("begin",v).await).await}))
                .route("/v1/channels/auth/restore",post(|State(s):State<App>,Json(v):Json<Value>|async move{result(s.bridge.call("restore",v).await).await}))
                .route("/v1/channels/auth/status",post(|State(s):State<App>,Json(v):Json<Value>|async move{result(s.bridge.call("status",v).await).await}))
                .route("/v1/channels/auth/logout",post(|State(s):State<App>,Json(v):Json<Value>|async move{result(s.bridge.call("logout",v).await).await}))
                .route("/v1/channels/tools",post(|State(s):State<App>,Json(v):Json<Value>|async move{result(s.bridge.call("tools",v).await).await}))
                .route("/v1/channels/call",post(|State(s):State<App>,Json(v):Json<Value>|async move{result(bridge_call(&s,v).await).await}))
                .route("/v1/jobs",get(|State(s):State<App>|async move{Json(s.jobs.list())}).post(|State(s):State<App>,Json(v):Json<Value>|async move{result(s.jobs.submit(s.clone(),v)).await}))
                .route("/v1/jobs/{id}",get(|State(s):State<App>,Path(id):Path<String>|async move{result(s.jobs.get(&id)).await}).delete(|State(s):State<App>,Path(id):Path<String>|async move{result(s.jobs.cancel(&id)).await}))
                .route("/v1/providers",get(||async{Json(providers())}))
                .route("/v1/auth/status",get(||async{result(provider::status().await).await}))
                .route("/v1/quota",get(||async{result(provider::quota().await).await}))
                .route("/v1/media/generations",post(|State(s):State<App>,Json(v):Json<Value>|async move{result(route::generate(&s,v).await).await}))
                .route("/v1/images/generations",post(|State(s):State<App>,Json(v):Json<Value>|async move{result(image(&s,v).await).await}))
                .route("/v1/assets/import",post(asset_import).layer(axum::extract::DefaultBodyLimit::max(media::MAX_ASSET)))
                .route("/v1/assets/{id}",get(asset))
                .layer(middleware::from_fn_with_state(app.clone(),auth)).with_state(app);
            eprintln!("OMNI listening on 127.0.0.1:18360");
            axum::serve(listener,router).await.map_err(|_|"REST server failed".into())
        },_=>Ok(())
    }
}
#[cfg(test)]
mod tests {use super::*; #[test] fn provider_registry(){assert_eq!(providers()["providers"][0]["id"],"openai");} #[test] fn rpc_id(){assert_eq!(rpc(json!(7),json!({}))["id"],7);}}
