# A held virtual pointer for wlroots, spoken over the raw Wayland wire.
import threading,socket,struct,os,time
class Ptr:
    def __init__(s,W=1280,H=800):
        s.W,s.H=W,H; s.c=socket.socket(socket.AF_UNIX); s.c.connect(os.path.join(os.environ["XDG_RUNTIME_DIR"],os.environ["WAYLAND_DISPLAY"]))
        s.req(1,1,struct.pack("<I",2)); s.req(1,0,struct.pack("<I",3)); g={}; buf=b""; done=False
        while not done:
            buf+=s.c.recv(65536)
            while len(buf)>=8:
                o,x=struct.unpack("<II",buf[:8]); n=x>>16
                if len(buf)<n: break
                b=buf[8:n]; 
                if o==2 and x&0xffff==0:
                    name,l=struct.unpack("<II",b[:8]); i=b[8:8+l-1].decode(); g[i]=(name,struct.unpack("<I",b[8+(l+3&~3):][:4])[0])
                if o==3: done=True
                buf=buf[n:]
        def bind(i,n):
            e=i.encode()+b"\0"; e+=b"\0"*(-len(e)%4); s.req(2,0,struct.pack("<II",g[i][0],len(i)+1)+e+struct.pack("<II",1,n))
        bind("zwlr_virtual_pointer_manager_v1",4); s.req(4,0,struct.pack("<II",0,5))
        bind("wl_seat",6); bind("zwp_virtual_keyboard_manager_v1",7); s.req(7,0,struct.pack("<II",6,8))
        import tempfile,array; s.x={c:183+i for i,c in enumerate("éñ€日本")}
        km='xkb_keymap { xkb_keycodes { include "evdev+aliases(qwerty)" }; xkb_types { include "complete" }; xkb_compatibility { include "complete" }; xkb_symbols { include "pc+us+inet(evdev)" '+" ".join("replace key <FK%d> { type=\"ONE_LEVEL\", symbols[1]=[ U%04X ] };"%(13+i,ord(c)) for i,c in enumerate("éñ€日本"))+' }; };'
        f=tempfile.TemporaryFile(); f.write(km.encode()+b"\0"); f.flush(); s.c.sendmsg([struct.pack("<IIII",8,16<<16,1,len(km)+1)],[(socket.SOL_SOCKET,socket.SCM_RIGHTS,array.array("i",[f.fileno()]))]); s.f=f; s.mods(0)
        threading.Thread(target=s.drain,daemon=True).start()
    def drain(s):
        while s.c.recv(65536): pass
    def mods(s,m): s.req(8,2,struct.pack("<IIII",m,0,0,0))
    def press(s,k,m=0):
        if m: s.mods(m)
        for d in(1,0): s.req(8,1,struct.pack("<III",s.t(),k,d)); time.sleep(.004)
        if m: s.mods(0)
    def char(s,c):
        rows=[("`1234567890-=","~!@#$%^&*()_+",[41]+list(range(2,14))),("qwertyuiop[]","QWERTYUIOP{}",range(16,28)),("asdfghjkl;'","ASDFGHJKL:\"",range(30,41)),("\\","|",[43]),("zxcvbnm,./","ZXCVBNM<>?",range(44,54)),(" "," ",[57])]
        if c in s.x: return s.press(s.x[c])
        for lo,hi,k in rows:
            if c in lo: return s.press(list(k)[lo.index(c)])
            if c in hi: return s.press(list(k)[hi.index(c)],1)
    def req(s,o,op,b=b""): s.c.sendall(struct.pack("<II",o,(len(b)+8)<<16|op)+b)
    def t(s): return int(time.monotonic()*1000)&0xffffffff
    def move(s,x,y): s.req(5,1,struct.pack("<IIIII",s.t(),int(x),int(y),s.W,s.H)); s.req(5,4)
    def btn(s,d,b=0x110): s.req(5,2,struct.pack("<III",s.t(),b,int(d))); s.req(5,4)
    def scroll(s,n):
        s.req(5,5,struct.pack("<I",0)); s.req(5,7,struct.pack("<IIii",s.t(),0,int(15*n*256),n)); s.req(5,4)
