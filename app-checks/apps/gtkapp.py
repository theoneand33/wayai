import sys,gi,os
V=sys.argv[1]; gi.require_version("Gtk",V+".0")
from gi.repository import Gtk,GLib,Gio,Gdk
from rep import ev
G4=V=="4"
def put(b,w,exp=False):
    if G4: b.append(w); w.set_vexpand(exp)
    else: b.pack_start(w,exp,exp,0)
def second(app,parent,modal):
    w=Gtk.Window(title="second",application=app); w.set_default_size(400,200)
    if modal: w.set_transient_for(parent); w.set_modal(True)
    e=Gtk.Entry(); e.connect("changed",lambda e:ev("second",v=e.get_text()))
    e.connect("activate",lambda e:(ev("second_ok"),w.close()))
    (w.set_child if G4 else w.add)(e)
    w.present() if G4 else w.show_all(); e.grab_focus(); ev("second_open")
def act(app):
    w=Gtk.ApplicationWindow(application=app,title="main"); w.set_default_size(1280,800)
    b=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=12); W={}
    for n in("e1","e2"):
        e=Gtk.Entry(); e.connect("changed",lambda e,n=n:ev(n,v=e.get_text())); put(b,e); W[n]=e
    m=Gio.Menu(); 
    for i in(1,2,3): m.append("Item %d"%i,"app.i%d"%i)
    for i in(1,2,3):
        a=Gio.SimpleAction.new("i%d"%i,None); a.connect("activate",lambda a,p,i=i:ev("menu",v=i)); app.add_action(a)
    mb=Gtk.MenuButton(menu_model=m); (mb.set_label("Menu") if G4 else mb.add(Gtk.Label(label="Menu"))); put(b,mb); W["menu"]=mb
    d=Gtk.ComboBoxText(); [d.append_text("opt%d"%i) for i in range(4)]; d.set_active(0); d.connect("changed",lambda d:ev("combo",v=d.get_active())); put(b,d); W["combo"]=d
    q=Gtk.Button(label="dialog"); q.connect("clicked",lambda *_:second(app,w,True)); put(b,q); W["dlg"]=q
    s=Gtk.Scale.new_with_range(Gtk.Orientation.HORIZONTAL,0,100,1); s.connect("value-changed",lambda s:ev("scale",v=s.get_value())); put(b,s); W["scale"]=s
    sw=Gtk.ScrolledWindow(); l=Gtk.Label(label="\n".join("line %d"%i for i in range(200))); (sw.set_child if G4 else sw.add)(l)
    sw.get_vadjustment().connect("value-changed",lambda a:ev("scroll",v=a.get_value())); put(b,sw,True); W["scroll"]=sw
    lo=Gtk.MenuButton(menu_model=m); (lo.set_label("Low") if G4 else lo.add(Gtk.Label(label="Low"))); put(b,lo); W["low"]=lo
    (w.set_child if G4 else w.add)(b); w.present() if G4 else w.show_all()
    def geom():
        g={}
        for n,x in W.items():
            if G4:
                ok,r=x.compute_bounds(w); tx,ty=w.get_surface_transform(); g[n]=[r.get_x()+tx,r.get_y()+ty,r.get_width(),r.get_height()]
            else:
                X,Y=x.translate_coordinates(w,0,0); a=x.get_allocation(); g[n]=[X,Y,a.width,a.height]
        sz=[w.get_width(),w.get_height()] if G4 else list(w.get_size())
        if not G4 and os.environ.get("GDK_BACKEND")!="x11":
            x0,y0=g["e1"][:2]; t=800-sz[1] if 700<sz[1]<800 else 0; g={n:[v[0]-x0,v[1]-y0+t,v[2],v[3]] for n,v in g.items()}
        ev("geom",g=g,win=sz,backend=type(Gdk.Display.get_default()).__name__); return True
    GLib.timeout_add(700,geom)
a=Gtk.Application(application_id="t.t"+V,flags=Gio.ApplicationFlags.NON_UNIQUE); a.connect("activate",act); a.run([])
