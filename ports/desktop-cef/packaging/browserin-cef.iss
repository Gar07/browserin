; Inno Setup 6 script for Browserin Desktop (Windows x64 per-user installer)
#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif

#define BrowserinId "{{FD36BC14-FF73-4BF1-85DC-6FA11993C889}"
#define BrowserinName "Browserin Lab"
#define BrowserinKey "Gar07BrowserinLab"
#define BrowserinClass "Gar07BrowserinLabHTML"
#define BrowserinMutex "Local\Gar07.Browserin.Lab.SingleInstance.Mutex"
#define BrowserinOwner "Gar07"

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
OutputDir=..\dist-packages
OutputBaseFilename=Browserin-win-x64-setup
SetupIconFile=..\..\..\assets\icon.ico
UninstallDisplayIcon={app}\browserin-cef.exe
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
Name: "indonesian"; MessagesFile: "..\..\..\packaging\windows\Indonesian.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\dist\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "..\..\..\core\assets\easyprivacy\EASYPRIVACY-NOTICE.txt"; DestDir: "{app}"
Source: "..\..\..\LICENSE"; DestDir: "{app}"
Source: "..\..\..\NOTICE"; DestDir: "{app}"
Source: "..\..\..\THIRD_PARTY_NOTICES.md"; DestDir: "{app}"

[Icons]
Name: "{group}\{#BrowserinName}"; Filename: "{app}\browserin-cef.exe"
Name: "{autodesktop}\{#BrowserinName}"; Filename: "{app}\browserin-cef.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\browserin-cef.exe"; Description: "{cm:LaunchProgram,{#BrowserinName}}"; Flags: nowait postinstall skipifsilent

[Registry]
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "{#BrowserinName}"; ValueData: "Software\{#BrowserinKey}\Capabilities"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\{#BrowserinKey}"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\{#BrowserinKey}\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "{#BrowserinName}"
Root: HKCU; Subkey: "Software\{#BrowserinKey}\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "{#BrowserinName} Multi-Role Browser"
Root: HKCU; Subkey: "Software\{#BrowserinKey}\Capabilities"; ValueType: string; ValueName: "ApplicationIcon"; ValueData: """{app}\browserin-cef.exe"",0"
Root: HKCU; Subkey: "Software\{#BrowserinKey}\Capabilities\URLAssociations"; ValueType: string; ValueName: "http"; ValueData: "{#BrowserinClass}"
Root: HKCU; Subkey: "Software\{#BrowserinKey}\Capabilities\URLAssociations"; ValueType: string; ValueName: "https"; ValueData: "{#BrowserinClass}"
Root: HKCU; Subkey: "Software\{#BrowserinKey}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".htm"; ValueData: "{#BrowserinClass}"
Root: HKCU; Subkey: "Software\{#BrowserinKey}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".html"; ValueData: "{#BrowserinClass}"
Root: HKCU; Subkey: "Software\{#BrowserinKey}\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pdf"; ValueData: "{#BrowserinClass}"
Root: HKCU; Subkey: "Software\Classes\{#BrowserinClass}"; ValueType: string; ValueName: ""; ValueData: "{#BrowserinName} HTML Document"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\{#BrowserinClass}"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""
Root: HKCU; Subkey: "Software\Classes\{#BrowserinClass}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\browserin-cef.exe"",0"
Root: HKCU; Subkey: "Software\Classes\{#BrowserinClass}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\browserin-cef.exe"" ""%1"""
