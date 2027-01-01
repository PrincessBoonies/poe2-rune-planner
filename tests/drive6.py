import sys,os; sys.path.insert(0,os.path.dirname(__file__))
from drive import *
import drive
# with the normal settings nothing of a reading reaches the disk
p=Planner([shot(n) for n in (84,85,86,87)],keep=None)
before=set(os.listdir(RUN)); m=p.mem()[1]
for _ in range(4): p.key(1,.3); check('reading works',bool(p.strip()) and len(p.labels())>3,(p.strip() or [0,0])[1])
time.sleep(1); new=set(os.listdir(RUN))-before; check('no picture and no notes on the disk, only the learned recipes',new=={'learned.txt'},sorted(new)); check('and none kept in memory',p.mem()[1]-m<14,f'{p.mem()[1]:.0f} MB')
print(open(RUN+'/learned.txt',encoding='utf-8').read().split(chr(10))[0])
check('ends when closed',p.end()); print('everything right' if not drive.bad else f'{drive.bad} WRONG')
