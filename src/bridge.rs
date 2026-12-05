use serde_json::{json,Value};
use std::{path::PathBuf,process::Stdio,sync::Arc};
use tokio::{io::{AsyncBufReadExt,AsyncWriteExt,BufReader,Lines},process::{Child,ChildStdin,ChildStdout,Command},sync::Mutex,time::{timeout,Duration}};
#[derive(Clone,Default)]
pub struct Bridge { process:Arc<Mutex<Option<Process>>> }
struct Process { _child:Child, input:ChildStdin, output:Lines<BufReader<ChildStdout>>, seq:u64 }
impl Process {
    fn start()->Result<Self,String>{
        let path=std::env::var_os("OMNI_OAUTH_BRIDGE").map(PathBuf::from).ok_or("OAuth bridge is disabled; configure OMNI_OAUTH_BRIDGE locally")?;
        if !path.is_absolute()||!path.is_file(){return Err("OAuth bridge must be an absolute local script path".into())}
        let mut cmd=Command::new(std::env::var_os("OMNI_NODE_BINARY").unwrap_or_else(||"node".into()));
        cmd.arg(path).env_remove("OMNI_LOCAL_TOKEN").env_remove("OPENAI_API_KEY").env_remove("CODEX_API_KEY").env_remove("CODEX_ACCESS_TOKEN").env_remove("XAI_API_KEY").env_remove("GROK_API_KEY")
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
        let mut child=cmd.spawn().map_err(|_|"Unable to start local OAuth bridge")?;
        let input=child.stdin.take().ok_or("Bridge stdin missing")?;
        let output=BufReader::new(child.stdout.take().ok_or("Bridge stdout missing")?).lines();
        Ok(Self{_child:child,input,output,seq:0})
    }
    async fn exchange(&mut self,mut q:Value)->Result<Value,String>{
        self.seq+=1;q["id"]=json!(self.seq);
        let mut data=q.to_string().into_bytes();
        if data.len()>128*1024{return Err("Bridge request exceeds limit".into())}
        data.push(b'\n');self.input.write_all(&data).await.map_err(|_|"Bridge disconnected")?;
        let line=self.output.next_line().await.map_err(|_|"Bridge read failed")?.ok_or("Bridge disconnected")?;
        if line.len()>9*1024*1024{return Err("Bridge response exceeds limit".into())}
        let r:Value=serde_json::from_str(&line).map_err(|_|"Invalid bridge response")?;
        if r["id"].as_u64()!=Some(self.seq){return Err("Bridge response ID mismatch".into())}
        Ok(r)
    }
}
impl Bridge {
    pub async fn call(&self,op:&str,args:Value)->Result<Value,String>{
        if !args.is_object(){return Err("Bridge arguments must be an object".into())}
        let mut q=args;q["op"]=json!(op);
        let mut guard=self.process.lock().await;
        if guard.is_none(){*guard=Some(Process::start()?);}
        let duration=Duration::from_secs(if op=="call"{630}else{60});
        let r=timeout(duration,guard.as_mut().unwrap().exchange(q)).await;
        match r {
            Ok(Ok(v)) if v["ok"]==true=>Ok(v["result"].clone()),
            Ok(Ok(v))=>Err(v["error"].as_str().unwrap_or("Bridge rejected request").to_owned()),
            _=>{*guard=None;Err("Bridge transport failed; request outcome unknown, no automatic retry".into())}
        }
    }
}
