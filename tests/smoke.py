import json, os, pathlib, subprocess, tempfile, time, urllib.request, urllib.error, sys, base64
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
    env=dict(os.environ,OMNI_HOME=str(root/"data"),OMNI_LOCAL_TOKEN=token,PATH=str(root)+os.pathsep+os.environ["PATH"],OPENAI_API_KEY="mock-not-real")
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
        assert json.loads(req("/v1/auth/status"))["billing_mode"]=="subscription"
        assert json.loads(req("/v1/quota"))["rateLimits"]["primary"]["usedPercent"]==25
        a=json.loads(req("/v1/images/generations","POST",{"prompt":"test"}))
        assert a["mime_type"]=="image/png"
        assert req("/v1/assets/"+a["id"]).startswith(b"\x89PNG")
    finally:
        p.terminate(); p.wait(timeout=10)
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
