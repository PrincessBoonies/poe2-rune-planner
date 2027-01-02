import sys,os; sys.path.insert(0,os.path.dirname(__file__))
from drive import *
import drive
# between two key presses nothing happens
p=Planner([shot(n) for n in range(84,94)],log=line('MapA',11)*3000)
for _ in range(10): p.key(1,.15)
time.sleep(6.2); c=p.cpu(); time.sleep(11); print(f'idle with the strip on the screen: {p.cpu()-c:.0f} ms of processor time in 11 s'); check('idle is idle',p.cpu()-c<40)
check('ends when closed',p.end()); print('everything right' if not drive.bad else f'{drive.bad} WRONG')
