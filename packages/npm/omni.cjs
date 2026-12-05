#!/usr/bin/env node
const {spawnSync}=require('node:child_process');
const {join}=require('node:path');
const {existsSync}=require('node:fs');
const target=process.platform+'-'+process.arch;
const binary=join(__dirname,'native',target,process.platform==='win32'?'omni.exe':'omni');
if(!existsSync(binary)){console.error('OMNI native binary not bundled for '+target);process.exit(1);}
const r=spawnSync(binary,process.argv.slice(2),{stdio:'inherit',shell:false});
if(r.error){console.error('OMNI could not start');process.exit(1);}
process.exit(r.status??1);
