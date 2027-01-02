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
u.SystemParametersInfoW(0x2001,0,None,0)   # without a person at the mouse Windows would refuse every change
p=Planner([os.path.abspath('dist/test-picture.png')],more={'RUNE_PLANNER_TEST_FRONT':'1'},size=(1000,700))
if not until(u.GetForegroundWindow): print('no real desktop on this machine: nothing was checked'); p.end(); sys.exit(0)
check('after the start the window of the program has the keyboard',until(lambda: who()=='the window of the program'),who())
u.SetForegroundWindow(p.game); check('then the game gets it',until(lambda: who()=='the game'),who()); until(lambda: False,.3)
for n in (1,2):
    u.PostMessageW(p.main,0x8002,1,0x205); check('right click on the icon: the menu has the keyboard',until(lambda: menu() and who()=='its hidden window'),who())
    u.PostMessageW(p.main,0x100,0x1B,0x10001); check('after Esc the game has it again',until(lambda: not menu() and who()=='the game'),who())
check('and the keys of the program work there',until(lambda: not any(free())),free())
check('ends when closed',p.end()); print('everything right' if not drive.bad else f'{drive.bad} WRONG'); sys.exit(drive.bad>0)
