import json, os, pathlib, subprocess, tempfile, time, urllib.request, urllib.error, sys, base64, shutil, uuid
def req(path, method="GET", data=None, auth=True):
    headers={"Content-Type":"application/json"}
    if auth: headers["Authorization"]="Bearer "+token
    r=urllib.request.Request("http://127.0.0.1:18360"+path, data=None if data is None else json.dumps(data).encode(),headers=headers,method=method)
    with urllib.request.urlopen(r,timeout=10) as x: return x.read()
binary=str(pathlib.Path(sys.argv[1]).resolve())
token="test-only-"+("x"*40)
with tempfile.TemporaryDirectory() as d:
    root=pathlib.Path(d)
    codex=root/"codex"
    codex.write_text("""#!/usr/bin/env python3
import json,sys,os,base64
assert "OPENAI_API_KEY" not in os.environ
assert "OMNI_LOCAL_TOKEN" not in os.environ
assert "OMNI_VAULT_PASSPHRASE" not in os.environ
def send(x): print(json.dumps(x),flush=True)
for line in sys.stdin:
    q=json.loads(line); m=q.get("method"); i=q.get("id")
    if i is None: continue
    result={}
    if m=="account/read": result={"account":{"type":"apiKey" if os.environ.get("OMNI_TEST_API") else "chatgpt","planType":"plus"}}
    elif m=="account/rateLimits/read": result={"rateLimits":{"primary":{"usedPercent":25}}}
    elif m=="thread/start": result={"thread":{"id":"test-thread"}}
    send({"id":i,"result":result})
    if m=="turn/start":
        send({"method":"item/completed","params":{"threadId":"test-thread","item":{"type":"imageGeneration","result":"iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jrZkAAAAASUVORK5CYII="}}})
        send({"method":"turn/completed","params":{"threadId":"test-thread","turn":{"status":"completed"}}})
""")
    codex.chmod(0o700)
    grok=root/"grok"
    grok.write_text("""#!/usr/bin/env python3
import json,sys,os
assert "XAI_API_KEY" not in os.environ
assert "OMNI_LOCAL_TOKEN" not in os.environ
assert "OMNI_VAULT_PASSPHRASE" not in os.environ
if sys.argv[1:]==["login","--device-auth"]:sys.exit(0)
assert sys.argv[1:]==["--no-auto-update","agent","stdio"]
for line in sys.stdin:
 q=json.loads(line)
 if q["method"]=="initialize":
  assert q["params"]["clientCapabilities"]["terminal"]==False
  result={"authMethods":[{"id":"cached_token"}]}
 elif q["method"]=="authenticate":
  assert q["params"]["methodId"]=="cached_token"
  result={}
 else:sys.exit(3)
 print(json.dumps({"jsonrpc":"2.0","id":q["id"],"result":result}),flush=True)
""")
    grok.chmod(0o700)
    env=dict(os.environ,OMNI_HOME=str(root/"data"),OMNI_LOCAL_TOKEN=token,PATH=str(root)+os.pathsep+os.environ["PATH"],OPENAI_API_KEY="mock-not-real")
    env["XAI_API_KEY"]="mock-not-real"
    env["OMNI_VAULT_PASSPHRASE"]="mock-passphrase-not-real"
    subprocess.run([binary,"login","grok","--device-auth"],env=env,check=True,timeout=10)
    cli=json.loads(subprocess.check_output([binary,"cli-status","grok"],env=env,timeout=30))
    assert cli["authentication"]=="official_cli_cached_token_accepted" and not cli["generation_verified"]
    # Mock the local bridge process; no account or vendor endpoint is contacted.
    bridge=root/"mock-bridge.mjs"
    bridge.write_text("""import {createInterface} from 'node:readline';
if(process.env.OMNI_LOCAL_TOKEN)process.exit(2);
const sessions=new Set();
for await(const line of createInterface({input:process.stdin})){
 const q=JSON.parse(line); let r; const key=q.channel+":"+(q.account||"default");
 if(q.op==='begin'||q.op==='restore'){sessions.add(key);r={channel:q.channel,state:'authorized'}}
 else if(q.op==='status'){r={channel:q.channel,state:sessions.has(key)?'authorized':'not_authorized'}}
 else if(q.op==='logout'){sessions.delete(key);r={state:'not_authorized'}}
 else if(q.op==='tools'&&sessions.has(key)){r={tools:[{name:'mock_generate',locally_approved:true,inputSchema:{type:'object',properties:{prompt:{type:'string'}},required:['prompt']}}]}}
 else if(q.op==='call'&&sessions.has(key)&&q.allow_credits===true){r={channel:q.channel,result:{content:[{type:'text',text:'mock upstream result'},{type:'image',mimeType:'image/png',data:'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jrZkAAAAASUVORK5CYII='},{type:'audio',mimeType:'audio/wav',data:'UklGRjAwMDBXQVZFMDAwMA=='}]}}}
 else{process.stdout.write(JSON.stringify({id:q.id,ok:false,error:'Not authorized'})+'\\n');continue}
 process.stdout.write(JSON.stringify({id:q.id,ok:true,result:r})+'\\n');
}""")
    if shutil.which("node"):env["OMNI_OAUTH_BRIDGE"]=str(bridge)
    env["OMNI_MEDIA_MAP"]=json.dumps({"recraft.mcp":{"image":{"tool":"mock_generate","fields":{"prompt":"prompt"}}}})
    p=subprocess.Popen([binary,"serve"],env=env,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
    try:
        for _ in range(50):
            try: assert json.loads(req("/health"))["ok"];break
            except (OSError,urllib.error.URLError): time.sleep(.1)
        else: raise RuntimeError("REST unavailable")
        try: req("/health",auth=False); raise AssertionError("Unauthorized access accepted")
        except urllib.error.HTTPError as e: assert e.code==401
        for bad in [{"prompt":"test","provider":"grok"},{"prompt":"test","provider":123},{"prompt":"test","billing_mode":"api"}]:
            try: req("/v1/images/generations","POST",bad); raise AssertionError("Invalid provider/billing accepted")
            except urllib.error.HTTPError as e: assert e.code==400
        raw=base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jrZkAAAAASUVORK5CYII=")
        def import_asset(data,mime,auth=True):
            headers={"Content-Type":mime}
            if auth:headers["Authorization"]="Bearer "+token
            with urllib.request.urlopen(urllib.request.Request("http://127.0.0.1:18360/v1/assets/import",data=data,headers=headers,method="POST"),timeout=10) as f:return json.load(f)
        imported=import_asset(raw,"image/png")
        assert req("/v1/assets/"+imported["id"])==raw
        for data,mime,auth,status in [(b"<html/>","image/png",True,400),(raw,"image/png",False,401)]:
            try: import_asset(data,mime,auth);raise AssertionError("Invalid import allowed")
            except urllib.error.HTTPError as e:assert e.code==status
        assert b"OMNI" in req("/ui",auth=False)
        assert b"fetch" in req("/ui.js",auth=False)
        http_init=json.loads(req("/mcp","POST",{"jsonrpc":"2.0","id":11,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}))
        assert http_init["result"]["protocolVersion"]=="2025-11-25"
        http_tools=json.loads(req("/mcp","POST",{"jsonrpc":"2.0","id":12,"method":"tools/list"}))
        assert any(x["name"]=="job_submit" for x in http_tools["result"]["tools"])
        queued=json.loads(req("/v1/jobs","POST",{"kind":"image","request":{"prompt":"test async"}}))
        for _ in range(60):
            job=json.loads(req("/v1/jobs/"+queued["id"]))
            if job["status"] in ("completed","failed","unknown_submission"):break
            time.sleep(.1)
        assert job["status"]=="completed",job
        assert job["result"]["channel"]=="openai.codex-app-server"
        if shutil.which("node"):
            channel={"channel":"recraft.mcp"}
            assert json.loads(req("/v1/channels/auth/begin","POST",channel))["state"]=="authorized"
            assert json.loads(req("/v1/channels/auth/status","POST",channel))["state"]=="authorized"
            second=dict(channel,account="studio-2")
            assert json.loads(req("/v1/channels/auth/status","POST",second))["state"]=="not_authorized"
            assert json.loads(req("/v1/channels/auth/restore","POST",second))["state"]=="authorized"
            assert json.loads(req("/v1/channels/auth/logout","POST",second))["state"]=="not_authorized"
            assert json.loads(req("/v1/channels/auth/status","POST",channel))["state"]=="authorized"
            tools=json.loads(req("/mcp","POST",{"jsonrpc":"2.0","id":13,"method":"tools/call","params":{"name":"channel_tools","arguments":channel}}))
            assert tools["result"]["structuredContent"]["tools"][0]["name"]=="mock_generate"
            args=dict(channel,tool="mock_generate",arguments={},allow_credits=True)
            called=json.loads(req("/mcp","POST",{"jsonrpc":"2.0","id":14,"method":"tools/call","params":{"name":"channel_call","arguments":args}}))
            assert called["result"]["content"][0]["text"]=="mock upstream result"
            assets=called["result"]["structuredContent"]["assets"]
            assert len(assets)==2
            assert req("/v1/assets/"+assets[0]["id"]).startswith(b"\x89PNG")
            audio=json.loads(req("/mcp","POST",{"jsonrpc":"2.0","id":15,"method":"tools/call","params":{"name":"asset_read","arguments":{"id":assets[1]["id"]}}}))
            assert audio["result"]["content"][0]["type"]=="audio"
            request={"type":"image","channel":"recraft.mcp","prompt":"mock mapped image","billing_mode":"account_credits","allow_credits":True}
            mapped=json.loads(req("/v1/media/generations","POST",request))
            assert len(mapped["assets"])==2 and "data" not in mapped["result"]["content"][1]
            try: req("/v1/media/generations","POST",dict(request,allow_credits=False)); raise AssertionError("Credit opt-in bypassed")
            except urllib.error.HTTPError as e: assert e.code==400
            try: req("/v1/media/generations","POST",dict(request,aspect_ratio="16:9")); raise AssertionError("Unsupported field silently accepted")
            except urllib.error.HTTPError as e: assert e.code==400
            assert json.loads(req("/v1/channels/auth/logout","POST",channel))["state"]=="not_authorized"
        assert json.loads(req("/v1/auth/status"))["billing_mode"]=="subscription"
        assert json.loads(req("/v1/quota"))["rateLimits"]["primary"]["usedPercent"]==25
        a=json.loads(req("/v1/images/generations","POST",{"prompt":"test"}))
        assert a["mime_type"]=="image/png"
        assert req("/v1/assets/"+a["id"]).startswith(b"\x89PNG")
    finally:
        p.terminate(); p.wait(timeout=10)
    history=root/"data"/"job-history"
    persisted=json.loads((history/(queued["id"]+".json")).read_text())
    assert persisted["status"]=="completed" and "test async" not in json.dumps(persisted)
    interrupted=str(uuid.uuid4())
    (history/(interrupted+".json")).write_text(json.dumps({"id":interrupted,"kind":"media","status":"running"}))
    p=subprocess.Popen([binary,"serve"],env=env,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
    try:
        for _ in range(50):
            try: assert json.loads(req("/health"))["ok"];break
            except OSError:time.sleep(.1)
        else:raise RuntimeError("REST restart unavailable")
        recovered=json.loads(req("/v1/jobs/"+queued["id"]))
        assert recovered["status"]=="completed" and recovered["result"]["id"]==job["result"]["id"]
        assert json.loads(req("/v1/jobs/"+interrupted))["status"]=="unknown_submission"
    finally:
        p.terminate();p.wait(timeout=10)
    m=subprocess.run([binary,"mcp"],input='{"jsonrpc":"2.0","id":1,"method":"initialize"}\n{"jsonrpc":"2.0","id":2,"method":"tools/list"}\n{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"provider_status"}}\n',text=True,capture_output=True,env=env,timeout=20,check=True)
    results=[json.loads(line) for line in m.stdout.splitlines()]
    r=subprocess.run([binary,"mcp"],input=json.dumps({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"asset_read","arguments":{"id":a["id"]}}})+"\n",text=True,capture_output=True,env=env,timeout=20,check=True)
    item=json.loads(r.stdout)["result"]["content"][0]
    assert item["type"]=="image" and base64.b64decode(item["data"]).startswith(b"\x89PNG")
    assert results[0]["result"]["serverInfo"]["name"]=="omni"
    assert any(x["name"]=="image_generate" for x in results[1]["result"]["tools"])
    assert results[2]["result"]["structuredContent"]["billing_mode"]=="subscription"
    bad=subprocess.run([binary,"status"],env=dict(env,OMNI_TEST_API="1"),capture_output=True,timeout=20)
    assert bad.returncode!=0
print("REST, MCP, mocked image generation, quota, asset and API-key refusal passed")
