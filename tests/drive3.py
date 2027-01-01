import sys,os; sys.path.insert(0,os.path.dirname(__file__))
from drive import *
import drive
p=Planner([shot(n) for n in range(84,94)],log=line('MapA',11)*3000,keep=2)
def state(t): print(f'{t}: memory {p.mem()[0]:.0f} MB in use, {p.mem()[1]:.0f} MB own, handles {p.handles()}')
for _ in range(10): p.key(1,.15)
time.sleep(.6); state('after 10 readings'); h0=p.handles(); m0=p.mem()[1]
c=p.cpu()
for _ in range(100): p.key(1,.11)
time.sleep(.6); state('after 110 readings'); check('no handles are lost',max(abs(a-b) for a,b in zip(p.handles(),h0))<=2); check('no memory is lost',p.mem()[1]-m0<8)
print(f'{(p.cpu()-c)/100:.0f} ms of processor time per reading, all cores together, with loading and saving of the pictures')
check('only the last 2 readings are kept',len(os.listdir(RUN+'/reads'))==4,sorted(os.listdir(RUN+'/reads')))
time.sleep(6.2); c=p.cpu(); time.sleep(11); print(f'idle with the strip on the screen: {p.cpu()-c:.0f} ms of processor time in 11 s'); check('idle is idle',p.cpu()-c<40)
check('ends when closed',p.end()); print('everything right' if not drive.bad else f'{drive.bad} WRONG')
