use crate::{App,image,bridge_call};
use serde_json::{json,Value};
use std::{collections::VecDeque,path::{Path,PathBuf},sync::{Arc,Mutex},io::Write};
use tokio::sync::Semaphore;
use uuid::Uuid;
#[derive(Clone)]
pub struct Jobs { entries:Arc<Mutex<VecDeque<Value>>>, gate:Arc<Semaphore>, journal:Option<PathBuf> }
impl Default for Jobs { fn default()->Self{Self{entries:Arc::new(Mutex::new(VecDeque::new())),gate:Arc::new(Semaphore::new(1)),journal:None}} }
fn safe_asset(a:&Value)->Value{
    json!({"id":a["id"],"mime_type":a["mime_type"],"bytes":a["bytes"],"uri":a["uri"]})
}
fn snapshot(v:&Value)->Value {
    let mut s=json!({"id":v["id"],"kind":v["kind"],"status":v["status"]});
    // Persist no prompts, upstream URLs, arbitrary provider results or credentials.
    if v["result"]["id"].is_string(){s["result"]=safe_asset(&v["result"]);}
    else if let Some(a)=v["result"]["assets"].as_array(){s["result"]=json!({"assets":a.iter().map(safe_asset).collect::<Vec<_>>()});}
    if v["error"].is_string(){s["error"]=json!("Job did not complete; inspect provider account before retrying.");}
    s
}
impl Jobs {
    pub fn recover(home:&Path)->Result<Self,String>{
        let dir=home.join("job-history");
        std::fs::create_dir_all(&dir).map_err(|_|"Cannot create job history")?;
        if !std::fs::symlink_metadata(&dir).map_err(|_|"Cannot inspect job history")?.is_dir(){return Err("Job history must be a real directory".into())}
        #[cfg(unix)] {use std::os::unix::fs::PermissionsExt;std::fs::set_permissions(&dir,std::fs::Permissions::from_mode(0o700)).map_err(|_|"Cannot protect job history")?;}
        let mut jobs=Self{journal:Some(dir.clone()),..Self::default()};
        let mut records=Vec::new();
        for e in std::fs::read_dir(&dir).map_err(|_|"Cannot read job history")?{
            let e=e.map_err(|_|"Cannot read history entry")?;
            if !e.file_type().map_err(|_|"Cannot inspect history entry")?.is_file(){continue}
            let p=e.path();
            if p.extension().and_then(|s|s.to_str())!=Some("json"){continue}
            let Some(id)=p.file_stem().and_then(|s|s.to_str()) else{continue};
            if Uuid::parse_str(id).is_err(){continue}
            if e.metadata().map_err(|_|"Cannot inspect job file")?.len()>128*1024{return Err("Oversized job history record".into())}
            let mut v:Value=serde_json::from_slice(&std::fs::read(&p).map_err(|_|"Cannot read job record")?).map_err(|_|"Invalid job history record")?;
            if v["id"]!=id{return Err("Job history ID mismatch".into())}
            match v["status"].as_str(){
                Some("running")=>{v["status"]=json!("unknown_submission");v["error"]=json!("Interrupted while running; inspect provider account before retrying.");jobs.persist(&v)?;}
                Some("queued")=>{v["status"]=json!("canceled");v["error"]=json!("Interrupted before dispatch; not automatically resumed.");jobs.persist(&v)?;}
                Some("completed"|"failed"|"canceled"|"unknown_submission")=>{},
                _=>return Err("Invalid job history state".into())
            }
            records.push((e.metadata().and_then(|m|m.modified()).unwrap_or(std::time::UNIX_EPOCH),v));
        }
        records.sort_by_key(|(t,_)|*t);
        while records.len()>64{let (_,v)=records.remove(0);jobs.remove(&v)?;}
        jobs.entries=Arc::new(Mutex::new(records.into_iter().map(|(_,v)|v).collect()));
        Ok(jobs)
    }
    fn persist(&self,v:&Value)->Result<(),String>{
        let Some(dir)=&self.journal else{return Ok(())};
        let id=v["id"].as_str().ok_or("Job ID missing")?;
        let mut tmp=tempfile::NamedTempFile::new_in(dir).map_err(|_|"Cannot create job snapshot")?;
        serde_json::to_writer(tmp.as_file_mut(),&snapshot(v)).map_err(|_|"Cannot encode job snapshot")?;
        tmp.as_file_mut().flush().map_err(|_|"Cannot flush job snapshot")?;
        tmp.as_file().sync_all().map_err(|_|"Cannot sync job snapshot")?;
        tmp.persist(dir.join(format!("{id}.json"))).map_err(|_|"Cannot commit job snapshot")?;
        #[cfg(unix)] std::fs::File::open(dir).and_then(|f|f.sync_all()).map_err(|_|"Cannot sync job history directory")?;
        Ok(())
    }
    fn remove(&self,v:&Value)->Result<(),String>{
        if let Some(dir)=&self.journal{std::fs::remove_file(dir.join(format!("{}.json",v["id"].as_str().ok_or("Job ID missing")?))).map_err(|_|"Cannot remove expired job snapshot")?;}
        Ok(())
    }
    pub fn list(&self)->Value{let e=self.entries.lock().unwrap();json!({"jobs":e.iter().map(|v|json!({"id":v["id"],"kind":v["kind"],"status":v["status"]})).collect::<Vec<_>>()})}
    pub fn get(&self,id:&str)->Result<Value,String>{self.entries.lock().unwrap().iter().find(|v|v["id"]==id).cloned().ok_or_else(||"Unknown job".into())}
    pub fn cancel(&self,id:&str)->Result<Value,String>{
        let mut e=self.entries.lock().unwrap();let v=e.iter_mut().find(|v|v["id"]==id).ok_or("Unknown job")?;
        if v["status"]!="queued"{return Err("Only queued jobs may be canceled; running charges cannot be undone".into())}
        let mut next=v.clone();next["status"]=json!("canceled");self.persist(&next)?;*v=next;Ok(v.clone())
    }
    pub fn submit(&self,app:App,args:Value)->Result<Value,String>{
        let kind=args["kind"].as_str().unwrap_or("image");
        if !["image","media","channel_tool"].contains(&kind){return Err("Unsupported job kind".into())}
        let kind=kind.to_owned();let params=args["request"].clone();
        if !params.is_object()||params.to_string().len()>128*1024{return Err("Invalid or oversized job request".into())}
        let id=Uuid::new_v4().to_string();let v=json!({"id":id,"kind":kind,"status":"queued"});
        {
            let mut e=self.entries.lock().unwrap();
            if e.iter().filter(|v|matches!(v["status"].as_str(),Some("queued"|"running"))).count()>=16{return Err("Job queue full".into())}
            if e.len()>=64{let pos=e.iter().position(|v|!matches!(v["status"].as_str(),Some("queued"|"running"))).ok_or("Job queue full")?;self.remove(&e[pos])?;e.remove(pos);}
            self.persist(&v)?;e.push_back(v.clone());
        }
        let jobs=self.clone();
        tokio::spawn(async move{
            let Ok(_permit)=jobs.gate.acquire().await else{return};
            {
                let mut e=jobs.entries.lock().unwrap();
                let Some(v)=e.iter_mut().find(|v|v["id"]==id) else{return};
                if v["status"]!="queued"{return}
                let mut next=v.clone();next["status"]=json!("running");
                if jobs.persist(&next).is_err(){v["status"]=json!("failed");v["error"]=json!("Cannot persist dispatch; no provider request was sent");return}
                *v=next;
            }
            let r=match kind.as_str(){"image"=>image(&app,params).await,"media"=>crate::route::generate(&app,params).await,_=>bridge_call(&app,params).await};
            let mut e=jobs.entries.lock().unwrap();
            if let Some(v)=e.iter_mut().find(|v|v["id"]==id){
                match r {
                    Ok(data)=>{v["status"]=json!(if data["result"]["isError"]==true{"failed"}else{"completed"});v["result"]=data;}
                    Err(error)=>{v["status"]=json!(if error.contains("unknown")||error.contains("timed out")||error.contains("no automatic retry"){"unknown_submission"}else{"failed"});v["error"]=json!(error);}
                }
                if jobs.persist(v).is_err(){v["status"]=json!("unknown_submission");v["error"]=json!("Outcome could not be persisted; do not automatically retry");}
            }
        });Ok(v)
    }
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn recovery_never_replays(){
        let d=tempfile::tempdir().unwrap();let j=Jobs::recover(d.path()).unwrap();
        for (state,want) in [("running","unknown_submission"),("queued","canceled"),("completed","completed")]{
            let id=Uuid::new_v4().to_string();
            let v=json!({"id":id,"kind":"media","status":state,"prompt":"never persist","result":{"id":"local.png","mime_type":"image/png","bytes":8,"uri":"omni://assets/local.png","private":"never persist"}});
            j.persist(&v).unwrap();
            let recovered=Jobs::recover(d.path()).unwrap().get(&id).unwrap();
            assert_eq!(recovered["status"],want);assert!(recovered.get("prompt").is_none());assert!(recovered["result"].get("private").is_none());
        }
    }
}
