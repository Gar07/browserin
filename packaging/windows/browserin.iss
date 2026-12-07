; Inno Setup 6 script for Browserin Windows x64 Installer (per-user by default, no admin required)
#ifndef AppVersion
  #define AppVersion "1.0.3"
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
