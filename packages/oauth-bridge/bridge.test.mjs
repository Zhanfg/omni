import { test } from 'node:test';
import assert from 'node:assert/strict';
import { SessionAuth, trustedUrl, dispatch } from './bridge.mjs';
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
