; Inno Setup script for the Visr installer; it needs Inno Setup 6.7 or later (RedirectionGuard).
; scripts/windows/build-installer.ps1 sets the environment variables below and runs it.
; The layout follows the Sonora installer (GPL-3.0-or-later, same as Visr):
; https://github.com/atleugim/sonora, scripts/windows/sonora.iss. Only the structure was
; adapted; its file associations, updater and relaunch logic are not used.

#define AppName "Visr"
#define AppExeName "visr.exe"
#define AppVersion GetEnv("VISR_VERSION")
#define SourceExe GetEnv("VISR_EXE")
#define OutputDir GetEnv("VISR_DIST")
; x64compatible for the x64 build, arm64 for the ARM one
#define Arch GetEnv("VISR_ARCH")
; File name of the installer, without the .exe
#define SetupName GetEnv("VISR_SETUP")

[Setup]
; Identifies Visr to Windows across versions, so a new installer upgrades in place.
; Never change it.
AppId={{08EE7026-778F-492F-971E-C3B4B2D3AB3D}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher={#AppName}
DefaultDirName={localappdata}\Programs\{#AppName}
DisableProgramGroupPage=yes
UninstallDisplayIcon={app}\{#AppExeName}
; Explorer caches icons by path: this tells it they changed after installing, before Visr opens.
ChangesAssociations=yes
SetupIconFile=..\..\packaging\windows\visr.ico
OutputDir={#OutputDir}
OutputBaseFilename={#SetupName}
Compression=lzma2
SolidCompression=yes
ArchitecturesAllowed={#Arch}
ArchitecturesInstallIn64BitMode={#Arch}
; Per-user only: no administrator prompt, and no option to install for all users.
PrivilegesRequired=lowest
; The programs Setup opens inherit this protection, down to the terminals of Visr, where pnpm and
; others then can't follow the junctions they made. It guards what Setup does as an administrator,
; which it never asks to be. Someone who runs it as one goes without the protection.
RedirectionGuard=no
WizardStyle=modern

[Files]
Source: "{#SourceExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\licenses\*"; DestDir: "{app}\licenses"; Flags: ignoreversion recursesubdirs

[Icons]
; The same ID as APP_ID in crates/app/src/main.rs, or a pinned Visr and the running one would be
; two buttons in the taskbar.
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExeName}"; AppUserModelID: "dev.visr.app"

[Run]
Filename: "{app}\{#AppExeName}"; Description: "Launch Visr"; Flags: nowait postinstall skipifsilent

[Code]
{ Visr updates itself by running this installer silently with /UPDATEFROM=<its process id> and /DIR
  (start_installer in crates/app/src/self_update.rs). Setup says it is ready, waits for Visr to
  close, and opens it again at the end, also when it couldn't install. }

const
  PROCESS_SYNCHRONIZE = $00100000;
  CLOSE_TIMEOUT = 30000;
  SHCNE_UPDATEITEM = $00002000;
  SHCNF_PATHW = $0005;

var
  Installed: Boolean;

function OpenProcess(Access: DWORD; Inherit: BOOL; ProcessId: DWORD): THandle;
  external 'OpenProcess@kernel32.dll stdcall';
function WaitForSingleObject(Handle: THandle; Milliseconds: DWORD): DWORD;
  external 'WaitForSingleObject@kernel32.dll stdcall';
function CloseHandle(Handle: THandle): BOOL;
  external 'CloseHandle@kernel32.dll stdcall';
procedure SHChangeNotify(EventId: Integer; Flags: Cardinal; Item1: String; Item2: THandle);
  external 'SHChangeNotify@shell32.dll stdcall';

{ The taskbar keeps its own copy of a pinned app's icon, which ChangesAssociations leaves as it
  was: only a notice about the pin itself renews it. Which pin is Visr's can't be told by its name,
  and the notice changes nothing in the others. }
procedure RefreshPinnedIcons;
var
  Folder: String;
  Pin: TFindRec;
begin
  Folder := ExpandConstant('{userappdata}\Microsoft\Internet Explorer\Quick Launch\') +
    'User Pinned\TaskBar\';
  if not FindFirst(Folder + '*.lnk', Pin) then
    Exit;
  try
    repeat
      SHChangeNotify(SHCNE_UPDATEITEM, SHCNF_PATHW, Folder + Pin.Name, 0);
    until not FindNext(Pin);
  finally
    FindClose(Pin);
  end;
end;

{ The process of the Visr that is updating, or 0 in any other install. }
function UpdatingProcess: Integer;
begin
  Result := StrToIntDef(ExpandConstant('{param:UPDATEFROM|0}'), 0);
end;

function InitializeSetup: Boolean;
var
  Process: THandle;
begin
  Result := True;
  if UpdatingProcess = 0 then
    Exit;
  { Visr stays open until this file is there (READY in crates/app/src/self_update.rs): from here on,
    DeinitializeSetup opens it again. }
  SaveStringToFile(ExpandConstant('{src}\ready'), '', False);
  { It can't be opened once it has closed. }
  Process := OpenProcess(PROCESS_SYNCHRONIZE, False, UpdatingProcess);
  if Process <> 0 then
  begin
    WaitForSingleObject(Process, CLOSE_TIMEOUT);
    CloseHandle(Process);
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
  begin
    Installed := True;
    RefreshPinnedIcons;
  end;
end;

{ Runs however Setup ends, where a [Run] entry would need it to succeed. }
procedure DeinitializeSetup;
var
  Folder, Arguments: String;
  ResultCode: Integer;
begin
  if UpdatingProcess = 0 then
    Exit;
  { Not the app constant, which isn't known yet when Setup fails early. }
  Folder := ExpandConstant('{param:DIR}');
  { FAILED_ARGUMENT in crates/app/src/self_update.rs. }
  if not Installed then
    Arguments := '--update-failed={#AppVersion}';
  Exec(AddBackslash(Folder) + '{#AppExeName}', Arguments, Folder, SW_SHOWNORMAL, ewNoWait,
    ResultCode);
end;
