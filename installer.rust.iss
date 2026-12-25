; MD3 Notify for Windows (Rust 专用) - Inno Setup 6 Installer Script
; 不覆盖 main 分支的 PowerShell 版 installer.iss。
; 构建前请先执行 cargo build --release，并将以下产物放到 dist\：
;   dist\md3-notify.exe（CI Artifact md3-notify-rust-windows-x64 解压结构相同）
; 其他资源（图标 / 默认提示音）从仓库根目录读取。
#ifndef MyAppVersion
  #define MyAppVersion "0.3.0"
#endif

[Setup]
AppId={{C7D4E6A1-3F2B-4B8E-9E27-6E5D1A8C4F52}
AppName=MD3 Notify (Rust)
AppVersion={#MyAppVersion}
AppPublisher=fantasy467
AppPublisherURL=https://github.com/fantasy467/md3-notify-windows
AppSupportURL=https://github.com/fantasy467/md3-notify-windows/issues
DefaultDirName={localappdata}\MD3Notify
DefaultGroupName=MD3 Notify (Rust)
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputBaseFilename=MD3Notify-Rust-Setup-v{#MyAppVersion}
SetupIconFile=app_icon.ico
UninstallDisplayIcon={app}\app_icon.ico
UninstallDisplayName=MD3 Notify (Rust)
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=yes

[Languages]
Name: "chinesesimplified"; MessagesFile: "compiler:Languages\ChineseSimplified.isl"

[Files]
Source: "dist\md3-notify.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "app_icon.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "app_icon_hidden.ico"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "pixel_warm_soft.wav"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "md3_config.example.json"; DestDir: "{app}"; Flags: ignoreversion
Source: "LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "README.rust.md"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist

[Icons]
; 开始菜单快捷方式
Name: "{autoprograms}\MD3 Notify (Rust)"; Filename: "{app}\md3-notify.exe"; WorkingDir: "{app}"; IconFilename: "{app}\app_icon.ico"
; 零黑框「发送到手机」：资源管理器右键 → 发送到 → 发送到手机
; Windows SendTo 会把所选文件路径追加到 --send 之后，即 md3-notify.exe --send <file>...
Name: "{userappdata}\Microsoft\Windows\SendTo\发送到手机"; Filename: "{app}\md3-notify.exe"; Parameters: "--send"; WorkingDir: "{app}"; IconFilename: "{app}\app_icon.ico"; Comment: "通过 KDE Connect 发送到手机"

[Run]
Filename: "{app}\md3-notify.exe"; Description: "启动 MD3 Notify (Rust)"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "taskkill.exe"; Parameters: "/F /IM md3-notify.exe"; Flags: runhidden waituntilterminated; RunOnceId: "StopMD3NotifyRust"
Filename: "taskkill.exe"; Parameters: "/F /IM scrcpy.exe"; Flags: runhidden waituntilterminated; RunOnceId: "StopScrcpyOnUninstall"
Filename: "taskkill.exe"; Parameters: "/F /IM adb.exe"; Flags: runhidden waituntilterminated; RunOnceId: "StopAdbOnUninstall"

[UninstallDelete]
Type: files; Name: "{userappdata}\Microsoft\Windows\SendTo\发送到手机.lnk"

[Code]
procedure StopRunningInstance();
var
  ResultCode: Integer;
begin
  // 升级前结束正在运行的进程，避免 exe / DLL 被占用导致覆盖失败
  Exec('taskkill.exe', '/F /IM md3-notify.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Exec('taskkill.exe', '/F /IM scrcpy.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Exec('taskkill.exe', '/F /IM adb.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  StopRunningInstance();
  Result := '';
end;
