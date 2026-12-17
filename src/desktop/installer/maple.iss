; maple.iss — Inno Setup script for the Maple Windows installer (#6641).
;
;   ISCC.exe /DAppVersion=1.2.3 /DAppArch=x64 /DAppExe=<abs path to Maple.exe> \
;            /DOutputDir=<abs path for the Setup exe> maple.iss
;
; Per-user install (no UAC prompt): PrivilegesRequired=lowest makes {autopf}
; resolve to {localappdata}\Programs. The payload is the one self-contained
; executable.
;
; It carries the AppId the WinUI app's installer had until #6641, so it upgrades
; that install in place: the WinUI install's own uninstaller runs first.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef AppExe
  #define AppExe "..\target\release\maple-desktop.exe"
#endif
#ifndef AppArch
  #define AppArch "x64"
#endif
#if AppArch == "arm64"
  #define AllowedArch "arm64"
#elif AppArch == "x64"
  #define AllowedArch "x64compatible"
#else
  #error Unsupported AppArch
#endif
#define AppGuid "C184DDCD-C823-4843-9020-B6B08DB331E2"
#ifndef OutputDir
  #define OutputDir "Output"
#endif

[Setup]
; Never change AppId — it is how upgrades find the existing install.
AppId={{{#AppGuid}}
AppName=Maple
AppVersion={#AppVersion}
AppPublisher=Just Maple
AppPublisherURL=https://justmaple.app
DefaultDirName={autopf}\Maple
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir={#OutputDir}
OutputBaseFilename=MapleSetup-{#AppArch}-{#AppVersion}
Compression=lzma2
SolidCompression=yes
ArchitecturesAllowed={#AllowedArch}
ArchitecturesInstallIn64BitMode={#AllowedArch}
UninstallDisplayIcon={app}\Maple.exe
WizardStyle=modern

[Files]
Source: "{#AppExe}"; DestDir: "{app}"; DestName: "Maple.exe"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Maple"; Filename: "{app}\Maple.exe"

; The app lists itself under Explorer's "Open with" at launch (src/open_with.rs);
; uninstalling takes that entry away again.
[Registry]
Root: HKCU; Subkey: "Software\Classes\Maple.Exposure.Image"; Flags: dontcreatekey uninsdeletekey

[Run]
Filename: "{app}\Maple.exe"; Description: "Open Maple"; Flags: nowait postinstall skipifsilent

[Code]
// An install the WinUI app left in {app} is removed by its own uninstaller, which
// deletes exactly the files that installer wrote and takes its {app}\bin entry off
// the user PATH. Nothing else in the folder is touched.
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Uninstaller: string;
  ExitCode: Integer;
begin
  Result := '';
  if not FileExists(ExpandConstant('{app}\Maple.WinUI.exe')) then
    exit;
  if not RegQueryStringValue(HKCU,
    'Software\Microsoft\Windows\CurrentVersion\Uninstall\{{#AppGuid}}_is1',
    'UninstallString', Uninstaller) then
    exit;
  Uninstaller := RemoveQuotes(Uninstaller);
  if not Exec(Uninstaller, '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART', '',
    SW_HIDE, ewWaitUntilTerminated, ExitCode) or (ExitCode <> 0) then
    Result := 'The earlier version of Maple could not be removed. Uninstall it from Settings, then run this installer again.';
end;
