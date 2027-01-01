; Stoa Hub Windows installer (Inno Setup 6). Built by packaging\windows\package.ps1.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\..\target\release"
#endif
#ifndef OutputDir
  #define OutputDir "..\..\target\release"
#endif

[Setup]
; Never change AppId: Windows uses it to recognise upgrades, and the catalog names it.
AppId={{E1C2B93C-BF8C-4BE5-9AF9-182BB1A4B54D}
AppName=Stoa Hub
AppVersion={#AppVersion}
AppVerName=Stoa Hub {#AppVersion}
AppPublisher=Ignatius Karel
AppPublisherURL=https://github.com/Aitemaa/Stoa
AppSupportURL=https://github.com/Aitemaa/Stoa/issues
AppCopyright=Copyright (c) Ignatius Karel
VersionInfoVersion={#AppVersion}
VersionInfoDescription=Stoa Hub Setup
DefaultDirName={autopf}\Stoa Hub
DisableProgramGroupPage=yes
DisableReadyPage=yes
; Only for the current user, so Stoa can update itself without an admin prompt.
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
SetupIconFile=..\..\assets\icon.ico
UninstallDisplayIcon={app}\stoa.exe
UninstallDisplayName=Stoa Hub
WizardStyle=modern
Compression=lzma2/ultra
SolidCompression=yes
OutputDir={#OutputDir}
OutputBaseFilename=stoa-{#AppVersion}-windows-x64-setup
CloseApplications=yes
RestartApplications=no
ChangesEnvironment=yes

[Tasks]
Name: "desktopicon"; Description: "Create a &desktop shortcut"; GroupDescription: "Shortcuts:"; Flags: unchecked
Name: "addtopath"; Description: "Add the stoactl command to &PATH"; GroupDescription: "Command line:"

[Files]
Source: "{#SourceDir}\stoa.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\stoactl.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\..\THIRD-PARTY-LICENSES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Stoa Hub"; Filename: "{app}\stoa.exe"; Comment: "One window for the whole suite"
Name: "{autodesktop}\Stoa Hub"; Filename: "{app}\stoa.exe"; Comment: "One window for the whole suite"; Tasks: desktopicon

[Registry]
; "stoa" in the Run dialog (Win+R).
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\stoa.exe"; ValueType: string; ValueName: ""; ValueData: "{app}\stoa.exe"; Flags: uninsdeletekey

[Run]
Filename: "{app}\stoa.exe"; Description: "Open Stoa Hub"; Flags: nowait postinstall skipifsilent

[Code]
const
  WaitSteps = 300;
  WaitStep = 100;

// Windows refuses to open a program for writing while it runs.
function IsFree(Path: String): Boolean;
var
  Stream: TFileStream;
begin
  Result := True;
  if not FileExists(Path) then
    exit;
  try
    Stream := TFileStream.Create(Path, fmOpenReadWrite or fmShareDenyNone);
    Stream.Free;
  except
    Result := False;
  end;
end;

function IsClosed(Dir: String): Boolean;
begin
  Result := IsFree(Dir + '\stoa.exe') and IsFree(Dir + '\stoactl.exe');
end;

function WaitUntilClosed(Dir: String): Boolean;
var
  Step: Integer;
begin
  for Step := 1 to WaitSteps do
  begin
    Result := IsClosed(Dir);
    if Result then
      exit;
    Sleep(WaitStep);
  end;
end;

// Stoa starts its own update and then ends, so a silent install waits for that.
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if WizardSilent() and not WaitUntilClosed(ExpandConstant('{app}')) then
    Result := 'Stoa Hub is still open.';
end;

// Runs after a failed install too, so Stoa always comes back and can say what happened.
procedure DeinitializeSetup();
var
  Program: String;
  ResultCode: Integer;
begin
  Program := ExpandConstant('{param:reopen}');
  if (Program <> '') and FileExists(Program) then
    Exec(Program, '--updated {#AppVersion}', '', SW_SHOWNORMAL, ewNoWait, ResultCode);
end;

function InitializeUninstall(): Boolean;
begin
  Result := IsClosed(ExpandConstant('{app}'));
  while not Result and not UninstallSilent() do
  begin
    if MsgBox('Stoa Hub is open. Close it to uninstall it.', mbError, MB_RETRYCANCEL) = IDCANCEL then
      exit;
    Result := IsClosed(ExpandConstant('{app}'));
  end;
end;

procedure AddToPath(Dir: String);
var
  Path: String;
begin
  if not RegQueryStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', Path) then
  begin
    // Never overwrite a PATH that exists but can't be read.
    if RegValueExists(HKEY_CURRENT_USER, 'Environment', 'Path') then
      exit;
    Path := '';
  end;
  if Pos(';' + Lowercase(Dir) + ';', ';' + Lowercase(Path) + ';') > 0 then
    exit;
  if (Path <> '') and (Path[Length(Path)] <> ';') then
    Path := Path + ';';
  RegWriteExpandStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', Path + Dir);
end;

procedure RemoveFromPath(Dir: String);
var
  Path: String;
  Start: Integer;
begin
  if not RegQueryStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', Path) then
    exit;
  Start := Pos(';' + Lowercase(Dir) + ';', ';' + Lowercase(Path) + ';');
  if Start = 0 then
    exit;
  Delete(Path, Start, Length(Dir) + 1);
  if Start > Length(Path) then
    while (Path <> '') and (Path[Length(Path)] = ';') do
      Delete(Path, Length(Path), 1);
  RegWriteExpandStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', Path);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) and WizardIsTaskSelected('addtopath') then
    AddToPath(ExpandConstant('{app}'));
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
    RemoveFromPath(ExpandConstant('{app}'));
end;
