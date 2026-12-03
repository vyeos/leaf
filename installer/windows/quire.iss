; Inno Setup script for Quire's Windows installer (quire-windows-x64-setup.exe).
; The release workflow compiles it with Inno Setup 6:
;
;   ISCC.exe /DAppVersion=0.1.0 /DSourceDir=<folder with quire.exe, pdfium.dll,
;            PDFium-LICENSE> /DIconFile=<quire.ico> /DOutputDir=<folder> quire.iss
;
; It installs for the current user by default (no admin rights), into
; %LOCALAPPDATA%\Programs\Quire, and offers an all-users install instead. It
; adds a Start menu entry, Quire under "Open with" and Settings > Default apps
; for PDFs, `quire` on PATH, and an entry in Settings > Apps to uninstall it.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\..\dist\quire"
#endif
#ifndef OutputDir
  #define OutputDir "..\..\dist"
#endif

[Setup]
; Never change AppId: Windows uses it to find an installed Quire to upgrade.
AppId={{24137CB1-4D33-4945-ADBD-C7C5E50DC88E}
AppName=Quire
AppVersion={#AppVersion}
AppVerName=Quire {#AppVersion}
AppPublisher=vyeos
AppPublisherURL=https://github.com/vyeos/quire
AppSupportURL=https://github.com/vyeos/quire/issues
AppUpdatesURL=https://github.com/vyeos/quire/releases
DefaultDirName={autopf}\Quire
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
ChangesAssociations=yes
ChangesEnvironment=yes
CloseApplications=yes
RestartApplications=no
OutputDir={#OutputDir}
OutputBaseFilename=quire-windows-x64-setup
#ifdef IconFile
SetupIconFile={#IconFile}
#endif
UninstallDisplayIcon={app}\quire.exe
UninstallDisplayName=Quire
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes

[Tasks]
Name: desktopicon; Description: "Create a &desktop shortcut"; GroupDescription: "Additional shortcuts:"; Flags: unchecked

[Files]
Source: "{#SourceDir}\quire.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\pdfium.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\PDFium-LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Quire"; Filename: "{app}\quire.exe"
Name: "{autodesktop}\Quire"; Filename: "{app}\quire.exe"; Tasks: desktopicon

[Registry]
; "Open with" for PDFs.
Root: HKA; Subkey: "Software\Classes\Quire.PDF"; ValueType: string; ValueData: "PDF Document"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Quire.PDF\DefaultIcon"; ValueType: string; ValueData: """{app}\quire.exe"",0"
Root: HKA; Subkey: "Software\Classes\Quire.PDF\shell\open\command"; ValueType: string; ValueData: """{app}\quire.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\.pdf\OpenWithProgids"; ValueType: string; ValueName: "Quire.PDF"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Applications\quire.exe"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "Quire"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Applications\quire.exe\SupportedTypes"; ValueType: string; ValueName: ".pdf"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\quire.exe\shell\open\command"; ValueType: string; ValueData: """{app}\quire.exe"" ""%1"""

; Settings > Default apps.
Root: HKA; Subkey: "Software\Quire"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Quire\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "Quire"
Root: HKA; Subkey: "Software\Quire\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "A calm, fast PDF reader"
Root: HKA; Subkey: "Software\Quire\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pdf"; ValueData: "Quire.PDF"
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "Quire"; ValueData: "Software\Quire\Capabilities"; Flags: uninsdeletevalue

; Win+R "quire".
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\quire.exe"; ValueType: string; ValueData: "{app}\quire.exe"; Flags: uninsdeletekey

; `quire` and `quire file.pdf` in any new terminal.
Root: HKCU; Subkey: "Environment"; ValueType: expandsz; ValueName: "Path"; ValueData: "{olddata};{app}"; Check: not IsAdminInstallMode and NeedsAddPath(ExpandConstant('{app}'))
Root: HKLM; Subkey: "SYSTEM\CurrentControlSet\Control\Session Manager\Environment"; ValueType: expandsz; ValueName: "Path"; ValueData: "{olddata};{app}"; Check: IsAdminInstallMode and NeedsAddPath(ExpandConstant('{app}'))

[Run]
Filename: "{app}\quire.exe"; Description: "Open Quire"; Flags: nowait postinstall skipifsilent

[Code]
function PathKey(var Root: Integer): String;
begin
  if IsAdminInstallMode then begin
    Root := HKEY_LOCAL_MACHINE;
    Result := 'SYSTEM\CurrentControlSet\Control\Session Manager\Environment';
  end else begin
    Root := HKEY_CURRENT_USER;
    Result := 'Environment';
  end;
end;

function NeedsAddPath(Dir: String): Boolean;
var
  Root: Integer;
  Key, Path: String;
begin
  Key := PathKey(Root);
  if not RegQueryStringValue(Root, Key, 'Path', Path) then begin
    Result := True;
    exit;
  end;
  Result := Pos(';' + Uppercase(Dir) + ';', ';' + Uppercase(Path) + ';') = 0;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Root: Integer;
  Key, Path, Dir: String;
  P: Integer;
begin
  if CurUninstallStep <> usPostUninstall then exit;
  Key := PathKey(Root);
  if not RegQueryStringValue(Root, Key, 'Path', Path) then exit;
  Dir := ExpandConstant('{app}');
  Path := ';' + Path + ';';
  P := Pos(';' + Uppercase(Dir) + ';', Uppercase(Path));
  if P = 0 then exit;
  Delete(Path, P, Length(Dir) + 1);
  Path := Copy(Path, 2, Length(Path) - 2);
  RegWriteExpandStringValue(Root, Key, 'Path', Path);
end;
