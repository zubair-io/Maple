; maple-desktop.iss — Inno Setup script for the Maple desktop shell on Windows (#6641).
;
;   ISCC.exe /DAppVersion=1.2.3 /DAppArch=x64 /DAppExe=<abs path to maple-desktop.exe> \
;            /DOutputDir=<abs path for the Setup exe> maple-desktop.iss
;
; Per-user install, as the WinUI installer (src\windows\installer\maple.iss) is:
; PrivilegesRequired=lowest makes {autopf} resolve to {localappdata}\Programs, so
; there is no UAC prompt. The payload is the one self-contained executable.
;
; It installs beside the WinUI app while the two are compared: its own AppId, name
; and folder. Replacing the WinUI app means taking that script's AppId and name.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef AppExe
  #define AppExe "..\target\release\maple-desktop.exe"
#endif
#ifndef AppArch
  #define AppArch "x64"
#endif
#if AppArch == "x64"
  #define AllowedArch "x64compatible"
#else
  #error Unsupported AppArch
#endif
#ifndef OutputDir
  #define OutputDir "Output"
#endif

[Setup]
; Never change AppId — it is how upgrades find the existing install.
AppId={{3246974D-2942-4AE8-8BFE-1B1A087789BC}
AppName=Maple Preview
AppVersion={#AppVersion}
AppPublisher=Just Maple
AppPublisherURL=https://justmaple.app
DefaultDirName={autopf}\Maple Preview
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir={#OutputDir}
OutputBaseFilename=MaplePreviewSetup-{#AppArch}-{#AppVersion}
Compression=lzma2
SolidCompression=yes
ArchitecturesAllowed={#AllowedArch}
ArchitecturesInstallIn64BitMode={#AllowedArch}
UninstallDisplayIcon={app}\maple-desktop.exe
WizardStyle=modern

[Files]
Source: "{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Maple Preview"; Filename: "{app}\maple-desktop.exe"

[Run]
Filename: "{app}\maple-desktop.exe"; Description: "Open Maple Preview"; Flags: nowait postinstall skipifsilent
