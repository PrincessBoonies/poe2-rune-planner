# Tries a finished installer: install, read a picture, update while the program runs, uninstall while it runs.
#   python -X utf8 tests/installed.py dist/RunePlanner-Setup-1.0.0.exe
# It installs and removes the real thing, so it stops if Rune Planner is already installed. Made for the build machine.
# Needs dist/test-picture.png from build.sh. Everything happens on an invisible desktop.
import json, os, subprocess, sys, tempfile, time, winreg
SETUP=os.path.abspath(sys.argv[1]); DIST=os.path.dirname(SETUP); sys.argv=[sys.argv[0],'1']
os.environ.setdefault('SP',os.path.join(tempfile.gettempdir(),'rune-planner-tests')); SP=os.environ['SP']; os.makedirs(SP,exist_ok=True)
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
from drive import *
import drive
DIR=os.path.expandvars(r'%LOCALAPPDATA%\Programs\Rune Planner')
LINK=os.path.expandvars(r'%APPDATA%\Microsoft\Windows\Start Menu\Programs\Rune Planner.lnk')
KEY=r'Software\Microsoft\Windows\CurrentVersion\Uninstall\{5C0E7C0B-3B0E-4C55-9B5D-6A1F0E9C2D71}_is1'
OWN={'RunePlanner.exe','How to use.txt','Licenses.txt','unins000.exe','unins000.dat'}
VERSION=re.search(r'Setup-(.+)\.exe$',SETUP)[1]
QUIET='/VERYSILENT /SUPPRESSMSGBOXES /NORESTART'

def files(): return set(os.listdir(DIR)) if os.path.isdir(DIR) else set()
def entry():
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER,KEY) as h: return {n:winreg.QueryValueEx(h,n)[0] for n in ('DisplayName','DisplayVersion','Publisher','UninstallString')}
    except FileNotFoundError: return None
def text(name): return open(os.path.join(DIR,name),encoding='utf-8').read()
def setup(what):
    log=os.path.join(SP,'setup.log'); t=time.time(); r=finished(start(f'"{SETUP}" {QUIET} /CURRENTUSER /LOG="{log}"',SP),90)
    check(f'{what}: the installer finishes',r==0,f'exit code {r}, {time.time()-t:.1f} s')
    if r!=0 and os.path.exists(log): print(open(log,encoding='utf-8-sig',errors='replace').read())
def planner(): return Planner([os.path.join(DIST,'test-picture.png')],installed=DIR,size=(1920,1080))

if files() or entry() or os.path.exists(LINK): sys.exit('Rune Planner is already installed here: nothing was done')
desktop()

setup('install')
check('the right files',files()==OWN,sorted(files()))
check('the same program as the one that was built',open(DIR+'/RunePlanner.exe','rb').read()==open(DIST+'/RunePlanner.exe','rb').read())
check('a start menu entry',os.path.exists(LINK)); e=entry(); check('listed in the Windows settings',e and e['DisplayName']=='Rune Planner' and e['DisplayVersion']==VERSION,e)
v=json.loads(subprocess.run(['powershell','-NoProfile','-Command',"(Get-Item -LiteralPath $env:EXE).VersionInfo | Select-Object FileVersion,ProductName,FileDescription | ConvertTo-Json"],env={**os.environ,'EXE':DIR+'\\RunePlanner.exe'},capture_output=True,text=True).stdout)
check('the program knows its version',v['FileVersion']==VERSION and v['ProductName']=='Rune Planner',v)
check('the notice is in the instructions',"This product isn't affiliated with or endorsed by Grinding Gear Games in any way" in text('How to use.txt'))

p=planner(); check('the installed program starts',p.main and p.strip(),f'{p.start*1000:.0f} ms'); a=p.strip()
for _ in range(3): p.key(1,.5)
b=p.strip(); check('reads the picture and shows its plan',a and b and b[1]!=a[1] and len(p.labels())==2,(a and a[1],b and b[1],len(p.labels())))
time.sleep(1); check('no picture was saved',files()-OWN=={'settings.txt'},sorted(files()-OWN)); check('saving is off in the settings','\nkeep_readings = 0\n' in text('settings.txt'))
check('ends when closed',p.end())

mine=text('settings.txt').replace('\nkeep_readings = 0\n','\nkeep_readings = 2\n')+'# my own line\n'; open(DIR+'/settings.txt','w',encoding='utf-8',newline='\n').write(mine)
p=planner(); p.key(1,.8); n=p.notes(); check('the runes are right',re.findall(r'^#\d .*? (\S+/\S+) crowns',n,re.M)==['Arcane/Sky/Soul/Time/Moon','-/Tidal/-/-'] or sorted(re.findall(r'(\S+/\S+) crowns',n))==['-/Tidal/-/-','Arcane/Sky/Soul/Time/Moon'],n.split('\n')[:7])

setup('update while it runs'); c=finished(p.pi,0); check('the running program was closed in the normal way',c==0,c)
if c is None: p.end()
check('own settings are still there',text('settings.txt')==mine); check('and nothing is missing',OWN<=files(),sorted(files()))

p=planner(); p.key(1,.8); check('works after the update',len(p.labels())==2 and 'Tidal' in p.notes())
r=finished(start(f'{entry()["UninstallString"]} {QUIET}',SP),60); t=time.time()
while time.time()-t<20 and (os.path.isdir(DIR) or entry()): time.sleep(.2)
c=finished(p.pi,0); check('uninstall while it runs: the program was closed in the normal way',r==0 and c==0,(r,c))
if c is None: p.end()
check('nothing is left behind',not os.path.exists(DIR) and not os.path.exists(LINK) and not entry(),(sorted(files()),os.path.exists(LINK),entry()))
print('everything right' if not drive.bad else f'{drive.bad} WRONG'); sys.exit(drive.bad>0)
