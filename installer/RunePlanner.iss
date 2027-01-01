; The installer. Made with Inno Setup 6 (https://jrsoftware.org), after build.sh:
;   ISCC /DVersion=1.0.0 installer\RunePlanner.iss
#ifndef Version
  #error Give the version, for example /DVersion=1.0.0
#endif
#define Site "https://github.com/PrincessBoonies/poe2-rune-planner"

[Setup]
AppId={{5C0E7C0B-3B0E-4C55-9B5D-6A1F0E9C2D71}
AppName=Rune Planner
AppVersion={#Version}
AppVerName=Rune Planner {#Version}
AppPublisher=PrincessBoonies
AppPublisherURL={#Site}
AppSupportURL={#Site}/issues
AppUpdatesURL={#Site}/releases
VersionInfoVersion={#Version}
; for this Windows user only: needs no administrator rights, and the program can keep its settings beside itself
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\Rune Planner
DisableProgramGroupPage=yes
InfoBeforeFile=notice.txt
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
SetupIconFile=..\dist\icon.ico
UninstallDisplayIcon={app}\RunePlanner.exe
UninstallDisplayName=Rune Planner
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
OutputDir=..\dist
OutputBaseFilename=RunePlanner-Setup-{#Version}
; done by CloseProgram below
CloseApplications=no

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Put an icon on the desktop"; Flags: unchecked

[Files]
Source: "..\dist\RunePlanner.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "How to use.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "Licenses.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Rune Planner"; Filename: "{app}\RunePlanner.exe"
Name: "{autodesktop}\Rune Planner"; Filename: "{app}\RunePlanner.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\RunePlanner.exe"; Description: "Start Rune Planner"; Flags: nowait postinstall skipifsilent
; {win}: a text window that is still open must not block the program folder
Filename: "{app}\How to use.txt"; Description: "Show how to use it"; WorkingDir: "{win}"; Flags: shellexec nowait postinstall skipifsilent

[UninstallDelete]
; what the program itself wrote
Type: files; Name: "{app}\settings.txt"
Type: files; Name: "{app}\learned.txt"
Type: files; Name: "{app}\error.txt"
Type: filesandordirs; Name: "{app}\reads"

[Code]
function IsProcessorFeaturePresent(Feature: DWORD): BOOL;
  external 'IsProcessorFeaturePresent@kernel32.dll stdcall';

function InitializeSetup(): Boolean;
begin
  Result := True;
  { 40 = AVX2 }
  if not IsProcessorFeaturePresent(40) then
    Result := SuppressibleMsgBox('The processor of this PC seems to be too old: Rune Planner needs AVX2. Install it anyway?',
      mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDYES) = IDYES;
end;

{ An update or uninstall ends a running Rune Planner, in the same way as its Exit button. }
procedure CloseProgram();
var
  I: Integer;
begin
  for I := 1 to 50 do
  begin
    if FindWindowByClassName('RunePlannerWindow') = 0 then
      Exit;
    if I mod 10 = 1 then
      PostMessage(FindWindowByClassName('RunePlannerWindow'), 16, 0, 0);
    Sleep(100);
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  CloseProgram();
  Result := '';
end;

function InitializeUninstall(): Boolean;
begin
  CloseProgram();
  Result := True;
end;
