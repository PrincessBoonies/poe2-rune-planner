# Runs the real RunePlanner.exe on an invisible desktop and operates it with window messages (no key presses, no mouse).
import atexit, ctypes as C, ctypes.wintypes as W, os, sys, time, shutil, glob, re
try: from PIL import Image
except ImportError: Image=None   # only needed for picture()
HERE=os.path.dirname(os.path.abspath(__file__)); SP=os.environ['SP']; EXE=os.environ.get('CARGO_TARGET_DIR','target')+'/release/RunePlanner.exe'
NAME=(sys.argv+['1'])[1]; RUN=os.path.normpath(SP+'/run'+NAME); SHOTS=os.path.normpath(HERE+'/../../Screenshots')   # not part of the project: names and chat are visible in them
u=C.WinDLL('user32',use_last_error=True); g=C.WinDLL('gdi32'); k=C.WinDLL('kernel32',use_last_error=True); ps=C.WinDLL('psapi')
H=C.c_void_p
def sig(f,res,*a): f.restype=res; f.argtypes=a
sig(u.CreateDesktopW,H,W.LPCWSTR,H,H,W.DWORD,W.DWORD,H); sig(u.SetThreadDesktop,W.BOOL,H); sig(u.CloseDesktop,W.BOOL,H)
sig(u.CreateWindowExW,H,W.DWORD,W.LPCWSTR,W.LPCWSTR,W.DWORD,C.c_int,C.c_int,C.c_int,C.c_int,H,H,H,H)
sig(u.FindWindowW,H,W.LPCWSTR,W.LPCWSTR); sig(u.FindWindowExW,H,H,H,W.LPCWSTR,W.LPCWSTR); sig(u.PostMessageW,W.BOOL,H,W.UINT,C.c_size_t,C.c_ssize_t)
sig(u.GetWindowRect,W.BOOL,H,C.POINTER(W.RECT)); sig(u.IsWindowVisible,W.BOOL,H); sig(u.GetWindowLongPtrW,C.c_ssize_t,H,C.c_int)
sig(u.GetDC,H,H); sig(u.ReleaseDC,C.c_int,H,H); sig(u.PrintWindow,W.BOOL,H,H,W.UINT); sig(u.GetGuiResources,W.DWORD,H,W.DWORD)
sig(u.GetWindowThreadProcessId,W.DWORD,H,C.POINTER(W.DWORD)); sig(u.IsIconic,W.BOOL,H); sig(u.GetClientRect,W.BOOL,H,C.POINTER(W.RECT))
sig(g.CreateCompatibleDC,H,H); sig(g.CreateCompatibleBitmap,H,H,C.c_int,C.c_int); sig(g.SelectObject,H,H,H); sig(g.DeleteObject,W.BOOL,H); sig(g.DeleteDC,W.BOOL,H)
sig(g.GetDIBits,C.c_int,H,H,W.UINT,W.UINT,H,H,W.UINT)
sig(k.GetProcessTimes,W.BOOL,H,*[C.POINTER(C.c_uint64)]*4); sig(k.WaitForSingleObject,W.DWORD,H,W.DWORD); sig(k.GetExitCodeProcess,W.BOOL,H,C.POINTER(W.DWORD)); sig(k.TerminateProcess,W.BOOL,H,W.UINT)
class SI(C.Structure): _fields_=[('cb',W.DWORD),('r',W.LPWSTR),('desk',W.LPWSTR),('title',W.LPWSTR)]+[(f'x{i}',W.DWORD) for i in range(8)]+[('show',W.WORD),('cr',W.WORD),('r2',H),('i',H),('o',H),('e',H)]
class PI(C.Structure): _fields_=[('p',H),('t',H),('pid',W.DWORD),('tid',W.DWORD)]
sig(k.CreateProcessW,W.BOOL,W.LPCWSTR,W.LPWSTR,H,H,W.BOOL,W.DWORD,H,W.LPCWSTR,C.POINTER(SI),C.POINTER(PI))
class MC(C.Structure): _fields_=[('cb',W.DWORD),('pf',W.DWORD)]+[(n,C.c_size_t) for n in 'peak ws a b c d pagefile peakpage private'.split()]
sig(ps.GetProcessMemoryInfo,W.BOOL,H,C.POINTER(MC),W.DWORD)
HOT,FRONT,CLOSE,DOWN,UP=0x312,0x8001,0x10,0x201,0x202
bad=0
def check(what,good,extra=''):
    global bad; bad+=not good; print(('ok     ' if good else 'WRONG  ')+what,extra)

sig(u.RegisterHotKey,W.BOOL,H,C.c_int,W.UINT,W.UINT); sig(u.UnregisterHotKey,W.BOOL,H,C.c_int); sig(u.SetForegroundWindow,W.BOOL,H)
DESK=[]; WHERE=os.environ.get('RUNE_PLANNER_TEST_DESKTOP')   # only keyboard.py uses a real one
def desktop():   # this script moves to its own invisible desktop
    if not DESK and not WHERE:
        d=u.CreateDesktopW('RunePlannerTest'+NAME,None,None,0,0x10000000,None); assert d,C.get_last_error()
        assert u.SetThreadDesktop(d),C.get_last_error(); DESK.append(d)
STARTED=[]
atexit.register(lambda: [k.TerminateProcess(h,9) for h in STARTED])   # nothing stays behind if a test breaks off
def start(cmd,folder,env={}):   # a program on that desktop
    block=C.create_unicode_buffer(''.join(f'{a}={b}\0' for a,b in {**os.environ,**env}.items())+'\0')
    si=SI(); si.cb=C.sizeof(SI); si.desk='WinSta0\\'+(WHERE or 'RunePlannerTest'+NAME); pi=PI()
    assert k.CreateProcessW(None,C.create_unicode_buffer(cmd),None,None,False,0x400,block,folder,C.byref(si),C.byref(pi)),C.get_last_error(); STARTED.append(pi.p); return pi
def finished(pi,seconds):   # its exit code, or None while it is still running
    if k.WaitForSingleObject(pi.p,int(seconds*1000)): return None
    c=W.DWORD(); k.GetExitCodeProcess(pi.p,C.byref(c)); return c.value
TITLE='Rune Planner Test'+NAME
# every part has keys of its own, so that all parts can run at the same time: F13-F24, from part 5 on with Ctrl
KEYS=[(('Ctrl+' if int(NAME)>4 else '')+f'F{n}',2*(int(NAME)>4),0x6F+n) for n in range(13+3*((int(NAME)-1)%4),16+3*((int(NAME)-1)%4))]
def free():   # which of the three keys belong to nobody
    o=[]
    for _,mods,code in KEYS:
        ok=u.RegisterHotKey(None,77,mods,code); o.append(bool(ok))
        if ok: u.UnregisterHotKey(None,77)
    return o
class Planner:
    # installed: use the program in that folder as it is, with its own settings
    def __init__(s,pics,settings='',log=None,keep=3,more={},installed=None,size=(2560,1440)):
        desktop(); s.dir=installed or RUN
        if not installed: s.prepare(settings,log,keep)
        s.game=u.CreateWindowExW(0,'Static',TITLE,0x80000000|0x10000000,0,0,*size,None,None,None,None); assert s.game
        s.pi=start(f'"{s.dir}\\RunePlanner.exe"',s.dir,{'RUNE_PLANNER_TEST_TITLE':TITLE,'RUNE_PLANNER_TEST_PICTURES':'|'.join(pics),**more})
        t=time.time(); s.main=None
        while not s.main and time.time()-t<5: time.sleep(.01); s.main=u.FindWindowW('RunePlannerWindow','Rune Planner main')
        s.start=time.time()-t; time.sleep(.35); s.hs=next((w[0] for w in s.windows()),None); s.panel=u.FindWindowW('RunePlannerPanel','Rune Planner')   # hs: the strip, labels come later
    def prepare(s,settings,log,keep):
        shutil.rmtree(RUN,ignore_errors=True); os.makedirs(RUN+'/game/logs'); shutil.copy(EXE,RUN)
        s.log=RUN+'/game/logs/LatestClient.txt'
        if log is not None: open(s.log,'w',newline='').write(log)
        s.conf='read_key = {}\nshow_key = {}\nclick_key = {}\n'.format(*[k[0] for k in KEYS])+('' if keep is None else f'keep_readings = {keep}\n')+f'game_folder = {RUN}\\game\n'
        open(RUN+'/settings.txt','w').write(s.conf+settings)
    def windows(s):
        o=[];h=None
        while True:
            h=u.FindWindowExW(None,h,'RunePlannerWindow','Rune Planner')
            if not h: return o
            r=W.RECT(); u.GetWindowRect(h,C.byref(r)); o.append((h,(r.left,r.top,r.right,r.bottom),bool(u.IsWindowVisible(h))))
    def strip(s):
        l=[w for w in s.windows() if w[0]==s.hs and w[2]]; return l[0] if l else None
    def labels(s): return [w for w in s.windows() if w[2] and w[0]!=s.hs]
    def quiet(s,limit=10):   # wait until the program has nothing to do any more (the PC may be busy with other tests)
        t=time.time(); a=-1
        while time.time()-t<limit and s.alive() and a!=(a:=s.cpu()): time.sleep(.06)
    def key(s,i,wait=.25):
        u.PostMessageW(s.main,HOT,i,0); time.sleep(wait)
        if wait>=.25: s.quiet()
    def click(s,x,y,wait=.12):
        h=s.strip()[0]; l=(y<<16)|x; u.PostMessageW(h,DOWN,1,l); u.PostMessageW(h,UP,0,l); time.sleep(wait)
    def drag(s,x,y,dx,dy,up=True,wait=.15):
        h=s.strip()[0]; l=lambda x,y: (y&0xFFFF)<<16|(x&0xFFFF)
        u.PostMessageW(h,DOWN,1,l(x,y))
        for n in range(1,5):   # the strip follows, so every step is relative to it
            u.PostMessageW(h,0x200,1,l(x+dx*n//4-dx*(n-1)//4,y+dy*n//4-dy*(n-1)//4))
        if up: u.PostMessageW(h,UP,0,l(x,y))
        time.sleep(wait)
    def press(s,x,y,wait=.15):   # a button of the program's own window
        l=(y<<16)|x; u.PostMessageW(s.panel,DOWN,1,l); u.PostMessageW(s.panel,UP,0,l); time.sleep(wait)
    def picture(s,path,own=False):
        if own: h=s.panel; r=W.RECT(); u.GetWindowRect(h,C.byref(r)); r=(r.left,r.top,r.right,r.bottom)
        else: h,r,_=s.strip()
        w,t=r[2]-r[0],r[3]-r[1]; d=u.GetDC(None); m=g.CreateCompatibleDC(d); b=g.CreateCompatibleBitmap(d,w,t); old=g.SelectObject(m,b)
        ok=u.PrintWindow(h,m,2); hd=(C.c_byte*40)(); C.memmove(hd,(C.c_int32*5)(40,w,-t,1|32<<16,0),20); buf=C.create_string_buffer(w*t*4); g.GetDIBits(m,b,0,t,buf,hd,0)
        g.SelectObject(m,old); g.DeleteObject(b); g.DeleteDC(m); u.ReleaseDC(None,d); i=Image.frombuffer('RGB',(w,t),buf.raw,'raw','BGRX',0,1); i.save(path); return i
    def cpu(s):
        v=[C.c_uint64() for _ in range(4)]; k.GetProcessTimes(s.pi.p,*[C.byref(x) for x in v]); return (v[2].value+v[3].value)/1e4
    def mem(s): m=MC(); m.cb=C.sizeof(MC); ps.GetProcessMemoryInfo(s.pi.p,C.byref(m),m.cb); return m.ws/2**20,m.private/2**20
    def handles(s): return u.GetGuiResources(s.pi.p,0),u.GetGuiResources(s.pi.p,1)
    def notes(s):
        l=sorted(glob.glob(s.dir+'/reads/*.txt')); return open(l[-1],encoding='utf-8').read() if l else ''
    def look_at_log(s): u.PostMessageW(s.main,0x113,3,0); time.sleep(.2)
    def alive(s): return k.WaitForSingleObject(s.pi.p,0)==0x102
    def end(s):
        u.PostMessageW(s.main,CLOSE,0,0); c=finished(s.pi,3)
        if c is None: k.TerminateProcess(s.pi.p,9)
        return c==0
class LII(C.Structure): _fields_=[('cb',W.UINT),('time',W.DWORD)]
def may_take():   # Windows lets a program in the background take the keyboard only if nobody has used the PC for a while
    i=LII(); i.cb=C.sizeof(LII); u.GetLastInputInfo(C.byref(i)); v=W.DWORD(); u.SystemParametersInfoW(0x2000,0,C.byref(v),0)
    return (k.GetTickCount()-i.time)%2**32>v.value
def line(a,seed): return f'2027/01/02 04:17:08 1 2 [DEBUG Client 1] Generating level 80 area "{a}" with seed {seed}\r\n'
def shot(n): return f'{SHOTS}\\Screenshot ({n}).png'
