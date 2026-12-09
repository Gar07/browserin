; Inno Setup 6 script for Browserin Windows x64 Installer (per-user by default, no admin required)
#ifndef AppVersion
  #define AppVersion "1.1.0"
#endif

#ifdef ForkPreview
  #define BrowserinId "{{913BE552-A964-4630-9D13-949859DBB9C7}"
  #define BrowserinName "Browserin Preview"
  #define BrowserinKey "Gar07BrowserinPreview"
  #define BrowserinClass "Gar07BrowserinPreviewHTML"
  #define BrowserinMutex "Local\Gar07.Browserin.Preview.SingleInstance.Mutex"
  #define BrowserinOwner "Gar07"
#else
  #define BrowserinId "{{7B6F19A4-83D2-4A9E-9A51-6D4C2F9E4A01}"
  #define BrowserinName "Browserin"
  #define BrowserinKey "Browserin"
  #define BrowserinClass "BrowserinHTML"
  #define BrowserinMutex "Local\Browserin.Native.SingleInstance.Mutex"
  #define BrowserinOwner "insansimple"
#endif

[Setup]
AppId={#BrowserinId}
AppName={#BrowserinName}
AppVersion={#AppVersion}
AppVerName={#BrowserinName} {#AppVersion}
AppPublisher={#BrowserinOwner}
AppPublisherURL=https://github.com/{#BrowserinOwner}/browserin
AppSupportURL=https://github.com/{#BrowserinOwner}/browserin/releases
DefaultDirName={localappdata}\Programs\{#BrowserinName}
DefaultGroupName={#BrowserinName}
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
AppMutex={#BrowserinMutex}
CloseApplications=yes
RestartApplications=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "indonesian"; MessagesFile: "Indonesian.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\..\target\release\browserin.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\core\assets\easyprivacy\EASYPRIVACY-NOTICE.txt"; DestDir: "{app}"
Source: "..\..\LICENSE"; DestDir: "{app}"
Source: "..\..\THIRD_PARTY_NOTICES.md"; DestDir: "{app}"

[Icons]
Name: "{group}\{#BrowserinName}"; Filename: "{app}\browserin.exe"
Name: "{autodesktop}\{#BrowserinName}"; Filename: "{app}\browserin.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\browserin.exe"; Description: "{cm:LaunchProgram,{#BrowserinName}}"; Flags: nowait postinstall skipifsilent

[Registry]
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "{#BrowserinName}"; ValueData: "Software\{#BrowserinKey}\Capabilities"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\{#BrowserinKey}"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\{#BrowserinKey}\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "{#BrowserinName}"
Root: HKCU; Subkey: "Software\{#BrowserinKey}\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "{#BrowserinName} Multi-Role & Dual-View Browser"
Root: HKCU; Subkey: "Software\{#BrowserinKey}\Capabilities"; ValueType: string; ValueName: "ApplicationIcon"; ValueData: """{app}\browserin.exe"",0"
Root: HKCU; Subkey: "Software\{#BrowserinKey}\Capabilities\URLAssociations"; ValueType: string; ValueName: "http"; ValueData: "{#BrowserinClass}"
Root: HKCU; Subkey: "Software\{#BrowserinKey}\Capabilities\URLAssociations"; ValueType: string; ValueName: "https"; ValueData: "{#BrowserinClass}"
Root: HKCU; Subkey: "Software\{#BrowserinKey}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".htm"; ValueData: "{#BrowserinClass}"
Root: HKCU; Subkey: "Software\{#BrowserinKey}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".html"; ValueData: "{#BrowserinClass}"
Root: HKCU; Subkey: "Software\{#BrowserinKey}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pdf"; ValueData: "{#BrowserinClass}"
Root: HKCU; Subkey: "Software\Classes\{#BrowserinClass}"; ValueType: string; ValueName: ""; ValueData: "{#BrowserinName} HTML Document"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\{#BrowserinClass}"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""
Root: HKCU; Subkey: "Software\Classes\{#BrowserinClass}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\browserin.exe"",0"
Root: HKCU; Subkey: "Software\Classes\{#BrowserinClass}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\browserin.exe"" ""%1"""
