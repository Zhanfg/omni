import {randomBytes,createHash,scryptSync,createCipheriv,createDecipheriv} from 'node:crypto';
import {mkdirSync,lstatSync,chmodSync,readFileSync,openSync,writeFileSync,fsyncSync,closeSync,renameSync,unlinkSync} from 'node:fs';
import {join,isAbsolute} from 'node:path';
const MAX=256*1024;
const fail=()=>Error('Encrypted vault unavailable or locked');
export class Vault{
 #password;#dir;
 constructor(dir,password){
   if(!isAbsolute(dir)||typeof password!=='string'||password.length<16)throw fail();
   mkdirSync(dir,{recursive:true,mode:0o700});
   if(!lstatSync(dir).isDirectory())throw fail();
   if(process.platform!=='win32')chmodSync(dir,0o700);
   this.#dir=dir;this.#password=password;
 }
 #path(channel,account){
   if(!/^[a-z][a-z0-9.-]{0,63}$/.test(channel)||!/^[A-Za-z0-9][A-Za-z0-9_-]{0,31}$/.test(account))throw fail();
   return join(this.#dir,createHash('sha256').update(channel+'\0'+account).digest('hex')+'.json');
 }
 #aad(channel,account){return Buffer.from('omni-vault:v1:'+channel+':'+account)}
 #key(salt){return scryptSync(this.#password,salt,32,{N:32768,r:8,p:1,maxmem:64*1024*1024})}
 load(channel,account){
   const path=this.#path(channel,account);
   let st;try{st=lstatSync(path)}catch(e){if(e.code==='ENOENT')return undefined;throw fail()}
   try{
     if(!st.isFile()||st.size>MAX)throw fail();
     const v=JSON.parse(readFileSync(path,'utf8'));
     if(v.version!==1)throw fail();
     const salt=Buffer.from(v.salt,'base64'),iv=Buffer.from(v.iv,'base64'),tag=Buffer.from(v.tag,'base64');
     if(salt.length!==16||iv.length!==12||tag.length!==16)throw fail();
     const key=this.#key(salt);
     try{
       const d=createDecipheriv('aes-256-gcm',key,iv);d.setAAD(this.#aad(channel,account));d.setAuthTag(tag);
       return JSON.parse(Buffer.concat([d.update(Buffer.from(v.data,'base64')),d.final()]).toString('utf8'));
     }finally{key.fill(0)}
   }catch{throw fail()}
 }
 save(channel,account,record){
   const path=this.#path(channel,account),tmp=path+'.'+randomBytes(12).toString('hex')+'.tmp';
   const salt=randomBytes(16),iv=randomBytes(12),key=this.#key(salt);
   let fd;
   try{
     const c=createCipheriv('aes-256-gcm',key,iv);c.setAAD(this.#aad(channel,account));
     const plaintext=Buffer.from(JSON.stringify(record));
     let data;try{if(plaintext.length>128*1024)throw fail();data=Buffer.concat([c.update(plaintext),c.final()])}finally{plaintext.fill(0)}
     const v={version:1,salt:salt.toString('base64'),iv:iv.toString('base64'),tag:c.getAuthTag().toString('base64'),data:data.toString('base64')};
     fd=openSync(tmp,'wx',0o600);writeFileSync(fd,JSON.stringify(v));fsyncSync(fd);closeSync(fd);fd=undefined;renameSync(tmp,path);
     if(process.platform!=='win32'){const d=openSync(this.#dir,'r');try{fsyncSync(d)}finally{closeSync(d)}}
   }catch{throw fail()}finally{key.fill(0);if(fd!==undefined)closeSync(fd);try{unlinkSync(tmp)}catch{}}
 }
 remove(channel,account){try{unlinkSync(this.#path(channel,account))}catch(e){if(e.code!=='ENOENT')throw fail()}}
}
