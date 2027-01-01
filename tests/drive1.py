import sys,os; sys.path.insert(0,os.path.dirname(__file__))
from drive import *
import drive
p=Planner([shot(n) for n in range(84,94)],log=line('HideoutA',1)+line('MapA',11))
print(f'start {p.start*1000:.0f} ms, memory {p.mem()[0]:.0f} MB in use, {p.mem()[1]:.0f} MB own, handles {p.handles()}')
s=p.strip(); check('a short welcome is shown after the start',bool(s),s and s[1])
try: p.picture(SP+'/w0.png')
except Exception as e: print('picture failed',e)
for n in range(84,94):
    p.key(1,.3); s=p.strip(); t=p.notes().split('\n')
    print(n,s and s[1],len(p.labels()),'labels |',t[0],'|',t[1])
s=p.strip(); check('the strip stands at the right edge, above the mana globe',s[1][2]==2552 and s[1][3]==1050,s[1])
p.picture(SP+'/w1.png')
p.key(2); check('show key hides it',p.strip() is None and not p.labels()); p.key(2); check('and shows it again',bool(p.strip()))
T=0x20
p.key(3); s=p.strip(); check('click key: wider and clickable',s[1][2]-s[1][0]==440 and not u.GetWindowLongPtrW(s[0],-20)&T,s[1]); p.picture(SP+'/w2.png')
p.key(3); s=p.strip(); check('click key again: normal and click-through',s[1][2]-s[1][0]==340 and bool(u.GetWindowLongPtrW(s[0],-20)&T),s[1])
w=6.3; time.sleep(w); check('labels are gone after some seconds',not p.labels()); check('the strip stays',bool(p.strip()))
h=p.strip()[1]
open(p.log,'a',newline='').write(line('HideoutA',1)); p.look_at_log(); check('hidden in the hideout',p.strip() is None)
open(p.log,'a',newline='').write(line('MapA',11)); p.look_at_log(); s=p.strip(); check('back in the same map: list is back',s and s[1]==h,s and s[1])
open(p.log,'a',newline='').write(line('MapB',12)); p.look_at_log(); check('a new map: no list',p.strip() is None)
open(p.log,'a',newline='').write(line('MapA',11)); time.sleep(5.3); s=p.strip(); check('back in the first map: its list comes back by itself',s and s[1]==h,s and s[1])
check('still running',p.alive()); check('ends by itself when closed',p.end())
print('files:',sorted(os.listdir(RUN)),len(os.listdir(RUN+'/reads')),'readings kept')
print('everything right' if not drive.bad else f'{drive.bad} WRONG')
