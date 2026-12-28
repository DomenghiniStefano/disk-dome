; DiskDome's installer, compiled by Inno Setup 7 (`docs/architecture.md` › Installer). Build it with
; `./scripts/installer.ps1`, which builds the release binaries and passes AppVersion, BinDir and OutDir.
;
; The program goes to Program Files, per machine: a folder a standard user cannot write, the only place the app offers
; scan mode 1 from (`diskdome_platform::elevated::runs_from_protected_folder`). The scanner sits beside `diskdome.exe`,
; where the app launches it. Only Setup itself is elevated; the parts that belong to the user (App Paths, the PATH,
; «Analyze with DiskDome», the Start menu shortcut) are written for the user, HKCU only, and the app it starts at the
; end runs with the user's own rights (rule 4). The uninstaller removes exactly what Setup added.

#if VER < EncodeVer(7, 0, 0)
  #error Inno Setup 7 or later is needed (SetupArchitecture)
#endif
#ifndef AppVersion
  #error Build with ./scripts/installer.ps1, which passes AppVersion, BinDir and OutDir
#endif

; The Start menu shortcut's AppUserModelID: Windows' notifications name the app by it (`docs/architecture.md` ›
; Installer); the app's process is to carry the same one.
#define AppUserModelID "DiskDome.DiskDome"
; The key of «Analyze with DiskDome» under each shell class; Settings › File Explorer removes and restores it.
#define VerbKey "DiskDome"
#define Brand "..\crates\ui\ui\assets\brand"

[Setup]
; The same id for every version, so a new version installs over the old one.
AppId={{8C517A6A-8E42-43EE-B8E5-697162FDDC34}
AppName=DiskDome
AppVersion={#AppVersion}
AppPublisherURL=https://github.com/DomenghiniStefano/disk-dome
DefaultDirName={autopf}\DiskDome
; Program Files only: a folder the user picks could be writable, and the app would then not offer scan mode 1.
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=admin
; The user parts are meant for the account that runs Setup (see the header): no warning about them.
UsedUserAreasWarning=no
SetupArchitecture=x64
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
; The user's PATH changes: running programs are told.
ChangesEnvironment=yes
; A running DiskDome is closed before its files are replaced.
CloseApplications=yes
LicenseFile=..\LICENSE
SetupIconFile={#Brand}\installer.ico
UninstallDisplayIcon={app}\diskdome.ico
UninstallDisplayName=DiskDome
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
OutputDir={#OutDir}
OutputBaseFilename=DiskDome-{#AppVersion}-setup

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "it"; MessagesFile: "compiler:Languages\Italian.isl"

[CustomMessages]
en.AnalyzeWith=Analyze with DiskDome
it.AnalyzeWith=Analizza con DiskDome

[Files]
Source: "{#BinDir}\diskdome.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BinDir}\diskdome-scanner.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BinDir}\diskdome-cli.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Brand}\diskdome.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\DiskDome"; Filename: "{app}\diskdome.exe"; IconFilename: "{app}\diskdome.ico"; AppUserModelID: "{#AppUserModelID}"

[Registry]
; `diskdome` from Win+R and from any prompt (`docs/screens.md` § 6.20).
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\diskdome.exe"; ValueType: string; ValueName: ""; ValueData: "{app}\diskdome.exe"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\diskdome.exe"; ValueType: string; ValueName: "Path"; ValueData: "{app}"
; «Analyze with DiskDome» on a folder, a drive and the background of an open folder, never on a file: a static verb,
; no shell extension (§ 6.20).
Root: HKCU; Subkey: "Software\Classes\Directory\shell\{#VerbKey}"; ValueType: string; ValueName: ""; ValueData: "{cm:AnalyzeWith}"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Directory\shell\{#VerbKey}"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\diskdome.ico"
Root: HKCU; Subkey: "Software\Classes\Directory\shell\{#VerbKey}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\diskdome.exe"" ""%1"""
Root: HKCU; Subkey: "Software\Classes\Drive\shell\{#VerbKey}"; ValueType: string; ValueName: ""; ValueData: "{cm:AnalyzeWith}"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Drive\shell\{#VerbKey}"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\diskdome.ico"
Root: HKCU; Subkey: "Software\Classes\Drive\shell\{#VerbKey}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\diskdome.exe"" ""%1"""
Root: HKCU; Subkey: "Software\Classes\Directory\Background\shell\{#VerbKey}"; ValueType: string; ValueName: ""; ValueData: "{cm:AnalyzeWith}"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Directory\Background\shell\{#VerbKey}"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\diskdome.ico"
Root: HKCU; Subkey: "Software\Classes\Directory\Background\shell\{#VerbKey}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\diskdome.exe"" ""%V"""

[Run]
; Started as the user who ran Setup, never elevated (rule 4).
Filename: "{app}\diskdome.exe"; Description: "{cm:LaunchProgram,DiskDome}"; Flags: postinstall nowait skipifsilent runasoriginaluser

[Code]
const
  EnvironmentKey = 'Environment';
  PathValue = 'Path';
  // Says that Setup added the program's folder to the user's PATH, so the uninstaller removes it only then.
  MarkerKey = 'Software\DiskDome';
  MarkerValue = 'AddedToPath';

function UserPath(): String;
begin
  if not RegQueryStringValue(HKEY_CURRENT_USER, EnvironmentKey, PathValue, Result) then
    Result := '';
end;

function SameFolder(const Entry, Folder: String): Boolean;
begin
  Result := CompareText(RemoveBackslashUnlessRoot(Trim(Entry)), RemoveBackslashUnlessRoot(Folder)) = 0;
end;

// The PATH's entries, in order, without those naming Folder; every other entry is kept as it was.
function WithoutFolder(const Paths, Folder: String): String;
var
  Rest, Entry: String;
  Split: Integer;
  First: Boolean;
begin
  Result := '';
  First := True;
  Rest := Paths;
  repeat
    Split := Pos(';', Rest);
    if Split = 0 then begin
      Entry := Rest;
      Rest := '';
    end else begin
      Entry := Copy(Rest, 1, Split - 1);
      Delete(Rest, 1, Split);
    end;
    if not SameFolder(Entry, Folder) then begin
      if not First then
        Result := Result + ';';
      Result := Result + Entry;
      First := False;
    end;
  until Split = 0;
end;

function HasFolder(const Paths, Folder: String): Boolean;
begin
  Result := WithoutFolder(Paths, Folder) <> Paths;
end;

procedure AddToUserPath();
var
  Paths, Folder: String;
begin
  Folder := ExpandConstant('{app}');
  Paths := UserPath();
  if HasFolder(Paths, Folder) then
    exit;
  if (Paths <> '') and (Paths[Length(Paths)] <> ';') then
    Paths := Paths + ';';
  if RegWriteExpandStringValue(HKEY_CURRENT_USER, EnvironmentKey, PathValue, Paths + Folder) then
    RegWriteStringValue(HKEY_CURRENT_USER, MarkerKey, MarkerValue, '1');
end;

procedure RemoveFromUserPath();
var
  Marker: String;
begin
  if not RegQueryStringValue(HKEY_CURRENT_USER, MarkerKey, MarkerValue, Marker) then
    exit;
  RegWriteExpandStringValue(HKEY_CURRENT_USER, EnvironmentKey, PathValue,
    WithoutFolder(UserPath(), ExpandConstant('{app}')));
  RegDeleteValue(HKEY_CURRENT_USER, MarkerKey, MarkerValue);
  RegDeleteKeyIfEmpty(HKEY_CURRENT_USER, MarkerKey);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
    AddToUserPath();
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
    RemoveFromUserPath();
end;
