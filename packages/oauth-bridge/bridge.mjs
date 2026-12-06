import { Client, StreamableHTTPClientTransport, UnauthorizedError, checkResourceAllowed, resourceUrlFromServerUrl } from '@modelcontextprotocol/client';
import { createServer } from 'node:http';
import { randomUUID, timingSafeEqual } from 'node:crypto';
import { createInterface } from 'node:readline';
import { pathToFileURL } from 'node:url';
import { homedir } from 'node:os';
import { join, isAbsolute } from 'node:path';
import { Vault } from './vault.mjs';

export const channels = Object.freeze({
  'recraft.mcp': { url:'https://mcp.recraft.ai/mcp', domain:'recraft.ai' },
  'ideogram.mcp': { url:'https://mcp.ideogram.ai/mcp', domain:'ideogram.ai' },
  'runway.generation-mcp': { url:'https://mcp.runwayml.com/mcp', domain:'runwayml.com' },
  'higgsfield.mcp': { url:'https://mcp.higgsfield.ai/mcp', domain:'higgsfield.ai' }
});
const quiet = {debug(){},info(){},warn(){},error(){},log(){}};
const sessions = new Map();
let vault;
function localVault(){
  if(!process.env.OMNI_VAULT_PASSPHRASE)return undefined;
  const home=process.env.OMNI_HOME||join(homedir(),'.omni');
  if(!isAbsolute(home))throw Error('Encrypted vault unavailable or locked');
  return vault??=new Vault(join(home,'oauth-vault'),process.env.OMNI_VAULT_PASSPHRASE);
}

export function accountName(value){
  const a=value===undefined?'default':value;
  if(typeof a!=='string'||!/^[A-Za-z0-9][A-Za-z0-9_-]{0,31}$/.test(a))throw Error('Invalid account alias');
  return a;
}
const sessionKey=(id,account)=>id+':'+account;

const same = (a,b) => typeof a==='string' && typeof b==='string' && Buffer.byteLength(a)===Buffer.byteLength(b) && timingSafeEqual(Buffer.from(a),Buffer.from(b));
function requireChannel(id) {
  if (!Object.hasOwn(channels,id)) throw Error('Unsupported OAuth channel');
  return channels[id];
}
export function trustedUrl(id,value) {
  const {domain}=requireChannel(id);
  const u=new URL(value instanceof Request?value.url:value);
  // No arbitrary host, URL credentials, redirects, IP literals, or non-HTTPS provider requests.
  const extra=(process.env.OMNI_OAUTH_TRUSTED_HOSTS||'').split(',').map(x=>x.trim()).filter(Boolean);
  if(u.protocol!=='https:' || u.username || u.password || (u.port && u.port!=='443') ||
    !(u.hostname===domain || u.hostname.endsWith('.'+domain) || extra.includes(u.hostname))) throw Error('Untrusted provider origin');
  return u;
}
export class SessionAuth {
  #creds=new Map(); #tokens; #issuer; #verifier; #discovery; #change;
  constructor(id,redirectUrl,onRedirect) {
    this.id=id;this.redirectUrl=redirectUrl;this.onRedirect=onRedirect;
    this.clientMetadata={client_name:'OMNI local runtime',redirect_uris:[redirectUrl],application_type:'native',token_endpoint_auth_method:'none'};
    this.sdkLogger=quiet;
  }
  clientInformation(ctx){return ctx?.issuer?this.#creds.get(ctx.issuer):undefined}
  saveClientInformation(info,ctx){if(ctx?.issuer){trustedUrl(this.id,ctx.issuer);this.#creds.set(ctx.issuer,info);this.#change?.()}}
  tokens(ctx){if(ctx?.issuer&&ctx.issuer!==this.#issuer)return undefined;return this.#tokens}
  saveTokens(t,ctx){
    const issuer=ctx?.issuer??this.#issuer??(this.#creds.size===1?[...this.#creds.keys()][0]:undefined);
    if(issuer)trustedUrl(this.id,issuer);
    if(this.#issuer&&issuer!==this.#issuer)throw Error('OAuth issuer mismatch');
    this.#issuer=issuer;this.#tokens=t;this.#change?.();
  }
  snapshot(){
    if(!this.#issuer||!this.#tokens||!this.#creds.has(this.#issuer))throw Error('OAuth session cannot be safely persisted');
    return {version:1,endpoint:requireChannel(this.id).url,redirectUrl:this.redirectUrl,issuer:this.#issuer,client:this.#creds.get(this.#issuer),tokens:this.#tokens};
  }
  restore(record){
    if(record?.version!==1||record.endpoint!==requireChannel(this.id).url||typeof record.issuer!=='string'||typeof record.tokens?.access_token!=='string'||typeof record.client?.client_id!=='string')throw Error('Invalid encrypted session');
    trustedUrl(this.id,record.issuer);
    const u=new URL(record.redirectUrl);
    if(u.protocol!=='http:'||u.hostname!=='127.0.0.1'||!u.port||u.pathname!=='/callback'||u.username||u.password||u.search||u.hash)throw Error('Invalid encrypted session');
    if(record.redirectUrl!==this.redirectUrl)throw Error('Invalid encrypted session');
    this.#creds.set(record.issuer,record.client);this.#issuer=record.issuer;this.#tokens=record.tokens;
  }
  setChange(fn){this.#change=fn}

  state(){return this.lastState=randomUUID()}
  saveCodeVerifier(v){this.#verifier=v}
  codeVerifier(){if(!this.#verifier)throw Error('Missing PKCE verifier');return this.#verifier}
  saveDiscoveryState(s){this.#discovery=s}
  discoveryState(){return this.#discovery}
  redirectToAuthorization(url){this.onRedirect(trustedUrl(this.id,url).href)}
  async validateResourceURL(serverUrl,resource){
    const expected=resourceUrlFromServerUrl(serverUrl);
    if(resource&&!checkResourceAllowed({requestedResource:expected,configuredResource:resource}))throw Error('OAuth resource mismatch');
    return expected;
  }
  invalidateCredentials(scope){
    if(scope==='all'||scope==='client')this.#creds.clear();
    if(scope==='all'||scope==='tokens'){this.#tokens=undefined;this.#issuer=undefined;}
    if(scope==='all'||scope==='verifier')this.#verifier=undefined;
    if(scope==='all'||scope==='discovery')this.#discovery=undefined;
    if(scope==='all'||scope==='tokens'||scope==='client')this.#change?.();
  }
}
function clientFor(){return new Client({name:'omni-local',version:'0.1.0-alpha.6'},{logger:quiet})}
function transportFor(id,auth){
  return new StreamableHTTPClientTransport(new URL(requireChannel(id).url),{
    authProvider:auth,redirectPolicy:'same-origin',fetch:(input,init)=>{trustedUrl(id,input);return fetch(input,{...init,redirect:'error'})}
  });
}
function summary(s){return {channel:s.id,account:s.account,state:s.state,authorization_url:s.state==='awaiting_user'?s.url:undefined,error:s.error}}
function closeCallback(s){clearTimeout(s.timer);s.server?.close();s.server?.closeIdleConnections?.()}
async function dispose(s){s.disposed=true;closeCallback(s);s.auth?.setChange(undefined);try{await s.client?.close()}catch{}s.auth?.invalidateCredentials('all')}
async function connect(s){
  s.client=clientFor();s.transport=transportFor(s.id,s.auth);
  await s.client.connect(s.transport);
  // Never treat an anonymously accessible endpoint as an authorized account.
  if(s.disposed||!s.auth.tokens())throw Error('No active OAuth session');
  const v=localVault();
  if(v){
    v.save(s.id,s.account,s.auth.snapshot());
    s.auth.setChange(()=>{
      if(s.auth.tokens()){
        // Do not write partially invalidated credentials.
        let record;try{record=s.auth.snapshot()}catch{v.remove(s.id,s.account);return}
        v.save(s.id,s.account,record);
      }else v.remove(s.id,s.account);
    });
  }
  s.state='authorized';s.url=undefined;closeCallback(s);
}
async function begin(id,account) {
  requireChannel(id);
  const key=sessionKey(id,account);
  // Check an existing record before replacing it, so a wrong password cannot overwrite it.
  localVault()?.load(id,account);
  if(sessions.has(key)){await dispose(sessions.get(key));sessions.delete(key)}
  if([...sessions.values()].filter(s=>s.id===id).length>=8)throw Error('Channel account limit reached');
  const s={id,account,state:'connecting',url:undefined};
  sessions.set(key,s);
  const callback=createServer((req,res)=>{
    const finish=(status,message)=>{res.writeHead(status,{'Content-Type':'text/plain; charset=utf-8','Cache-Control':'no-store','Referrer-Policy':'no-referrer','Content-Security-Policy':"default-src 'none'"});res.end(message)};
    let u;
    try{u=new URL(req.url,'http://'+s.host)}catch{return finish(400,'Invalid callback')}
    if(req.method!=='GET'||req.headers.host!==s.host||u.pathname!=='/callback'||s.state!=='awaiting_user'||!same(u.searchParams.get('state'),s.auth.lastState))return finish(400,'Invalid or expired callback');
    if(u.searchParams.has('error')||!u.searchParams.get('code')){
      s.state='failed';s.error='Authorization denied';s.url=undefined;finish(400,'Authorization denied. Return to OMNI.');closeCallback(s);return;
    }
    s.state='exchanging';s.url=undefined;
    finish(200,'Authorization response received. Return to OMNI to check connection status.');
    closeCallback(s);
    void (async()=>{try{
      if(s.disposed)return;
      await s.transport.finishAuth(u.searchParams);
      if(s.disposed){s.auth.invalidateCredentials("all");return;}
      await s.client.close();
      await connect(s);
    }catch{ s.state='failed';s.error='OAuth exchange or connection failed';await dispose(s); }})();
  });
  s.server=callback;
  await new Promise((resolve,reject)=>{callback.once('error',reject);callback.listen(0,'127.0.0.1',resolve)});
  s.host='127.0.0.1:'+callback.address().port;
  s.auth=new SessionAuth(id,'http://'+s.host+'/callback',url=>{s.url=url;s.state='awaiting_user'});
  s.timer=setTimeout(()=>{if(s.state!=='authorized'){s.state='failed';s.error='Authorization expired';s.url=undefined;void dispose(s)}},5*60*1000);
  s.timer.unref();
  try{await connect(s)}catch(e){
    if(!(e instanceof UnauthorizedError)||s.state!=='awaiting_user'){s.state='failed';s.error='OAuth discovery or connection failed';await dispose(s)}
  }
  return summary(s);
}
async function restore(id,account){
  const v=localVault();
  if(!v)throw Error('Encrypted vault is disabled');
  const record=v.load(id,account);
  if(!record)return {channel:id,account,state:'not_authorized'};
  const key=sessionKey(id,account);
  if(sessions.get(key)?.state==='authorized')return summary(sessions.get(key));
  if(sessions.has(key)){await dispose(sessions.get(key));sessions.delete(key)}
  if([...sessions.values()].filter(s=>s.id===id).length>=8)throw Error('Channel account limit reached');
  const s={id,account,state:'connecting',url:undefined};
  // Restoration must never open a new browser flow implicitly.
  s.auth=new SessionAuth(id,record.redirectUrl,()=>{throw Error('Interactive authorization required')});
  s.auth.restore(record);sessions.set(key,s);
  try{await connect(s)}catch{s.state='failed';s.error='Stored authorization could not be restored; use explicit login';await dispose(s)}
  return summary(s);
}
function authorized(id,account){requireChannel(id);const s=sessions.get(sessionKey(id,account));if(!s||s.state!=='authorized')throw Error('Authorize this channel first');return s}
function approved(id,name){
  let allowed={};
  try{allowed=JSON.parse(process.env.OMNI_OAUTH_ALLOWED_TOOLS||'{}')}catch{}
  return Array.isArray(allowed[id])&&allowed[id].includes(name);
}
export async function dispatch(q) {
  if(q.op==='channels')return Object.entries(channels).map(([id,v])=>({id,url:v.url,state:sessions.get(sessionKey(id,'default'))?.state||'not_authorized',accounts:[...sessions.values()].filter(s=>s.id===id).map(s=>({account:s.account,state:s.state}))}));
  const id=q.channel;requireChannel(id);const account=accountName(q.account);const key=sessionKey(id,account);
  if(q.op==='begin')return begin(id,account);
  if(q.op==='restore')return restore(id,account);
  if(q.op==='status')return sessions.has(key)?summary(sessions.get(key)):{channel:id,account,state:'not_authorized'};
  if(q.op==='logout'){const v=localVault();if(v){v.load(id,account);v.remove(id,account)}if(sessions.has(key)){await dispose(sessions.get(key));sessions.delete(key)}return {channel:id,account,state:'not_authorized',note:v?'Local memory and encrypted record removed; revoke the grant at the provider if required.':'Memory session removed; any disabled vault is unchanged.'}}
  const s=authorized(id,account);
  if(q.op==='tools'){
    const tools=[];let cursor;let pages=0;
    do{const r=await s.client.listTools(cursor?{cursor}:{});tools.push(...r.tools);cursor=r.nextCursor;}while(cursor&&++pages<8);
    return {channel:id,account,tools:tools.map(t=>({name:t.name,description:t.description,inputSchema:t.inputSchema,locally_approved:approved(id,t.name)})),truncated:!!cursor};
  }
  if(q.op==='call'){
    if(q.allow_credits!==true||!approved(id,q.tool))throw Error('Tool requires explicit local operator allowlist and credit opt-in');
    if(!q.arguments||typeof q.arguments!=='object'||Array.isArray(q.arguments))throw Error('Tool arguments must be an object');
    // No retry here: a timeout may already have spent credits.
    const r=await s.client.callTool({name:q.tool,arguments:q.arguments},{timeout:600000});
    if(JSON.stringify(r).length>8*1024*1024)throw Error('Provider result exceeds bridge response limit');
    return {channel:id,account,result:r};
  }
  throw Error('Unknown bridge operation');
}
if(process.argv[1]&&import.meta.url===pathToFileURL(process.argv[1]).href){
  // SDK diagnostics must never enter the private JSON-lines transport or log tokens.
  for(const key of ['log','info','warn','error','debug'])console[key]=()=>{};
  const lines=createInterface({input:process.stdin,crlfDelay:Infinity});
  for await(const line of lines){
    let q;try{
      if(Buffer.byteLength(line)>128*1024)throw Error('Request too large');
      q=JSON.parse(line);
      const result=await dispatch(q);
      process.stdout.write(JSON.stringify({id:q.id,ok:true,result})+'\n');
    }catch(e){process.stdout.write(JSON.stringify({id:q?.id??null,ok:false,error:e instanceof Error&&['Unsupported OAuth channel','Authorize this channel first','Tool requires explicit local operator allowlist and credit opt-in','Tool arguments must be an object','Unknown bridge operation','Provider result exceeds bridge response limit','Invalid account alias','Channel account limit reached','Encrypted vault unavailable or locked','Encrypted vault is disabled'].includes(e.message)?e.message:'Bridge request failed; no automatic retry'})+'\n')}
  }
  for(const s of sessions.values())await dispose(s);
}
