import json, os, pathlib, subprocess, tempfile, sys, time, urllib.request
binary=str(pathlib.Path(sys.argv[1]).absolute())
token="local-test-only-"+("x"*40)
with tempfile.TemporaryDirectory() as d:
    env=dict(os.environ,OMNI_HOME=d,OMNI_LOCAL_TOKEN=token)
    env.pop("OMNI_OAUTH_BRIDGE",None)
    env.pop("OMNI_NODE_BINARY",None)
    p=subprocess.Popen([binary,"serve"],env=env,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
    try:
        for _ in range(100):
            try:
                r=urllib.request.Request("http://127.0.0.1:18360/v1/channels",headers={"Authorization":"Bearer "+token})
                with urllib.request.urlopen(r,timeout=2) as f: channels=json.load(f)
                break
            except OSError:time.sleep(.1)
        else: raise RuntimeError("Packaged bridge unavailable")
        assert len(channels)==4 and all(x["state"]=="not_authorized" for x in channels),channels
    finally:
        p.terminate()
        # wrapper forwards TERM to native child; ensure completion.
        p.wait(timeout=10)
print("Packaged OAuth bridge starts without extra install or vendor contact")
