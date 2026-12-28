"""Makes src/telemetry.json, the empty frame of the local API, from the Star Citizen SDK:

  python tools/shape.py SDK/crates/sc-telemetry-proto/proto/sc/game/telemetry/v1 > src/telemetry.json
"""
import re,json,sys
t=re.sub(r'//.*','',''.join(open(sys.argv[1] + '/' + f, encoding='utf-8').read() for f in ('types.proto', 'api.proto')))
msgs={};enums={}
def parse(src,scope=''):
    for m in re.finditer(r'\b(message|enum)\s+(\w+)\s*\{',src):
        d=1;i=m.end()
        while d: d+= {'{':1,'}':-1}.get(src[i],0); i+=1
        b=src[m.end():i-1]
        if m[1]=='enum': enums[m[2]]=re.search(r'(\w+)\s*=\s*0;',b)[1]
        else: msgs[m[2]]=re.sub(r'enum\s+\w+\s*\{[^}]*\}','',b)
parse(t)
def shape(n):
    o={}
    for rep,typ,name in ((r,t.split('.')[-1],x) for r,t,x in re.findall(r'(repeated |optional )?([\w.]+)\s+(\w+)\s*=\s*\d+;',msgs[n])):
        o[name]=None if rep=='repeated ' else enums[typ] if typ in enums else shape(typ) if typ in msgs else None
    return o
print(json.dumps(shape('TelemetryStreamResponse'),indent=1))
