use crate::{App,bridge_call,codex_image};
use serde_json::{json,Value};
fn mapping(channel:&str,kind:&str)->Result<Value,String>{
    // The operator supplies exact tool names and parameter keys from live discovery.
    let raw=std::env::var("OMNI_MEDIA_MAP").unwrap_or_else(|_|"{}".into());
    let config:Value=serde_json::from_str(&raw).map_err(|_|"Invalid OMNI_MEDIA_MAP")?;
    let m=config.get(channel).and_then(|x|x.get(kind)).filter(|x|x.is_object()).ok_or("No operator-approved media mapping for channel and capability")?;
    Ok(m.clone())
}
pub async fn generate(app:&App,v:Value)->Result<Value,String>{
    if !v.is_object(){return Err("Media request must be an object".into())}
    for key in ["type","channel","provider","billing_mode","account"]{
        if v.get(key).is_some_and(|x|!x.is_string()){return Err(format!("{key} must be a string"))}
    }
    let kind=v["type"].as_str().unwrap_or("image");
    if !matches!(kind,"image"|"video"|"audio"|"music"){return Err("Unsupported media type".into())}
    let channel=v["channel"].as_str().unwrap_or("auto");
    let account=v["account"].as_str().unwrap_or("default");
    let billing=v["billing_mode"].as_str().unwrap_or("subscription");
    if channel=="auto"||channel=="openai.codex-app-server"{
        if account!="default"{return Err("Codex uses its official CLI account; named OAuth profiles are not supported for this channel".into())}
        if kind=="image"&&billing=="subscription"{return codex_image(app,v).await;}
        return Err("Choose an explicit authorized channel for non-subscription media; no automatic paid fallback".into())
    }
    if billing!="account_credits"||v["allow_credits"]!=true{return Err("Explicit account-credit billing opt-in is required for this channel".into())}
    if v.get("provider").is_some_and(|p|p.as_str()!=channel.split('.').next()){return Err("Provider/channel mismatch".into())}
    let m=mapping(channel,kind)?;
    let tool=m["tool"].as_str().ok_or("Media mapping requires tool")?;
    let fields=m["fields"].as_object().ok_or("Media mapping requires fields")?;
    let prompt=v["prompt"].as_str().filter(|p|!p.trim().is_empty()&&p.len()<=16000).ok_or("Invalid prompt")?;
    let mut args=serde_json::Map::new();
    if let Some(fixed)=m.get("fixed"){
        args=fixed.as_object().ok_or("Mapping fixed arguments must be an object")?.clone();
    }
    let prompt_field=fields.get("prompt").and_then(Value::as_str).ok_or("No prompt field mapping")?;
    if args.contains_key(prompt_field){return Err("Prompt field overlaps fixed arguments".into())}
    args.insert(prompt_field.into(),json!(prompt));
    let allowed=["type","channel","provider","account","billing_mode","allow_credits","prompt","aspect_ratio","quality","count","size","model","duration","format"];
    for (k,val) in v.as_object().unwrap(){
        if !allowed.contains(&k.as_str()){return Err(format!("Unsupported request field: {k}"))}
        if matches!(k.as_str(),"aspect_ratio"|"quality"|"count"|"size"|"model"|"duration"|"format"){
            let target=fields.get(k).and_then(Value::as_str).ok_or_else(||format!("Channel does not map {k}"))?;
            if args.contains_key(target){return Err("Mapping fields overlap".into())}
            args.insert(target.into(),val.clone());
        }
    }
    let discovered=app.bridge.call("tools",json!({"channel":channel,"account":account})).await?;
    let def=discovered["tools"].as_array().and_then(|ts|ts.iter().find(|t|t["name"]==tool&&t["locally_approved"]==true)).ok_or("Mapped tool not currently discovered and approved")?;
    let props=def["inputSchema"]["properties"].as_object().ok_or("Tool schema does not expose simple properties")?;
    if args.keys().any(|k|!props.contains_key(k)){return Err("Mapping no longer matches the provider tool schema".into())}
    if let Some(req)=def["inputSchema"]["required"].as_array(){
        for k in req{if let Some(k)=k.as_str(){if !args.contains_key(k){return Err("Required provider argument is missing".into())}}}
    }
    let r=bridge_call(app,json!({"channel":channel,"account":account,"tool":tool,"arguments":args,"allow_credits":true})).await?;
    if r["result"]["isError"]==true{return Err("Provider returned a tool error; no automatic retry".into())}
    Ok(r)
}
