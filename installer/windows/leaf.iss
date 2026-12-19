; Inno Setup script for Leaf's Windows installer (leaf-windows-x64-setup.exe).
; The release workflow compiles it with Inno Setup 6:
;
;   ISCC.exe /DAppVersion=0.1.0 /DSourceDir=<folder with leaf.exe, pdfium.dll,
;            PDFium-LICENSE, JetBrainsMono-LICENSE> /DIconFile=<leaf.ico> /DOutputDir=<folder> leaf.iss
;
; It installs for the current user by default (no admin rights), into
; %LOCALAPPDATA%\Programs\Leaf, and offers an all-users install instead. It
; adds a Start menu entry, Leaf under "Open with" and Settings > Default apps
; for PDFs, `leaf` on PATH, and an entry in Settings > Apps to uninstall it.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\..\dist\leaf"
#endif
#ifndef OutputDir
  #define OutputDir "..\..\dist"
#endif

[Setup]
; Never change AppId: Windows uses it to find an installed Leaf to upgrade.
AppId={{24137CB1-4D33-4945-ADBD-C7C5E50DC88E}
AppName=Leaf
AppVersion={#AppVersion}
AppVerName=Leaf {#AppVersion}
AppPublisher=vyeos
AppPublisherURL=https://github.com/vyeos/leaf
AppSupportURL=https://github.com/vyeos/leaf/issues
AppUpdatesURL=https://github.com/vyeos/leaf/releases
DefaultDirName={autopf}\Leaf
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
OutputBaseFilename=leaf-windows-x64-setup
#ifdef IconFile
SetupIconFile={#IconFile}
#endif
UninstallDisplayIcon={app}\leaf.exe
UninstallDisplayName=Leaf
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes

[Tasks]
Name: desktopicon; Description: "Create a &desktop shortcut"; GroupDescription: "Additional shortcuts:"; Flags: unchecked

[Files]
Source: "{#SourceDir}\leaf.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\pdfium.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\PDFium-LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\JetBrainsMono-LICENSE"; DestDir: "{app}"; Flags: ignoreversion

; Leaf was called Quire before 0.2.0. The same AppId makes this an upgrade of
; a Quire install, in its folder; clear what only the old name used.
[InstallDelete]
Type: files; Name: "{app}\quire.exe"
Type: files; Name: "{autoprograms}\Quire.lnk"
Type: files; Name: "{autodesktop}\Quire.lnk"

[Icons]
Name: "{autoprograms}\Leaf"; Filename: "{app}\leaf.exe"
Name: "{autodesktop}\Leaf"; Filename: "{app}\leaf.exe"; Tasks: desktopicon

[Registry]
; Keys from the old name, Quire (see [InstallDelete]).
Root: HKA; Subkey: "Software\Classes\Quire.PDF"; ValueType: none; Flags: deletekey
Root: HKA; Subkey: "Software\Classes\Applications\quire.exe"; ValueType: none; Flags: deletekey
Root: HKA; Subkey: "Software\Quire"; ValueType: none; Flags: deletekey
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: none; ValueName: "Quire"; Flags: deletevalue
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\quire.exe"; ValueType: none; Flags: deletekey

; "Open with" for PDFs.
Root: HKA; Subkey: "Software\Classes\Leaf.PDF"; ValueType: string; ValueData: "PDF Document"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Leaf.PDF\DefaultIcon"; ValueType: string; ValueData: """{app}\leaf.exe"",0"
Root: HKA; Subkey: "Software\Classes\Leaf.PDF\shell\open\command"; ValueType: string; ValueData: """{app}\leaf.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\.pdf\OpenWithProgids"; ValueType: string; ValueName: "Leaf.PDF"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Applications\leaf.exe"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "Leaf"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Applications\leaf.exe\SupportedTypes"; ValueType: string; ValueName: ".pdf"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\leaf.exe\shell\open\command"; ValueType: string; ValueData: """{app}\leaf.exe"" ""%1"""

; Settings > Default apps.
Root: HKA; Subkey: "Software\Leaf"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Leaf\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "Leaf"
Root: HKA; Subkey: "Software\Leaf\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "A calm, fast PDF reader"
Root: HKA; Subkey: "Software\Leaf\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pdf"; ValueData: "Leaf.PDF"
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "Leaf"; ValueData: "Software\Leaf\Capabilities"; Flags: uninsdeletevalue

; Win+R "leaf".
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\leaf.exe"; ValueType: string; ValueData: "{app}\leaf.exe"; Flags: uninsdeletekey

; `leaf` and `leaf file.pdf` in any new terminal.
Root: HKCU; Subkey: "Environment"; ValueType: expandsz; ValueName: "Path"; ValueData: "{olddata};{app}"; Check: not IsAdminInstallMode and NeedsAddPath(ExpandConstant('{app}'))
Root: HKLM; Subkey: "SYSTEM\CurrentControlSet\Control\Session Manager\Environment"; ValueType: expandsz; ValueName: "Path"; ValueData: "{olddata};{app}"; Check: IsAdminInstallMode and NeedsAddPath(ExpandConstant('{app}'))

[Run]
Filename: "{app}\leaf.exe"; Description: "Open Leaf"; Flags: nowait postinstall skipifsilent
; After an update the app started (silently, with /RELAUNCH=1), start the new version.
Filename: "{app}\leaf.exe"; Flags: nowait runasoriginaluser; Check: ShouldRelaunch

[Code]
// The app passes /RELAUNCH=1 when it installs an update (src/family/update.rs).
function ShouldRelaunch: Boolean;
begin
  Result := ExpandConstant('{param:relaunch|0}') = '1';
end;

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
