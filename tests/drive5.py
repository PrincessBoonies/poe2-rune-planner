import sys,os; sys.path.insert(0,os.path.dirname(__file__))
from drive import *
import drive
p=Planner([shot(n) for n in range(84,94)],log=line('MapA',11),more={'RUNE_PLANNER_TEST_FRONT':'1'})
other=u.CreateWindowExW(0,'Static','Some other program',0x90000000,0,0,300,300,None,None,None,None)
def front(h): u.SetForegroundWindow(h); time.sleep(.35)
def free():
    o=[]
    for i in range(3):
        ok=u.RegisterHotKey(None,77,0,0x6F+10+3*int(NAME)+i); o.append(bool(ok))
        if ok: u.UnregisterHotKey(None,77)
    return o
front(other); check('another window in front: all three keys are free',free()==[True]*3,free())
p.key(1); check('and a read message does nothing',not p.notes())
front(p.game); check('game in front: the keys belong to the program',free()==[False]*3,free())
p.key(1,.35); check('reading works',p.strip() and 'Remnants read' in p.notes()); n=len(p.labels()); a=p.strip()[1]
front(other); check('another window in front: strip and labels are hidden, keys free',n>0 and not p.strip() and not p.labels() and free()==[True]*3)
front(p.game); check('back in the game: same strip, keys taken',p.strip() and p.strip()[1]==a and free()==[False]*3)
p.key(3); check('click key',p.strip()[1][2]-p.strip()[1][0]==440); front(other); front(p.game); check('click mode ends when the game is left',p.strip()[1][2]-p.strip()[1][0]==340)
check('ends when closed',p.end()); check('keys are free afterwards',free()==[True]*3); print('everything right' if not drive.bad else f'{drive.bad} WRONG')
