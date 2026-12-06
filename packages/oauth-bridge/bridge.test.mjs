import { test } from 'node:test';
import assert from 'node:assert/strict';
import { SessionAuth, trustedUrl, dispatch, accountName } from './bridge.mjs';
test('provider isolation and HTTPS only',()=>{
  assert.equal(trustedUrl('recraft.mcp','https://mcp.recraft.ai/mcp').hostname,'mcp.recraft.ai');
  for(const bad of ['http://mcp.recraft.ai/mcp','https://recraft.ai.evil.test','https://127.0.0.1','https://user@recraft.ai','https://recraft.ai:444'])assert.throws(()=>trustedUrl('recraft.mcp',bad));
});
test('memory credentials and issuer isolation',()=>{
  const a=new SessionAuth('recraft.mcp','http://127.0.0.1:1234/callback',()=>{});
  a.saveClientInformation({client_id:'test'},{issuer:'https://recraft.ai'});assert.equal(a.clientInformation({issuer:'https://recraft.ai'}).client_id,'test');assert.equal(a.clientInformation({issuer:'https://evil.test'}),undefined);
  assert.notEqual(a.state(),a.state());a.saveCodeVerifier('test');assert.equal(a.codeVerifier(),'test');
  a.saveTokens({access_token:'mock-not-real'});a.invalidateCredentials('all');assert.equal(a.tokens(),undefined);assert.throws(()=>a.codeVerifier());
});
test('no network for status; unsupported channels and unauthorized tool calls fail',async()=>{
  assert.equal((await dispatch({op:'channels'})).length,4);
  assert.equal((await dispatch({op:'status',channel:'recraft.mcp'})).state,'not_authorized');
  await assert.rejects(()=>dispatch({op:'call',channel:'recraft.mcp',tool:'generate',allow_credits:true,arguments:{}}));
  await assert.rejects(()=>dispatch({op:'status',channel:'unknown'}));
});

test('explicit account aliases and status isolation',async()=>{
  assert.equal(accountName(undefined),'default');
  assert.equal(accountName('studio-2'),'studio-2');
  for(const x of ['../secret','a:b','',null,123])assert.throws(()=>accountName(x));
  const v=await dispatch({op:'status',channel:'recraft.mcp',account:'studio-2'});
  assert.equal(v.account,'studio-2');assert.equal(v.state,'not_authorized');
  await assert.rejects(()=>dispatch({op:'call',channel:'recraft.mcp',account:'studio-2',tool:'generate',allow_credits:true,arguments:{}}));
});

test('restored credentials remain scoped to issuer and endpoint',()=>{
 const a=new SessionAuth('recraft.mcp','http://127.0.0.1:1234/callback',()=>{});
 const ctx={issuer:'https://recraft.ai'};
 a.saveClientInformation({client_id:'mock-only'},ctx);
 a.saveTokens({access_token:'mock-only-token'},ctx);
 const snapshot=a.snapshot();
 const b=new SessionAuth('recraft.mcp',snapshot.redirectUrl,()=>{});
 b.restore(snapshot);
 assert.deepEqual(b.tokens(ctx),{access_token:'mock-only-token'});
 assert.equal(b.tokens({issuer:'https://evil.test'}),undefined);
 assert.throws(()=>b.restore({...snapshot,endpoint:'https://evil.test/mcp'}));
 assert.throws(()=>b.restore({...snapshot,redirectUrl:'https://evil.test/callback'}));
 assert.throws(()=>b.saveTokens({access_token:'mock-other'},{issuer:'https://other.recraft.ai'}));
 b.invalidateCredentials('all');
 assert.throws(()=>b.snapshot());
});
