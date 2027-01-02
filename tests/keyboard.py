# Who has the keyboard after a click on the icon beside the clock? Windows moves it between programs only on a real
# desktop, so this test takes over the screen. It is for the build machine, where nobody is working:
#   python -X utf8 tests/keyboard.py
import os,sys,tempfile; sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
if not os.environ.get('GITHUB_ACTIONS'): sys.exit('This test takes over the screen, so it only runs on the build machine')
os.environ.setdefault('SP',os.path.join(tempfile.gettempdir(),'rune-planner-tests')); os.makedirs(os.environ['SP'],exist_ok=True)
os.environ['RUNE_PLANNER_TEST_DESKTOP']='Default'; sys.argv=[sys.argv[0],'1']
from drive import *
import drive
sig(u.GetForegroundWindow,H); sig(u.PeekMessageW,W.BOOL,H,H,W.UINT,W.UINT,W.UINT); sig(u.DispatchMessageW,C.c_ssize_t,H); sig(u.SystemParametersInfoW,W.BOOL,W.UINT,W.UINT,H,W.UINT)
def until(f,seconds=4):
    m=C.create_string_buffer(64); t=time.time()
    while not (ok:=f()) and time.time()-t<seconds:
        while u.PeekMessageW(m,None,0,0,1): u.DispatchMessageW(m)
        time.sleep(.02)
    return ok
def who(): h=u.GetForegroundWindow(); return {p.game:'the game',p.panel:'the window of the program',p.main:'its hidden window',None:'nobody'}.get(h,h)
def menu(): h=u.FindWindowW('#32768',None); return bool(h and u.IsWindowVisible(h))
def seen(f,seconds=4):   # until, and who had the keyboard in the meantime
    l=[]; t=time.time()
    def g():
        w=who()
        if not l or l[-1][0]!=w: l.append((w,round((time.time()-t)*1000)))
        return f()
    return until(g,seconds),' > '.join(f'{a} ({b} ms)' for a,b in l)
def stays(name,seconds=1):   # nobody takes it away again
    ok,l=seen(lambda: who()!=name,seconds); return not ok,l
def works(): return not any(free())   # the three keys belong to the program
def tray(): u.PostMessageW(p.main,0x8002,1,0x205); check('  right click on the icon: the menu has the keyboard',*seen(lambda: menu() and who()=='its hidden window'))
def press(c): u.PostMessageW(p.main,0x100,c,0x10001)
def back(how):
    check('  '+how+': the game has it again',*seen(lambda: not menu() and who()=='the game')); check('  and keeps it',*stays('the game')); check('  and the keys of the program work there',until(works),free())
u.SystemParametersInfoW(0x2001,0,None,0)   # without a person at the mouse Windows would refuse every change
p=Planner([os.path.abspath('dist/test-picture.png')],more={'RUNE_PLANNER_TEST_FRONT':'1'},size=(1000,700))
if not until(u.GetForegroundWindow): print('no real desktop on this machine: nothing was checked'); p.end(); sys.exit(0)
check('after the start the window of the program has the keyboard',*seen(lambda: who()=='the window of the program'))
for state in ('open','open once more','minimized'):
    print('the window of the program is '+state)
    if state=='minimized': u.PostMessageW(p.panel,0x112,0xF020,0); check('  it is',until(lambda: u.IsIconic(p.panel)))
    u.SetForegroundWindow(p.game); check('  the game gets the keyboard',*seen(lambda: who()=='the game')); check('  and the program knows it',until(works),free())
    tray(); press(0x1B); back('Esc'); tray(); u.PostMessageW(p.main,0x102,ord('s'),1); back('Strip back to its normal place')
print('the window of the program is wanted')
tray(); press(0x28); press(0x0D); check('  Open Rune Planner: it has the keyboard',*seen(lambda: not menu() and who()=='the window of the program')); check('  and keeps it',*stays('the window of the program')); check('  the keys are free for other programs',until(lambda: all(free())),free())
tray(); press(0x1B); check('  Esc: the same window has it again',*seen(lambda: not menu() and who()=='the window of the program')); check('  and keeps it',*stays('the window of the program'))
check('ends when closed',p.end()); print('everything right' if not drive.bad else f'{drive.bad} WRONG'); sys.exit(drive.bad>0)
