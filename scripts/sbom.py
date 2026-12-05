#!/usr/bin/env python3
"""Emit a CycloneDX 1.5 dependency SBOM from locked Cargo metadata."""
import json, pathlib, subprocess, sys, uuid
from urllib.parse import quote

target=next(x.split(': ',1)[1] for x in subprocess.check_output(['rustc','-vV'],text=True).splitlines() if x.startswith('host: '))
m=json.loads(subprocess.check_output(['cargo','metadata','--locked','--format-version','1','--filter-platform',target],text=True))
nodes={n['id']:n for n in m['resolve']['nodes']}
packages={p['id']:p for p in m['packages']}
root=m['resolve']['root']
def component(p):
    c={'type':'application' if p['id']==root else 'library','bom-ref':p['id'],'name':p['name'],'version':p['version'],'purl':'pkg:cargo/'+quote(p['name'])+'@'+quote(p['version'])}
    if p.get('license'): c['licenses']=[{'expression':p['license']}]
    return c
# Include the resolved graph, including build and development dependencies.
data={'$schema':'http://cyclonedx.org/schema/bom-1.5.schema.json','bomFormat':'CycloneDX','specVersion':'1.5','serialNumber':'urn:uuid:'+str(uuid.uuid4()),'version':1,
      'metadata':{'component':component(packages[root]),'properties':[{'name':'omni:target','value':target},{'name':'omni:scope','value':'resolved Cargo dependency graph including build/dev dependencies'}]},
      'components':[component(packages[i]) for i in sorted(nodes) if i!=root],
      'dependencies':[{'ref':i,'dependsOn':sorted(n['dependencies'])} for i,n in sorted(nodes.items())]}
pathlib.Path(sys.argv[1]).write_text(json.dumps(data,indent=2)+'\n',encoding='utf-8')
