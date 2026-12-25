import sys
from PyQt6.QtWidgets import *
from PyQt6.QtCore import *
from rep import ev
a=QApplication(sys.argv); w=QWidget(); w.setWindowTitle("main"); w.resize(1280,800); l=QVBoxLayout(w); W={}
for n in("e1","e2"):
    e=QLineEdit(); e.textChanged.connect(lambda t,n=n:ev(n,v=t)); l.addWidget(e); W[n]=e
mb=QPushButton("Menu"); m=QMenu(mb)
for i in(1,2,3): m.addAction("Item %d"%i,lambda i=i:ev("menu",v=i))
mb.setMenu(m); l.addWidget(mb); W["menu"]=mb
c=QComboBox(); c.addItems(["opt%d"%i for i in range(4)]); c.currentIndexChanged.connect(lambda i:ev("combo",v=i)); l.addWidget(c); W["combo"]=c
keep=[]
def dlg():
    d=QDialog(w); d.setModal(True); d.setWindowTitle("second"); d.resize(400,200); v=QVBoxLayout(d); e=QLineEdit(); v.addWidget(e)
    e.textChanged.connect(lambda t:ev("second",v=t)); e.returnPressed.connect(lambda:(ev("second_ok"),d.accept())); keep.append(d); d.show(); e.setFocus(); ev("second_open")
b=QPushButton("dialog"); b.clicked.connect(dlg); l.addWidget(b); W["dlg"]=b
s=QSlider(Qt.Orientation.Horizontal); s.setMaximum(100); s.valueChanged.connect(lambda v:ev("scale",v=v)); l.addWidget(s); W["scale"]=s
p=QListWidget(); p.addItems(["line %d"%i for i in range(200)]); p.verticalScrollBar().valueChanged.connect(lambda v:ev("scroll",v=v)); l.addWidget(p); W["scroll"]=p
lo=QPushButton("Low"); lo.setMenu(m); l.addWidget(lo); W["low"]=lo
def geom():
    o=w.geometry().topLeft()-w.frameGeometry().topLeft(); g={}
    for n,x in W.items():
        q=x.mapTo(w,QPoint(0,0)); g[n]=[q.x()+o.x(),q.y()+o.y(),x.width(),x.height()]
    ev("geom",g=g,win=[w.width(),w.height()],backend=a.platformName())
t=QTimer(); t.timeout.connect(geom); t.start(700); w.show(); a.exec()
