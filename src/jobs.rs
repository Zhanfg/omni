use crate::{App,image,bridge_call};
use serde_json::{json,Value};
use std::{collections::VecDeque,sync::{Arc,Mutex}};
use tokio::sync::Semaphore;
use uuid::Uuid;
#[derive(Clone)]
pub struct Jobs { entries:Arc<Mutex<VecDeque<Value>>>, gate:Arc<Semaphore> }
impl Default for Jobs { fn default()->Self{Self{entries:Arc::new(Mutex::new(VecDeque::new())),gate:Arc::new(Semaphore::new(1))}} }
impl Jobs {
    pub fn list(&self)->Value{let e=self.entries.lock().unwrap();json!({"jobs":e.iter().map(|v|json!({"id":v["id"],"kind":v["kind"],"status":v["status"]})).collect::<Vec<_>>()})}
    pub fn get(&self,id:&str)->Result<Value,String>{
        self.entries.lock().unwrap().iter().find(|v|v["id"]==id).cloned().ok_or_else(||"Unknown job".into())
    }
    pub fn cancel(&self,id:&str)->Result<Value,String>{
        let mut e=self.entries.lock().unwrap();let v=e.iter_mut().find(|v|v["id"]==id).ok_or("Unknown job")?;
        if v["status"]!="queued"{return Err("Only queued jobs may be canceled; running charges cannot be undone".into())}
        v["status"]=json!("canceled");Ok(v.clone())
    }
    pub fn submit(&self,app:App,args:Value)->Result<Value,String>{
        let kind=args["kind"].as_str().unwrap_or("image");
        if !["image","media","channel_tool"].contains(&kind){return Err("Unsupported job kind".into())}
        let kind=kind.to_owned();
        let params=args["request"].clone();
        if !params.is_object()||params.to_string().len()>128*1024{return Err("Invalid or oversized job request".into())}
        let id=Uuid::new_v4().to_string();
        let v=json!({"id":id,"kind":kind,"status":"queued"});
        {
            let mut e=self.entries.lock().unwrap();
            // Retain a bounded amount of result data; never evict pending/running work.
            if e.len()>=16{
                let pos=e.iter().position(|v|matches!(v["status"].as_str(),Some("completed"|"failed"|"canceled"|"unknown_submission"))).ok_or("Job queue full")?;
                e.remove(pos);
            }
            e.push_back(v.clone());
        }
        let jobs=self.clone();
        tokio::spawn(async move{
            let Ok(_permit)=jobs.gate.acquire().await else{return};
            {
                let mut e=jobs.entries.lock().unwrap();
                let Some(v)=e.iter_mut().find(|v|v["id"]==id) else{return};
                if v["status"]!="queued"{return}
                v["status"]=json!("running");
            }
            let r=match kind.as_str(){"image"=>image(&app,params).await,"media"=>crate::route::generate(&app,params).await,_=>bridge_call(&app,params).await};
            let mut e=jobs.entries.lock().unwrap();
            if let Some(v)=e.iter_mut().find(|v|v["id"]==id){
                match r {
                    Ok(data)=>{v["status"]=json!(if data["result"]["isError"]==true{"failed"}else{"completed"});v["result"]=data;}
                    Err(error)=>{
                        // A transport/generation failure may have charged credits; never silently resubmit.
                        v["status"]=json!(if error.contains("unknown")||error.contains("timed out")||error.contains("no automatic retry"){"unknown_submission"}else{"failed"});
                        v["error"]=json!(error);
                    }
                }
            }
        });
        Ok(v)
    }
}
