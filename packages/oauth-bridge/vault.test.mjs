import {test} from 'node:test';
import assert from 'node:assert/strict';
import {mkdtempSync,rmSync,readFileSync,writeFileSync,copyFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {createHash} from 'node:crypto';
const filename=(c,a)=>createHash('sha256').update(c+'\0'+a).digest('hex')+'.json';
import {Vault} from './vault.mjs';
test('encrypted persistence, wrong password, tampering, account binding and deletion',()=>{
 const dir=mkdtempSync(join(tmpdir(),'omni-vault-'));
 try{
  const v=new Vault(dir,'mock-test-passphrase-only');
  const record={tokens:{access_token:'mock-token-never-real'}};
  v.save('recraft.mcp','default',record);
  const file=join(dir,filename('recraft.mcp','default'));
  assert(!readFileSync(file,'utf8').includes('mock-token-never-real'));
  assert.deepEqual(new Vault(dir,'mock-test-passphrase-only').load('recraft.mcp','default'),record);
  assert.throws(()=>new Vault(dir,'different-test-passphrase').load('recraft.mcp','default'));
  copyFileSync(file,join(dir,filename('recraft.mcp','studio')));
  assert.throws(()=>v.load('recraft.mcp','studio'));
  const data=JSON.parse(readFileSync(file,'utf8'));const b=Buffer.from(data.data,'base64');b[0]^=1;data.data=b.toString('base64');writeFileSync(file,JSON.stringify(data));
  assert.throws(()=>v.load('recraft.mcp','default'));
  v.remove('recraft.mcp','default');assert.equal(v.load('recraft.mcp','default'),undefined);
  assert.throws(()=>v.load('recraft.mcp','../bad'));
 }finally{rmSync(dir,{recursive:true,force:true})}
});
