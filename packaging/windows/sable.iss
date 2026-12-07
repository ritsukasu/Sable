; Inno Setup script for the Sable installer. Built by the release workflow:
;   iscc /DAppVersion=0.9.1 packaging\windows\sable.iss
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
AppId={{6F1C2E1B-7C3A-4D0E-9B54-5A0B1E000001}
AppName=Sable
AppVersion={#AppVersion}
AppPublisher=Sable contributors
AppPublisherURL=https://github.com/ritsukasu/sable
DefaultDirName={autopf}\Sable
DefaultGroupName=Sable
UninstallDisplayIcon={app}\sable.exe
SetupIconFile=sable.ico
OutputDir=..\..\dist
OutputBaseFilename=sable-{#AppVersion}-x86_64-windows-setup
Compression=lzma2
SolidCompression=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
WizardStyle=modern
ChangesAssociations=yes
LicenseFile=..\..\LICENSE

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked
Name: "assoc"; Description: "Open .sable projects with Sable"
Name: "addtopath"; Description: "Add sable-cli to PATH"; Flags: unchecked

[Files]
Source: "..\..\target\release\sable.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\release\sable-cli.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\assets\fonts\*"; DestDir: "{app}\fonts"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\Sable"; Filename: "{app}\sable.exe"
Name: "{group}\Uninstall Sable"; Filename: "{uninstallexe}"
Name: "{autodesktop}\Sable"; Filename: "{app}\sable.exe"; Tasks: desktopicon

[Registry]
Root: HKA; Subkey: "Software\Classes\.sable"; ValueType: string; ValueData: "Sable.Project"; Flags: uninsdeletevalue; Tasks: assoc
Root: HKA; Subkey: "Software\Classes\Sable.Project"; ValueType: string; ValueData: "Sable project"; Flags: uninsdeletekey; Tasks: assoc
Root: HKA; Subkey: "Software\Classes\Sable.Project\DefaultIcon"; ValueType: string; ValueData: "{app}\sable.exe,0"; Tasks: assoc
Root: HKA; Subkey: "Software\Classes\Sable.Project\shell\open\command"; ValueType: string; ValueData: """{app}\sable.exe"" ""%1"""; Tasks: assoc
Root: HKCU; Subkey: "Environment"; ValueType: expandsz; ValueName: "Path"; ValueData: "{olddata};{app}"; Tasks: addtopath; Check: NeedsPath(ExpandConstant('{app}'))

[Run]
Filename: "{app}\sable.exe"; Description: "Launch Sable"; Flags: nowait postinstall skipifsilent

[Code]
function NeedsPath(Dir: string): Boolean;
var Paths: string;
begin
  if not RegQueryStringValue(HKCU, 'Environment', 'Path', Paths) then Paths := '';
  Result := Pos(';' + Lowercase(Dir) + ';', ';' + Lowercase(Paths) + ';') = 0;
end;
