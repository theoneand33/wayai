import json,os,time
F=os.environ.get("EVFILE","/tmp/ev.jsonl")
def ev(k,**v):
    with open(F,"a") as f: f.write(json.dumps({"k":k,"t":time.time(),**v})+"\n")
