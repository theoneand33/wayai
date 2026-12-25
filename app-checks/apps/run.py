import sys,os,json,time,subprocess as sp,threading,http.server,base64,urllib.request,signal
from PIL import Image
sys.path.insert(0,"/t"); eng,app=sys.argv[1],sys.argv[2]; gpu="gpu" in sys.argv
O="/out/%s-%s%s"%(eng,app,"-gpu" if gpu else ""); EV=O+".ev"; open(EV,"w").close(); os.environ["EVFILE"]=EV
from rep import ev
class Hd(http.server.BaseHTTPRequestHandler):
    def log_message(*a): pass
    def do_GET(s): s.send_response(200); s.send_header("content-type","text/html"); s.end_headers(); s.wfile.write(open("/t/page.html","rb").read())
    def do_POST(s):
        d=json.loads(s.rfile.read(int(s.headers["content-length"]))); ev(d.pop("k"),**d); s.send_response(204); s.end_headers()
srv=http.server.ThreadingHTTPServer(("127.0.0.1",0),Hd); threading.Thread(target=srv.serve_forever,daemon=True).start()
URL="http://127.0.0.1:%d/"%srv.server_port; prof="/tmp/prof%d"%os.getpid(); os.makedirs(prof)
CH=["chromium-browser","--no-sandbox","--no-first-run","--password-store=basic","--disable-features=Translate","--user-data-dir="+prof,"--window-size=1280,800"]
if not gpu: CH+=["--enable-unsafe-swiftshader"]
APPS={"gtk3":(["python3","/t/gtkapp.py","3"],{}),"gtk4":(["python3","/t/gtkapp.py","4"],{}),"qt6":(["python3","/t/qtapp.py"],{"QT_QPA_PLATFORM":"wayland"}),
"x11":(["python3","/t/gtkapp.py","3"],{"GDK_BACKEND":"x11"}),"chromium":(CH+["--ozone-platform=wayland","--app="+URL],{}),"chromium-x11":(CH+["--ozone-platform=x11","--app="+URL],{}),
"firefox":(["firefox","--no-remote","--profile",prof,URL],{"MOZ_ENABLE_WAYLAND":"1"})}
open(prof+"/user.js","w").write('user_pref("browser.aboutwelcome.enabled",false);user_pref("datareporting.policy.dataSubmissionEnabled",false);user_pref("dom.disable_open_during_load",false);user_pref("browser.shell.checkDefaultBrowser",false);user_pref("termsofuse.bypassNotification",true);')
cmd,env=APPS[app]; log=open(O+".log","w")
class Mcp:
    n=0
    def tool(s,name,**a):
        s.n+=1; r=s.rpc({"jsonrpc":"2.0","id":s.n,"method":"tools/call","params":{"name":name,"arguments":a}})
        res=r.get("result",{}); 
        if "error" in r or res.get("isError"): print("  tool error",name,str(r)[:300],file=log,flush=True)
        return res
    def init(s): s.n+=1; r=s.rpc({"jsonrpc":"2.0","id":s.n,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}); s.rpc({"jsonrpc":"2.0","method":"notifications/initialized"},False)
    def img(s,r,p):
        for c in r.get("content",[]):
            if c["type"]=="image": open(p,"wb").write(base64.b64decode(c["data"])); return True
class Wayai(Mcp):
    def __init__(s):
        s.p=sp.Popen(["/bin-wayai/wayai","--no-auth","--listen","127.0.0.1:7999","--resolution","1280x800","--renderer","gpu" if gpu else "software"],stdout=log,stderr=log); s.sid=None
        for _ in range(60):
            try: s.init(); break
            except OSError: time.sleep(.1)
    def rpc(s,m,want=True):
        h={"content-type":"application/json","accept":"application/json, text/event-stream"}
        if s.sid: h["mcp-session-id"]=s.sid
        with urllib.request.urlopen(urllib.request.Request("http://127.0.0.1:7999/mcp",json.dumps(m).encode(),h),timeout=30) as r:
            s.sid=r.headers.get("mcp-session-id") or s.sid
            if not want: return
            if "event-stream" in r.headers.get("content-type",""):
                for l in r:
                    if l.startswith(b"data:") and l[5:].strip():
                        d=json.loads(l[5:]); 
                        if d.get("id")==m["id"]: return d
            return json.loads(r.read())
    def start(s): print(s.tool("launch",command=cmd[0],args=cmd[1:],env={**env,"EVFILE":EV}),file=log)
    def click(s,x,y): s.tool("click",x=int(x),y=int(y))
    def drag(s,a,b): s.tool("drag",from_x=int(a[0]),from_y=int(a[1]),to_x=int(b[0]),to_y=int(b[1]))
    def scroll(s,x,y,n): s.tool("scroll",x=int(x),y=int(y),dx=0,dy=n)
    def type(s,t): s.tool("type_text",text=t)
    def key(s,k): s.tool("key",key=k)
    def shot(s,p): return s.img(s.tool("screenshot"),p)
class Tess(Mcp):
    def __init__(s):
        s.p=sp.Popen(["/bin-ac/agent-compositor","--output-size","1280x800"],stdin=sp.PIPE,stdout=sp.PIPE,stderr=log,text=True); s.w=None; s.init()
    def rpc(s,m,want=True):
        s.p.stdin.write(json.dumps(m)+"\n"); s.p.stdin.flush()
        while want:
            d=json.loads(s.p.stdout.readline())
            if d.get("id")==m["id"]: return d
    def top(s):
        r=s.tool("list_windows"); L=r.get("structuredContent",{}).get("windows",[]); print(L,file=log,flush=True)
        w=max(L,key=lambda w:w["id"])["id"] if L else None
        if w!=s.w and w is not None:
            if s.w is None: s.tool("resize_window",window_id=w,size=[1280,800]); time.sleep(.7)
            s.w=w; s.tool("screenshot",window_id=w)
        return s.w
    def start(s): s.tool("start_app",program="/usr/bin/env",args=["%s=%s"%x for x in {**env,"EVFILE":EV}.items()]+cmd)
    def click(s,x,y): s.tool("left_click",window_id=s.top(),coordinate=[int(x),int(y)])
    def drag(s,a,b): s.tool("left_click_drag",window_id=s.top(),start_coordinate=[int(v) for v in a],coordinate=[int(v) for v in b])
    def scroll(s,x,y,n): s.tool("scroll",window_id=s.top(),coordinate=[int(x),int(y)],scroll_direction="down",scroll_amount=n)
    def type(s,t): s.tool("type",window_id=s.top(),text=t)
    def key(s,k): s.tool("key",window_id=s.top(),text=k)
    def shot(s,p): return s.img(s.tool("screenshot",window_id=s.top()),p)
class Sway:
    def __init__(s):
        open("/tmp/swayc","w").write("output HEADLESS-1 resolution 1280x800 position 0 0\ndefault_border none\ndefault_floating_border none\nxwayland enable\n")
        e={**os.environ,"WLR_BACKENDS":"headless","WLR_LIBINPUT_NO_DEVICES":"1","WLR_RENDERER":"gles2" if gpu else "pixman"}
        s.p=sp.Popen(["sway","--unsupported-gpu","-c","/tmp/swayc"],env=e,stdout=log,stderr=log); R=os.environ["XDG_RUNTIME_DIR"]
        for _ in range(80):
            w=[f for f in os.listdir(R) if f.startswith("wayland-") and not f.endswith("lock")]; i=[f for f in os.listdir(R) if f.startswith("sway-ipc")]
            if w and i: break
            time.sleep(.1)
        time.sleep(.4); os.environ["WAYLAND_DISPLAY"]=w[0]; os.environ["SWAYSOCK"]=R+"/"+i[0]; from vptr import Ptr; s.v=Ptr(); time.sleep(.3)
    def start(s): sp.run(["swaymsg","exec","--","env "+" ".join("'%s=%s'"%x for x in {**env,"EVFILE":EV}.items())+" "+" ".join("'%s'"%c for c in cmd)+" >>%s.log 2>&1"%O],stdout=log)
    def click(s,x,y): s.v.move(x,y); time.sleep(.03); s.v.btn(1); time.sleep(.03); s.v.btn(0)
    def drag(s,a,b):
        s.v.move(*a); time.sleep(.03); s.v.btn(1)
        for i in range(1,13): time.sleep(.016); s.v.move(a[0]+(b[0]-a[0])*i/12,a[1]+(b[1]-a[1])*i/12)
        time.sleep(.05); s.v.btn(0)
    def scroll(s,x,y,n):
        s.v.move(x,y); time.sleep(.03)
        for _ in range(n): s.v.scroll(1); time.sleep(.01)
    def type(s,t): [s.v.char(c) for c in t]
    def key(s,k): *m,k=k.split("+"); s.v.press({"Return":28,"Escape":1,"Down":108,"a":30,"c":46,"v":47}[k],4 if m else 0)
    def shot(s,p): return sp.run(["grim",p],stderr=log).returncode==0
def evs(): return [json.loads(l) for l in open(EV) if l.strip().endswith("}")]
def wait(k,f=lambda v:True,to=2.5,since=0):
    e=time.time()+to
    while time.time()<e:
        for x in evs()[since:]:
            if x["k"]==k and f(x.get("v")): return x
        time.sleep(.02)
R={}
def T(n,ok): R[n]=bool(ok); print(n,"ok" if ok else "FAIL",file=log,flush=True)
E={"wayai":Wayai,"ac":Tess,"sway":Sway}[eng]()
try:
    t=time.time(); E.start(); g=wait("geom",to=15); 
    if not g: E.shot(O+".png"); raise SystemExit("no window")
    R["start_s"]=round(time.time()-t,1)
    if eng=="ac": E.top()
    time.sleep(2 if "chrom" in app or app=="firefox" else 1.2); g=[x for x in evs() if x["k"]=="geom"][-1]; R["win"]=g["win"]; R["be"]=g["backend"][-60:]; G=g["g"]
    c=lambda n:(G[n][0]+min(G[n][2]/2,200),G[n][1]+G[n][3]/2)
    n=len(evs()); E.click(*c("e1")); time.sleep(.2); S="Hi ~{}| héñ €5 日本"; E.type(S); T("type",wait("e1",lambda v:v==S,since=n)); R["typed"]=max([x["v"] for x in evs() if x["k"]=="e1"] or [""],key=len)
    E.key("ctrl+a"); time.sleep(.1); E.key("ctrl+c"); time.sleep(.2); E.click(*c("e2")); time.sleep(.15); E.key("ctrl+v"); T("copypaste",wait("e2",lambda v:v and v==R["typed"]))
    if "menu" in G:
        n=len(evs()); E.click(*c("menu")); time.sleep(.6); E.shot(O+"-menu.png"); x,y=c("menu"); 
        hit=None
        E.key("Down"); E.key("Down"); E.key("Return"); T("menu_keys",wait("menu",since=n,to=1.5)); E.key("Escape"); time.sleep(.2)
        n=len(evs()); E.click(*c("menu")); time.sleep(.5); mx=(G["menu"][0]+(G["menu"][2]/2 if app in("gtk4","gtk3","x11") else 40)); E.click(mx,G["menu"][1]+G["menu"][3]+(42 if app in("gtk4","gtk3","x11") else 30)); T("menu_mouse",wait("menu",since=n,to=1.5)); 
        if not R["menu_mouse"]: E.key("Escape"); time.sleep(.2)
        n=len(evs()); E.click(*c("menu")); time.sleep(.4); E.key("Escape"); time.sleep(.3); E.click(*c("e2")); time.sleep(.1); E.type("z"); T("after_esc",wait("e2",lambda v:"z" in v,since=n))
    if "low" in G:
        n=len(evs()); E.click(*c("low")); time.sleep(.6); E.shot(O+"-low.png"); lx=G["low"][0]+(G["low"][2]/2 if app in("gtk4","gtk3","x11") else 40); E.click(lx,G["low"][1]-(42 if app in("gtk4","gtk3","x11") else 20)); T("menu_edge",wait("menu",since=n,to=1.5))
        if not R["menu_edge"]: E.key("Escape"); time.sleep(.3)
    n=len(evs()); E.click(*c("combo")); time.sleep(.6); E.shot(O+"-combo.png"); E.key("Down"); time.sleep(.1); E.key("Down"); time.sleep(.1); E.key("Return"); T("dropdown",wait("combo",since=n)); 
    n=len(evs()); a=(G["scale"][0]+9,c("scale")[1]); E.drag(a,(G["scale"][0]+G["scale"][2]*.6,a[1])); T("drag",wait("scale",lambda v:v>40,since=n))
    n=len(evs()); E.scroll(*c("scroll"),5); time.sleep(.1); "x11" in app and E.scroll(*c("scroll"),5); T("scroll",wait("scroll",lambda v:v>0,since=n))
    if "src" in G: n=len(evs()); f=lambda q:(G[q][0]+100,G[q][1]+30); E.drag(f("src"),f("dst")); T("dragdrop",wait("dnd",since=n))
    n=len(evs()); E.click(*c("dlg")); ok=wait("second_open",since=n,to=6); time.sleep(1.2 if "src" in G else .6); E.shot(O+"-dialog.png"); E.type("dlg"); T("dialog_type",ok and wait("second",lambda v:v=="dlg",since=n)); E.key("Return"); T("dialog_close",wait("second_ok",since=n)); time.sleep(.6)
    if eng=="ac": E.w=E.top()
    n=len(evs()); E.click(*c("e2")); time.sleep(.15); E.type("q"); T("focus_back",wait("e2",lambda v:"q" in v,since=n))
    ts=[]
    for i in range(8): t=time.time(); E.shot(O+".png"); ts.append(time.time()-t)
    R["shot_ms"]=round(sorted(ts)[4]*1000); R["size"]=Image.open(O+".png").size
    ts=[]
    for i in range(6):
        n=len(evs()); t=time.time(); E.type("k"); x=wait("e2",since=n); ts.append(x["t"]-t if x else 9)
    R["key_ms"]=round(sorted(ts)[3]*1000)
    f=[x["fps"] for x in evs() if x["k"]=="geom" and "fps" in x]; 
    if f: R["fps"]=sorted(f)[len(f)//2]
    pid=E.p.pid; j=lambda:sum(map(int,open("/proc/%d/stat"%pid).read().rsplit(")",1)[1].split()[11:13])); a=j(); time.sleep(2); R["cpu%"]=round((j()-a)/2); R["rss_mb"]=round(int(next(l for l in open("/proc/%d/status"%pid) if l.startswith("VmRSS")).split()[1])/1024)
except BaseException as e:
    import traceback; traceback.print_exc(file=log); R["error"]=repr(e)[:160]
R["alive"]=E.p.poll() is None
print(json.dumps({"engine":eng,"app":app,"gpu":gpu,**R},ensure_ascii=False),flush=True); os._exit(0)
