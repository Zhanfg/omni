'use strict';
const $=id=>document.getElementById(id);
const show=(id,value)=>{$(id).textContent=JSON.stringify(value,null,2)};
let previewUrl;
async function api(path,method='GET',data){
 const r=await fetch(path,{method,headers:{Authorization:'Bearer '+$('token').value,'Content-Type':'application/json'},body:data===undefined?undefined:JSON.stringify(data),cache:'no-store'});
 const v=await r.json();if(!r.ok)throw Error(v.error||'Request failed');return v;
}
function safe(fn){return async()=>{try{$('notice').textContent='';await fn()}catch(e){$('notice').textContent=e.message}}}
function displayAccount(v){const link=$('authlink');link.hidden=true;link.removeAttribute('href');
 if(v.authorization_url){const u=new URL(v.authorization_url);if(u.protocol==='https:'){link.href=u.href;link.hidden=false}}
 const {authorization_url,...rest}=v;show('account',rest);
}
const channel=()=>$('channel').value;
const oauth=()=>!['openai.codex-app-server','grok.build'].includes(channel());
const account=()=>$('accountalias').value.trim()||'default';
const selection=()=>({channel:channel(),account:account()});
const cliProvider=()=>channel()==='grok.build'?'grok':'openai';
$('load').onclick=safe(async()=>{show('catalog',await api('/v1/providers'));$('notice').textContent='Local service connected.';});
$('login').onclick=safe(async()=>{if(!oauth())throw Error('Run omni login '+cliProvider()+' in your local terminal');displayAccount(await api('/v1/channels/auth/begin','POST',selection()))});
$('status').onclick=safe(async()=>displayAccount(oauth()?await api('/v1/channels/auth/status','POST',selection()):await api('/v1/cli/status','POST',{provider:cliProvider()})));
$('restore').onclick=safe(async()=>{if(!oauth())throw Error('Official CLI manages its own credentials');displayAccount(await api('/v1/channels/auth/restore','POST',selection()))});
$('logout').onclick=safe(async()=>{if(!oauth())throw Error('Run omni logout '+cliProvider()+' in your local terminal');displayAccount(await api('/v1/channels/auth/logout','POST',selection()))});
$('tools').onclick=safe(async()=>show('account',await api('/v1/channels/tools','POST',selection())));
async function submit(kind,request){const v=await api('/v1/jobs','POST',{kind,request});$('jobid').value=v.id;show('jobout',v)}
$('generate').onclick=safe(async()=>{
 if(channel()==='grok.build')throw Error('Grok generation is not enabled yet; use omni cli grok for the official interface');
 const request={type:$('kind').value,prompt:$('prompt').value,channel:channel(),billing_mode:oauth()?'account_credits':'subscription'};
 if(oauth())request.account=account();
 if(oauth()){if(!$('mappedcredits').checked)throw Error('Confirm account credits');request.allow_credits=true}
 if($('ratio').value.trim())request.aspect_ratio=$('ratio').value.trim();
 if($('duration').value)request.duration=Number($('duration').value);
 await submit('media',request);$('mappedcredits').checked=false;
});
$('call').onclick=safe(async()=>{if(!$('credits').checked)throw Error('Confirm account credits before submitting');await submit('channel_tool',{channel:channel(),account:account(),tool:$('tool').value,arguments:JSON.parse($('args').value),allow_credits:true});$('credits').checked=false;});
$('jobs').onclick=safe(async()=>show('jobout',await api('/v1/jobs')));
async function preview(id){
 if(previewUrl)URL.revokeObjectURL(previewUrl);
 for(const key of ['preview','video','audio','download']){$(key).hidden=true;$(key).removeAttribute(key==='download'?'href':'src')}
 const r=await fetch('/v1/assets/'+encodeURIComponent(id),{headers:{Authorization:'Bearer '+$('token').value},cache:'no-store'});
 if(!r.ok)throw Error('Asset unavailable');
 const b=await r.blob();previewUrl=URL.createObjectURL(b);
 const key=b.type.startsWith('image/')?'preview':b.type.startsWith('video/')?'video':b.type.startsWith('audio/')?'audio':null;
 if(key){$(key).src=previewUrl;$(key).hidden=false}
 $('download').href=previewUrl;$('download').download=id;$('download').hidden=false;
}
$('assetpreview').onclick=safe(()=>preview($('assetid').value.trim()));
$('import').onclick=safe(async()=>{
 const f=$('localfile').files[0];
 if(!f||!f.type||f.size>36*1024*1024)throw Error('Select a supported local media file under 36 MiB');
 const r=await fetch('/v1/assets/import',{method:'POST',headers:{Authorization:'Bearer '+$('token').value,'Content-Type':f.type},body:f,cache:'no-store'});
 const v=await r.json();if(!r.ok)throw Error(v.error||'Import failed');
 show('jobout',v);$('assetid').value=v.id;await preview(v.id);
});
$('detail').onclick=safe(async()=>{
 const v=await api('/v1/jobs/'+encodeURIComponent($('jobid').value));show('jobout',v);
 const id=v.result?.id||v.result?.assets?.[0]?.id;
 if(v.status==='completed'&&id){$('assetid').value=id;await preview(id)}
});
$('cancel').onclick=safe(async()=>show('jobout',await api('/v1/jobs/'+encodeURIComponent($('jobid').value),'DELETE')));
