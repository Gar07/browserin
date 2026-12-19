; Inno Setup 6 script for Browserin Windows x64 Installer (per-user by default, no admin required)
#ifndef AppVersion
  #define AppVersion "1.0.9"
#endif

[Setup]
AppId={{7B6F19A4-83D2-4A9E-9A51-6D4C2F9E4A01}
AppName=Browserin
LicenseFile=..\..\LICENSE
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
Name: "id"; MessagesFile: "compiler:Languages\Indonesian.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\..\target\release\browserin.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\NOTICE"; DestDir: "{app}"; Flags: ignoreversion
#if FileExists("..\..\THIRD_PARTY_NOTICES.md")
Source: "..\..\THIRD_PARTY_NOTICES.md"; DestDir: "{app}"; Flags: ignoreversion
#endif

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

[Code]
function IsWebView2RuntimeInstalled: Boolean;
var
  Version: String;
begin
  Result :=
    (RegQueryStringValue(HKLM64, 'SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}', 'pv', Version) and (Version <> '')) or
    (RegQueryStringValue(HKCU, 'SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}', 'pv', Version) and (Version <> ''));
end;

procedure InitializeWizard;
var
  ResultCode: Integer;
  BootstrapperPath: String;
begin
  if IsWebView2RuntimeInstalled then
    Exit;
  if MsgBox('Browserin memerlukan Microsoft Edge WebView2 Runtime yang belum terpasang. Unduh dan pasang sekarang (memerlukan koneksi internet)?', mbConfirmation, MB_YESNO) <> IDYES then
    Abort;
  try
    DownloadTemporaryFile('https://go.microsoft.com/fwlink/p/?LinkId=2124703', 'MicrosoftEdgeWebView2RuntimeInstallerX64.exe', '', nil);
  except
    MsgBox('Gagal mengunduh WebView2 Runtime. Pasang manual dari https://developer.microsoft.com/en-us/microsoft-edge/webview2/ lalu jalankan ulang installer.', mbError, MB_OK);
    Abort;
  end;
  BootstrapperPath := ExpandConstant('{tmp}\MicrosoftEdgeWebView2RuntimeInstallerX64.exe');
  if not ShellExec('runas', BootstrapperPath, '/silent /install', '', SW_SHOW, ewWaitUntilTerminated, ResultCode) then
  begin
    MsgBox('Gagal menjalankan pemasang WebView2 Runtime (mungkin izin administrator ditolak).', mbError, MB_OK);
    Abort;
  end;
  if ResultCode <> 0 then
  begin
    MsgBox('Pemasangan WebView2 Runtime gagal (kode ' + IntToStr(ResultCode) + ').', mbError, MB_OK);
    Abort;
  end;
end;
