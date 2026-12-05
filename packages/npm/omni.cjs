#!/usr/bin/env node
const {spawn}=require('node:child_process');
const {join}=require('node:path');
const {existsSync}=require('node:fs');
const target=process.platform+'-'+process.arch;
const binary=join(__dirname,'native',target,process.platform==='win32'?'omni.exe':'omni');
if(!existsSync(binary)){console.error('OMNI native binary not bundled for '+target);process.exit(1);}
const env={...process.env};
if(!env.OMNI_OAUTH_BRIDGE&&existsSync(join(__dirname,'bridge.mjs')))env.OMNI_OAUTH_BRIDGE=join(__dirname,'bridge.mjs');
if(!env.OMNI_NODE_BINARY)env.OMNI_NODE_BINARY=process.execPath;
const r=spawn(binary,process.argv.slice(2),{stdio:'inherit',shell:false,env});
for(const sig of ['SIGINT','SIGTERM'])process.on(sig,()=>{if(r.exitCode===null)r.kill(sig);});
r.on('error',()=>{console.error('OMNI could not start');process.exitCode=1;});
r.on('exit',(code,signal)=>{process.exitCode=code??(signal==='SIGINT'?130:signal==='SIGTERM'?143:1);});
