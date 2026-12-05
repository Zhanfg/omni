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
const oauth=()=>channel()!=='openai.codex-app-server';
$('load').onclick=safe(async()=>{show('catalog',await api('/v1/providers'));$('notice').textContent='Local service connected.';});
$('login').onclick=safe(async()=>{if(!oauth())throw Error('Run omni login openai in your local terminal');displayAccount(await api('/v1/channels/auth/begin','POST',{channel:channel()}))});
$('status').onclick=safe(async()=>displayAccount(oauth()?await api('/v1/channels/auth/status','POST',{channel:channel()}):await api('/v1/auth/status')));
$('logout').onclick=safe(async()=>{if(!oauth())throw Error('Run omni logout openai in your local terminal');displayAccount(await api('/v1/channels/auth/logout','POST',{channel:channel()}))});
$('tools').onclick=safe(async()=>show('account',await api('/v1/channels/tools','POST',{channel:channel()})));
async function submit(kind,request){const v=await api('/v1/jobs','POST',{kind,request});$('jobid').value=v.id;show('jobout',v)}
$('generate').onclick=safe(()=>submit('image',{prompt:$('prompt').value,channel:'openai.codex-app-server'}));
$('call').onclick=safe(async()=>{if(!$('credits').checked)throw Error('Confirm account credits before submitting');await submit('channel_tool',{channel:channel(),tool:$('tool').value,arguments:JSON.parse($('args').value),allow_credits:true});$('credits').checked=false;});
$('jobs').onclick=safe(async()=>show('jobout',await api('/v1/jobs')));
$('detail').onclick=safe(async()=>{
 const v=await api('/v1/jobs/'+encodeURIComponent($('jobid').value));show('jobout',v);
 if(previewUrl)URL.revokeObjectURL(previewUrl);$('preview').hidden=true;
 if(v.status==='completed'&&v.kind==='image'&&v.result?.id){const r=await fetch('/v1/assets/'+encodeURIComponent(v.result.id),{headers:{Authorization:'Bearer '+$('token').value},cache:'no-store'});if(r.ok){previewUrl=URL.createObjectURL(await r.blob());$('preview').src=previewUrl;$('preview').hidden=false}}
});
$('cancel').onclick=safe(async()=>show('jobout',await api('/v1/jobs/'+encodeURIComponent($('jobid').value),'DELETE')));
