use serde_json::{json,Value};
use std::path::Path;
use tokio::io::AsyncWriteExt;
use uuid::Uuid;
use base64::{Engine,engine::general_purpose::STANDARD};

pub const MAX_ASSET:usize=36*1024*1024;
pub fn mime_for_ext(ext:&str)->Option<&'static str>{
    Some(match ext{
        "png"=>"image/png","jpg"=>"image/jpeg","webp"=>"image/webp","gif"=>"image/gif",
        "wav"=>"audio/wav","mp3"=>"audio/mpeg","flac"=>"audio/flac","ogg"=>"audio/ogg",
        "mp4"=>"video/mp4","webm"=>"video/webm",_=>return None
    })
}
pub fn identify(b:&[u8],claimed:&str)->Option<(&'static str,&'static str)>{
    let ext=match claimed{
        "image/png" if b.starts_with(b"\x89PNG\r\n\x1a\n")=>"png",
        "image/jpeg" if b.starts_with(b"\xff\xd8\xff")=>"jpg",
        "image/webp" if b.starts_with(b"RIFF")&&b.get(8..12)==Some(b"WEBP")=>"webp",
        "image/gif" if b.starts_with(b"GIF87a")||b.starts_with(b"GIF89a")=>"gif",
        "audio/wav"|"audio/x-wav" if b.starts_with(b"RIFF")&&b.get(8..12)==Some(b"WAVE")=>"wav",
        "audio/mpeg" if b.starts_with(b"ID3")||(b.len()>2&&b[0]==255&&(b[1]&0xe0)==0xe0)=>"mp3",
        "audio/flac" if b.starts_with(b"fLaC")=>"flac",
        "audio/ogg" if b.starts_with(b"OggS")=>"ogg",
        "video/mp4" if b.get(4..8)==Some(b"ftyp")=>"mp4",
        "video/webm" if b.starts_with(b"\x1a\x45\xdf\xa3")=>"webm",
        _=>return None
    };
    Some((ext,mime_for_ext(ext)?))
}
pub async fn save(dir:&Path,b:&[u8],claimed:&str)->Result<Value,String>{
    if b.is_empty()||b.len()>MAX_ASSET{return Err("Media exceeds local size limit or is empty".into())}
    let (ext,mime)=identify(b,claimed).ok_or("Unsupported media type or signature mismatch")?;
    let id=format!("{}.{ext}",Uuid::new_v4());
    let path=dir.join(&id);
    let mut opts=tokio::fs::OpenOptions::new();opts.write(true).create_new(true);
    #[cfg(unix)] {opts.mode(0o600);}
    let mut file=opts.open(&path).await.map_err(|_|"Cannot create media asset")?;
    if file.write_all(b).await.is_err(){drop(file);let _=tokio::fs::remove_file(&path).await;return Err("Cannot write media asset".into())}
    Ok(json!({"id":id,"mime_type":mime,"path":path,"bytes":b.len(),"uri":format!("omni://assets/{id}")}))
}
pub async fn read(dir:&Path,id:&str)->Result<(Vec<u8>,&'static str),String>{
    let (uuid,ext)=id.split_once('.').ok_or("Unknown asset")?;
    if Uuid::parse_str(uuid).is_err()||uuid.len()!=36{return Err("Unknown asset".into())}
    let mime=mime_for_ext(ext).ok_or("Unknown asset")?;
    let path=dir.join(id);
    let meta=tokio::fs::symlink_metadata(&path).await.map_err(|_|"Unknown asset")?;
    if !meta.is_file()||meta.len()>MAX_ASSET as u64{return Err("Unknown or oversized asset".into())}
    let b=tokio::fs::read(path).await.map_err(|_|"Unknown asset")?;
    if identify(&b,mime).is_none(){return Err("Asset signature mismatch".into())}
    Ok((b,mime))
}
// Persist supported standard MCP inline media. Never fetch arbitrary provider URLs.
pub async fn materialize(dir:&Path,mut v:Value)->Result<Value,String>{
    let mut assets=Vec::new();
    let mut warnings=Vec::new();
    let mut external=0usize;
    if let Some(items)=v["result"]["content"].as_array_mut(){
        for item in items.iter_mut(){
            let kind=item["type"].as_str().unwrap_or("");
            let data=match kind{
                "image"|"audio"=>Some((item["data"].as_str(),item["mimeType"].as_str())),
                "resource" if item["resource"]["blob"].is_string()=>Some((item["resource"]["blob"].as_str(),item["resource"]["mimeType"].as_str())),
                _=>None
            };
            if let Some((encoded,mime))=data{
                let r=match (encoded,mime){
                    (Some(s),Some(m)) if s.len()<=MAX_ASSET*4/3+4=>match STANDARD.decode(s){
                        Ok(b)=>save(dir,&b,m).await,
                        Err(_)=>Err("Invalid media encoding".into())
                    },
                    _=>Err("Missing or oversized media".into())
                };
                match r{
                    Ok(a)=>{*item=json!({"type":"text","text":format!("Local media asset: {}",a["id"].as_str().unwrap_or(""))});assets.push(a);}
                    Err(e)=>{*item=json!({"type":"text","text":"Inline media could not be materialized; no automatic retry"});warnings.push(e);}
                }
            }else if kind=="resource_link"{external+=1;}
        }
    }
    // Preserve upstream text and links as untrusted metadata, never execute or fetch them.
    v["assets"]=json!(assets);
    v["media_warnings"]=json!(warnings);
    v["external_resource_links"]=json!(external);
    Ok(v)
}
#[cfg(test)]
mod tests{
 use super::*;
 #[test] fn reject_mismatch(){assert!(identify(b"<svg/>","image/png").is_none());assert!(identify(b"<svg/>","image/svg+xml").is_none());assert_eq!(identify(b"\x89PNG\r\n\x1a\n","image/png"),Some(("png","image/png")));}
 #[tokio::test] async fn local_asset_roundtrip(){
    let d=tempfile::tempdir().unwrap();
    let a=save(d.path(),b"RIFF0000WAVE0000","audio/wav").await.unwrap();
    assert_eq!(read(d.path(),a["id"].as_str().unwrap()).await.unwrap().1,"audio/wav");
    assert!(read(d.path(),"../anything").await.is_err());
 }
}
