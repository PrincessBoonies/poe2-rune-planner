import sys,os; sys.path.insert(0,os.path.dirname(__file__))
from drive import *
import drive
Image.new('RGB',(2560,1440)).save(SP+'/black.png'); Image.new('RGB',(2560,1440),(70,90,60)).save(SP+'/plain.png')
p=Planner([SP+'/black.png',SP+'/plain.png',shot(84),shot(85)],settings='size = banana\n')
p.key(1); check('black picture: a hint about the display mode','picture is black' in p.notes()); p.picture(SP+'/e0.png'); time.sleep(1); p.key(1); check('no bar: says so','No Remnant bar' in p.notes()); p.picture(SP+'/e1.png')
p.key(1,.4); a=p.strip()[1]; check('reads although the log is missing',a[2]-a[0]==340,a)
# settings are used without a restart
s=open(RUN+'/settings.txt').read(); open(RUN+'/settings.txt','w').write(s.replace('size = banana','size = 1,5')+'strip_place = 5100, 60\nlabel_seconds = 0\n'); u.PostMessageW(p.main,FRONT,0,0); time.sleep(.4)
b=p.strip(); check('new size and place without a restart: on the second screen, from the top',b and b[1][:3]==(5100-660,60,5100),b and b[1]); check('there it is always clickable',b and not u.GetWindowLongPtrW(b[0],-20)&0x20); p.picture(SP+'/e2.png')
p.key(1,.4); check('no labels with label_seconds = 0',not p.labels())
# a second start must not run twice
pi=start(f'"{RUN}\\RunePlanner.exe"',RUN,{'RUNE_PLANNER_TEST_TITLE':TITLE}); check('a second start ends at once',finished(pi,3)==0); time.sleep(.3); check('and the first one shows itself',bool(p.strip())); p.picture(SP+'/e3.png')
# the game is closed
u.DestroyWindow.argtypes=[H]; u.DestroyWindow(p.game); u.PostMessageW(p.main,FRONT,0,0); time.sleep(.3); print('       game closed, strip:',p.strip() and p.strip()[1])
check('still running',p.alive()); check('ends when closed',p.end()); print(sorted(os.listdir(RUN))); print('everything right' if not drive.bad else f'{drive.bad} WRONG')
