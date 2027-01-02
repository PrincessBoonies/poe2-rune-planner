import sys,os,subprocess; sys.path.insert(0,os.path.dirname(__file__))
from drive import *
import drive
# the program's own window, the icon beside the clock, and who has the keyboard
class GTI(C.Structure): _fields_=[('cb',W.DWORD),('flags',W.DWORD)]+[(n,H) for n in 'active focus capture menuowner movesize caret'.split()]+[('rc',W.RECT)]
sig(u.GetGUIThreadInfo,W.BOOL,W.DWORD,C.POINTER(GTI)); sig(u.PeekMessageW,W.BOOL,H,H,W.UINT,W.UINT,W.UINT); sig(u.DispatchMessageW,C.c_ssize_t,H)
sig(u.SendMessageTimeoutW,C.c_ssize_t,H,W.UINT,C.c_size_t,H,W.UINT,W.UINT,H); sig(u.GetMenuStringW,C.c_int,H,W.UINT,W.LPWSTR,C.c_int,W.UINT); sig(u.GetMenuItemCount,C.c_int,H)
TRAY=0x8002; KEYDOWN,KEYUP,SYSCOMMAND=0x100,0x101,0x112
def pump(seconds=.3):   # let the windows of this script get their messages
    m=C.create_string_buffer(64); t=time.time()
    while time.time()-t<seconds:
        while u.PeekMessageW(m,None,0,0,1): u.DispatchMessageW(m)
        time.sleep(.01)
def front(h): u.SetForegroundWindow(other); u.SetForegroundWindow(h); pump()   # Windows only reports a change
def keyboard():   # the window of the program that gets the keys
    g=GTI(); g.cb=C.sizeof(GTI); u.GetGUIThreadInfo(u.GetWindowThreadProcessId(p.main,None),C.byref(g)); return {p.main:'hidden window',p.panel:'own window',None:None}.get(g.active,g.active)
def taken(): return [not f for f in free()]
def opened():
    f=RUN+'/opened.txt'; t=os.path.basename(open(f,encoding='utf-8').read()) if os.path.exists(f) else None
    if t: os.remove(f)
    return t
def hits(size):   # where the buttons are, from the same drawing code
    o=subprocess.run([os.environ['CARGO_TARGET_DIR']+'/release/check.exe','window',SP+'/h7.png',str(size),'1','-'],capture_output=True,text=True).stdout
    return {n:((int(a)+int(c))//2,(int(b)+int(d))//2) for a,b,c,d,n in re.findall(r'\(\[(\d+), (\d+), (\d+), (\d+)\], (\w+)\)',o)}
def keys(what,good,extra=''):   # the program got the keyboard: only Windows decides that, a click on the real icon always gives the right to it
    if good or may_take(): check(what,good,extra)
    else: print('-      not checked here, Windows gives the keyboard to no program in the background on this PC: '+what)
def begin(**k): return Planner([shot(84),shot(85)],log=line('MapA',11),**k)
def menu():   # right click on the icon; returns the menu and its words
    u.PostMessageW(p.main,TRAY,1,0x205); pump(.35); h=u.FindWindowW('#32768',None)
    if not h or not u.IsWindowVisible(h): return None,[]
    m=C.c_size_t(); u.SendMessageTimeoutW(h,0x1E1,0,None,2,2000,C.byref(m)); l=[]
    for i in range(u.GetMenuItemCount(m.value)): b=C.create_unicode_buffer(200); u.GetMenuStringW(m.value,i,b,200,0x400); l.append(b.value)
    return h,l
def key(h,c,wait=.3): u.PostMessageW(h,KEYDOWN,c,0x10001); u.PostMessageW(h,KEYUP,c,0xC0010001); pump(wait)

p=begin(more={'RUNE_PLANNER_TEST_FRONT':'1'}); other=u.CreateWindowExW(0,'Static','Some other program',0x90000000,0,0,300,300,None,None,None,None); check('the window is there after the start',p.panel and u.IsWindowVisible(p.panel))
st,ex=u.GetWindowLongPtrW(p.panel,-16),u.GetWindowLongPtrW(p.panel,-20)
check('with a title bar, X, minimize button and a place in the taskbar',st&0xCA0000==0xCA0000 and ex&0x40000 and not ex&0x80 and not ex&8,(hex(st),hex(ex)))
r=W.RECT(); u.GetWindowRect(p.panel,C.byref(r)); c=W.RECT(); u.GetClientRect(p.panel,C.byref(c)); z=c.right/440; H7=hits(z)
mx=(r.left+r.right)/2%2560; check('in the middle of a screen',abs(mx-1280)<3 and abs((r.top+r.bottom)/2-720)<3,(r.left,r.top,r.right,r.bottom)); print('       size',c.right,c.bottom,H7)
p.picture(SP+'/o0.png',own=True)
front(p.game); check('game in front: the keys belong to the program',taken()==[True]*3,taken())
p.press(*H7['Settings']); check('Settings opens the settings',opened()=='settings.txt'); p.press(*H7['HowTo']); check('How to use opens the folder if the text is missing',opened()==os.path.basename(RUN))
open(RUN+'/How to use.txt','w').close(); p.press(*H7['HowTo']); check('and the text if it is there',opened()=='How to use.txt')
x,y=H7['Exit']; u.PostMessageW(p.panel,DOWN,1,5<<16|5); u.PostMessageW(p.panel,UP,0,y<<16|x); pump(); check('the mouse button only released on Exit does nothing',p.alive())
key(p.panel,9); a=p.picture(SP+'/o1.png',own=True); key(p.panel,9); check('Tab goes to the next button',a.tobytes()!=p.picture(SP+'/o2.png',own=True).tobytes()); key(p.panel,13); check('Enter presses it',opened()=='settings.txt')
# minimized, then started a second time while the game is in front
u.PostMessageW(p.panel,SYSCOMMAND,0xF020,0); pump(); check('it can be minimized',u.IsIconic(p.panel)); front(p.game); p.key(1,.5); check('and reading still works',p.strip() and 'Remnants read' in p.notes())
pi=start(f'"{RUN}\\RunePlanner.exe"',RUN,{'RUNE_PLANNER_TEST_TITLE':TITLE}); pump(.8); check('a second start ends at once and brings the window back',finished(pi,2)==0 and not u.IsIconic(p.panel))
check('with the window in front the keys are free for other programs',taken()==[False]*3,taken()); check('and the strip is not in the way',not p.strip())
front(p.game); check('back in the game: keys and strip are back',taken()==[True]*3 and bool(p.strip()),(taken(),bool(p.strip())))
# the icon beside the clock
h,l=menu(); print('      ',l)
check('right click on the icon: a menu with Exit',h and l[:4]==['Open Rune Planner','Open the folder','Strip back to its normal place','Exit'] and "isn't affiliated" in l[-1]); keys('while it is open it has the keyboard',keyboard()=='hidden window',keyboard())
key(p.main,0x1B); check('Esc closes it',not u.FindWindowW('#32768',None)); check('the keys still work in the game',taken()==[True]*3); p.key(1,.5); check('reading works after that',p.strip() and p.alive())
u.PostMessageW(p.panel,SYSCOMMAND,0xF020,0); pump(); u.PostMessageW(p.main,TRAY,1,0x202); pump(); check('left click on the icon: the window',not u.IsIconic(p.panel) and keyboard()=='own window',keyboard())
menu(); a=keyboard(); key(p.main,0x1B); keys('after the menu the keyboard is given back to the window that had it',a=='hidden window' and keyboard()=='own window',(a,keyboard())); front(p.game)   # between two programs this only works on a real desktop
menu(); u.PostMessageW(p.main,0x102,ord('s'),1); pump(); check('Strip back to its normal place: the strip shows where it is',bool(p.strip()) and p.strip()[1][2:]==(2552,1050),p.strip() and p.strip()[1])
menu(); u.PostMessageW(p.main,0x102,ord('e'),1); check('Exit in the menu ends the program',finished(p.pi,3)==0)
# the other ways out
u.DestroyWindow.argtypes=[H]; u.DestroyWindow(p.game); p=begin(); p.press(*H7['Exit'],0); check('the Exit button ends the program',finished(p.pi,3)==0)
u.DestroyWindow(p.game); p=begin(); u.PostMessageW(p.panel,SYSCOMMAND,0xF060,0); check('the X ends the program',finished(p.pi,3)==0); check('no error file',not os.path.exists(RUN+'/error.txt'))
print('everything right' if not drive.bad else f'{drive.bad} WRONG')
