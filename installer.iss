; MD3 Notify for Windows - Inno Setup 6 Installer Script
#ifndef MyAppVersion
  #define MyAppVersion "1.20"
#endif

[Setup]
AppId={{B8E7A2D4-91C5-4F3A-8D6E-2C4B7A1F9E30}
AppName=MD3 Notify for Windows
AppVersion={#MyAppVersion}
AppPublisher=fantasy467
AppPublisherURL=https://github.com/fantasy467/md3-notify-windows
AppSupportURL=https://github.com/fantasy467/md3-notify-windows/issues
DefaultDirName={localappdata}\MD3Notify
DefaultGroupName=MD3 Notify
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputBaseFilename=MD3Notify-Setup-v{#MyAppVersion}
SetupIconFile=app_icon.ico
UninstallDisplayIcon={app}\app_icon.ico
UninstallDisplayName=MD3 Notify for Windows
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=yes

[Languages]
Name: "chinesesimplified"; MessagesFile: "compiler:Languages\ChineseSimplified.isl"

[Files]
Source: "md3_theme.ps1"; DestDir: "{app}"; Flags: ignoreversion
Source: "clip_notify.ps1"; DestDir: "{app}"; Flags: ignoreversion
Source: "fonts\*"; DestDir: "{app}\fonts"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "scrcpy\*"; DestDir: "{app}\scrcpy"; Flags: ignoreversion recursesubdirs createallsubdirs skipifsourcedoesntexist
Source: "send_to_phone.ps1"; DestDir: "{app}"; Flags: ignoreversion
Source: "app_icon.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "app_icon_hidden.ico"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "pixel_warm_soft.wav"; DestDir: "{app}"; Flags: ignoreversion
Source: "md3_config.example.json"; DestDir: "{app}"; Flags: ignoreversion
Source: "install.ps1"; DestDir: "{app}"; Flags: ignoreversion
Source: "uninstall.ps1"; DestDir: "{app}"; Flags: ignoreversion
Source: "一键安装.bat"; DestDir: "{app}"; Flags: ignoreversion
Source: "README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\MD3 Notify"; Filename: "wscript.exe"; Parameters: """{app}\run_hidden.vbs"""; WorkingDir: "{app}"; IconFilename: "{app}\app_icon.ico"

[Run]
Filename: "powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File ""{app}\install.ps1"""; StatusMsg: "正在配置 MD3 通知并在后台启动..."; Flags: runhidden waituntilterminated

[UninstallRun]
Filename: "powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -Command ""Get-CimInstance Win32_Process | Where-Object {{ $_.CommandLine -like '*clip_notify.ps1*' } | ForEach-Object {{ Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }"""; Flags: runhidden waituntilterminated; RunOnceId: "StopMD3Notify"
Filename: "powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File ""{app}\uninstall.ps1"""; Flags: runhidden waituntilterminated; RunOnceId: "CleanMD3Notify"

[UninstallDelete]
Type: files; Name: "{app}\run_hidden.vbs"

[Code]
procedure StopRunningInstance();
var
  ResultCode: Integer;
begin
  Exec('powershell.exe',
       '-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -Command "Get-CimInstance Win32_Process | Where-Object { $_.CommandLine -like ''*clip_notify.ps1*'' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }"',
       '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Exec('taskkill.exe', '/F /IM scrcpy.exe /IM adb.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  StopRunningInstance();
  Result := '';
end;
