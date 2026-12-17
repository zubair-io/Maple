; maple.iss — Inno Setup script for the Maple Windows installer (#6641).
;
;   ISCC.exe /DAppVersion=1.2.3 /DAppArch=x64 /DAppExe=<abs path to Maple.exe> \
;            /DOutputDir=<abs path for the Setup exe> maple.iss
;
; Per-user install (no UAC prompt): PrivilegesRequired=lowest makes {autopf}
; resolve to {localappdata}\Programs. The payload is the one self-contained
; executable.
;
; This is the installer the WinUI app shipped with until #6641, under the same
; AppId, so it upgrades that install in place: it clears the WinUI payload from
; {app} and takes that installer's {app}\bin entry back off the user PATH.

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
#ifndef OutputDir
  #define OutputDir "Output"
#endif

[Setup]
; Never change AppId — it is how upgrades find the existing install.
AppId={{C184DDCD-C823-4843-9020-B6B08DB331E2}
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
ChangesEnvironment=yes
UninstallDisplayIcon={app}\Maple.exe
WizardStyle=modern

[Files]
Source: "{#AppExe}"; DestDir: "{app}"; DestName: "Maple.exe"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Maple"; Filename: "{app}\Maple.exe"

[Run]
Filename: "{app}\Maple.exe"; Description: "Open Maple"; Flags: nowait postinstall skipifsilent

[Code]
// Clears what an earlier install left in {app}: the WinUI app was a folder of
// several hundred files. The uninstaller's own files stay, so Setup keeps one
// uninstall entry across the upgrade.
procedure ClearEarlierPayload;
var
  Dir: string;
  Found: TFindRec;
begin
  Dir := ExpandConstant('{app}');
  if not FindFirst(Dir + '\*', Found) then
    exit;
  try
    repeat
      if (Found.Name <> '.') and (Found.Name <> '..')
        and (CompareText(Copy(Found.Name, 1, 5), 'unins') <> 0) then
      begin
        if Found.Attributes and FILE_ATTRIBUTE_DIRECTORY <> 0 then
          DelTree(Dir + '\' + Found.Name, True, True, True)
        else
          DeleteFile(Dir + '\' + Found.Name);
      end;
    until not FindNext(Found);
  finally
    FindClose(Found);
  end;
end;

// Rebuilds the user PATH without the WinUI installer's {app}\bin entry: split
// on ';', drop that entry (and empty segments), rejoin.
procedure RemoveBinFromPath;
var
  OrigPath, NewPath, Entry, BinDir: string;
  P: Integer;
  Found: Boolean;
begin
  if not RegQueryStringValue(HKCU, 'Environment', 'Path', OrigPath) then
    exit;
  BinDir := ExpandConstant('{app}\bin');
  NewPath := '';
  Found := False;
  while OrigPath <> '' do
  begin
    P := Pos(';', OrigPath);
    if P = 0 then
    begin
      Entry := OrigPath;
      OrigPath := '';
    end
    else
    begin
      Entry := Copy(OrigPath, 1, P - 1);
      Delete(OrigPath, 1, P);
    end;
    if CompareText(Entry, BinDir) = 0 then
      Found := True
    else if Entry <> '' then
    begin
      if NewPath <> '' then
        NewPath := NewPath + ';';
      NewPath := NewPath + Entry;
    end;
  end;
  if Found then
    RegWriteExpandStringValue(HKCU, 'Environment', 'Path', NewPath);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssInstall then
    ClearEarlierPayload;
  if CurStep = ssPostInstall then
    RemoveBinFromPath;
end;
