; Inno Setup 6 script for Browserin Windows x64 Installer (per-user by default, no admin required)
#ifndef AppVersion
  #define AppVersion "1.0.9"
#endif

[Setup]
AppId={{7B6F19A4-83D2-4A9E-9A51-6D4C2F9E4A01}
AppName=Browserin
AppVersion={#AppVersion}
AppVerName=Browserin {#AppVersion}
AppPublisher=insansimple
AppPublisherURL=https://github.com/insansimple/browserin
AppSupportURL=https://github.com/insansimple/browserin/releases
DefaultDirName={localappdata}\Programs\Browserin
DefaultGroupName=Browserin
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=..\..\dist
OutputBaseFilename=Browserin-win-x64-setup
SetupIconFile=..\..\assets\icon.ico
UninstallDisplayIcon={app}\browserin.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ChangesAssociations=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
AppMutex=Local\Browserin.Native.SingleInstance.Mutex
CloseApplications=yes
RestartApplications=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\..\target\release\browserin.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Browserin"; Filename: "{app}\browserin.exe"
Name: "{autodesktop}\Browserin"; Filename: "{app}\browserin.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\browserin.exe"; Description: "{cm:LaunchProgram,Browserin}"; Flags: nowait postinstall skipifsilent

[Registry]
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "Browserin"; ValueData: "Software\Browserin\Capabilities"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Browserin"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Browserin\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "Browserin"
Root: HKCU; Subkey: "Software\Browserin\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Browserin Multi-Role & Dual-View Browser"
Root: HKCU; Subkey: "Software\Browserin\Capabilities"; ValueType: string; ValueName: "ApplicationIcon"; ValueData: """{app}\browserin.exe"",0"
Root: HKCU; Subkey: "Software\Browserin\Capabilities\URLAssociations"; ValueType: string; ValueName: "http"; ValueData: "BrowserinHTML"
Root: HKCU; Subkey: "Software\Browserin\Capabilities\URLAssociations"; ValueType: string; ValueName: "https"; ValueData: "BrowserinHTML"
Root: HKCU; Subkey: "Software\Browserin\Capabilities\FileAssociations"; ValueType: string; ValueName: ".htm"; ValueData: "BrowserinHTML"
Root: HKCU; Subkey: "Software\Browserin\Capabilities\FileAssociations"; ValueType: string; ValueName: ".html"; ValueData: "BrowserinHTML"
Root: HKCU; Subkey: "Software\Browserin\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pdf"; ValueData: "BrowserinHTML"
Root: HKCU; Subkey: "Software\Classes\BrowserinHTML"; ValueType: string; ValueName: ""; ValueData: "Browserin HTML Document"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\BrowserinHTML"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""
Root: HKCU; Subkey: "Software\Classes\BrowserinHTML\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\browserin.exe"",0"
Root: HKCU; Subkey: "Software\Classes\BrowserinHTML\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\browserin.exe"" ""%1"""
