import sys,os,subprocess; sys.path.insert(0,os.path.dirname(__file__))
from drive import *
import drive
pics=[shot(n) for n in (84,85,87)]
def hits(*f):
    o=subprocess.run([os.environ['CARGO_TARGET_DIR']+'/release/check.exe','draw',*pics,'--click','--hits','--out='+SP+'/h2.png',*f],capture_output=True,text=True).stdout.split('\n')[1:]
    return {l.split(' ',2)[2].strip():tuple(map(int,l.split(' ',2)[:2])) for l in o if l}
p=Planner(pics)
for _ in pics: p.key(1,.3)
p.key(3); h=hits(); a=p.picture(SP+'/c0.png')
ids=[int(x[5:-1]) for x in h if x.startswith('Skip')]; i=ids[1]
p.click(*h[f'Skip({i})']); b=p.picture(SP+'/c1.png'); check('Skip changes the strip',a.tobytes()!=b.tobytes())
p.click(*h['Undo']); c=p.picture(SP+'/c2.png')
p.click(*h[f'Last({i})']); d=p.picture(SP+'/c3.png'); check('Last changes the strip',d.tobytes()!=c.tobytes())
p.click(*h['Undo'])
p.click(*h[f'Open({i})']); e=p.picture(SP+'/c4.png'); check('a click on a row opens its page',e.size!=a.size)
dh=hits('--detail=2'); print('page of Remnant 2:',e.size,len(dh),'buttons')
sl=[k for k in dh if k.startswith('Slot')]; pk=[k for k in dh if k.startswith('Pick')]; st=[k for k in dh if k.startswith('Star')]
p.click(*dh[pk[1]]); p.picture(SP+'/c5.png'); p.click(*dh[st[2]]); p.picture(SP+'/c6.png')
check('the star is saved',any(l.startswith('always') and not 'Mirror' in l and not 'Hinekora' in l for l in open(RUN+'/learned.txt',encoding='utf-8')))
p.click(*dh[st[2]]); p.click(*dh['Auto']); p.click(*dh[sl[3]]); p.picture(SP+'/c7.png')
p.click(*dh['Back']); p.click(*dh['Back']); p.picture(SP+'/c8.png')
p.click(*h['New']); check('New list empties it',p.strip()[1][3]-p.strip()[1][1]<150,p.strip()[1]); p.picture(SP+'/c9.png')
p.key(3); p.key(1); check('reading works after that',p.strip() and 'Remnants read' in p.notes(),p.notes().split(chr(10))[0])
def place(): return [l.split('=')[1].strip() for l in open(RUN+'/settings.txt') if l.startswith('strip_place')]
p.key(3); a=p.strip()[1]; p.drag(200,12,-700,-500); b=p.strip()[1]; check('the strip can be dragged',(b[2],b[1])==(a[2]-700,a[1]-500),(a,b)); check('and the place is saved',place()==[f'{b[2]}, {b[1]}'],place())
p.key(3); c=p.strip()[1]; check('it stays there in normal view',c[2]==b[2] and c[1]==b[1] and c[2]-c[0]==340,c)
p.key(3); p.drag(200,12,2000,600,up=False); p.key(3); d=p.strip()[1]; check('click key released before the mouse: the move still counts',d[2]>2560 and place()==[f'{d[2]}, {d[3]}'],(d,place()))
p.key(1,.35); check('on the second screen: always clickable and wider',p.strip()[1][2]-p.strip()[1][0]==440 and not u.GetWindowLongPtrW(p.strip()[0],-20)&0x20,p.strip()[1])
check('still running',p.alive()); check('ends when closed',p.end()); print('everything right' if not drive.bad else f'{drive.bad} WRONG')
