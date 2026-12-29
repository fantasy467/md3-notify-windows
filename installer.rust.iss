; MD3 Notify for Windows (Rust 专用) - Inno Setup 6 Installer Script
; MD3 Notify 原生版独立安装脚本。
; 两个发行版本共用同一 AppId / 安装目录，可覆盖升级或互相切换：
;   Full 完整版：额外集成最新 scrcpy（{app}\scrcpy\scrcpy.exe）与 Syncthing（{app}\syncthing.exe）
;   Slim 精简版：不集成第三方二进制，程序自动查找本机已有 scrcpy / Syncthing
; 构建前请先执行 cargo build --release，并将以下产物放到 dist\：
;   dist\md3-notify.exe（CI Artifact md3-notify-rust-windows-x64 解压结构相同）
; 完整版构建前还需准备：
;   scrcpy\*（含 scrcpy.exe / scrcpy-server / DLL）
;   syncthing\syncthing.exe、syncthing\LICENSE.txt（AUTHORS.txt 可选）
; 其他资源（图标 / 默认提示音）从仓库根目录读取。
#ifndef MyAppVersion
  #define MyAppVersion "2.12.0"
#endif
#ifndef MyAppEdition
  #define MyAppEdition "Full"
#endif
; 精简版构建时传入 /DBuildSlim（例如 /DMyAppEdition=Slim /DBuildSlim=1）；默认无标志为完整版。
#ifdef BuildSlim
  #define IncludeBundledTools 0
#else
  #define IncludeBundledTools 1
#endif
#if IncludeBundledTools
  #define MyAppEditionDisplay "完整版"
#else
  #define MyAppEditionDisplay "精简版"
#endif

[Setup]
AppId={{C7D4E6A1-3F2B-4B8E-9E27-6E5D1A8C4F52}
AppName=MD3 Notify (Rust)
AppVersion={#MyAppVersion}
AppVerName=MD3 Notify (Rust) {#MyAppVersion} {#MyAppEditionDisplay}
AppPublisher=fantasy467
AppPublisherURL=https://github.com/fantasy467/md3-notify-windows
AppSupportURL=https://github.com/fantasy467/md3-notify-windows/issues
DefaultDirName={localappdata}\MD3Notify
DefaultGroupName=MD3 Notify (Rust)
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputBaseFilename=MD3Notify-Rust-{#MyAppEdition}-Setup-v{#MyAppVersion}
SetupIconFile=app_icon.ico
UninstallDisplayIcon={app}\app_icon.ico
UninstallDisplayName=MD3 Notify (Rust) {#MyAppEditionDisplay}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=yes

[Languages]
Name: "chinesesimplified"; MessagesFile: "compiler:Languages\ChineseSimplified.isl"

[InstallDelete]
; 精简版覆盖安装时清掉之前完整版放入的第三方工具，避免残留旧版二进制。
#if IncludeBundledTools == 0
Type: filesandordirs; Name: "{app}\scrcpy"
Type: files; Name: "{app}\syncthing.exe"
Type: files; Name: "{app}\licenses\Syncthing-LICENSE.txt"
Type: files; Name: "{app}\licenses\Syncthing-AUTHORS.txt"
#endif

[Files]
Source: "dist\md3-notify.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "app_icon.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "app_icon_hidden.ico"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "pixel_warm_soft.wav"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "md3_config.example.json"; DestDir: "{app}"; Flags: ignoreversion
Source: "LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "THIRD_PARTY_NOTICES.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "README.md"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "README.en.md"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
#if IncludeBundledTools
Source: "scrcpy\*"; DestDir: "{app}\scrcpy"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "syncthing\syncthing.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "syncthing\LICENSE.txt"; DestDir: "{app}\licenses"; DestName: "Syncthing-LICENSE.txt"; Flags: ignoreversion
Source: "syncthing\AUTHORS.txt"; DestDir: "{app}\licenses"; DestName: "Syncthing-AUTHORS.txt"; Flags: ignoreversion skipifsourcedoesntexist
#endif

[Icons]
; 开始菜单快捷方式
Name: "{autoprograms}\MD3 Notify (Rust)"; Filename: "{app}\md3-notify.exe"; WorkingDir: "{app}"; IconFilename: "{app}\app_icon.ico"
; 零黑框「发送到手机」：资源管理器右键 → 发送到 → 发送到手机
; Windows SendTo 会把所选文件路径追加到 --send 之后，即 md3-notify.exe --send <file>...
Name: "{userappdata}\Microsoft\Windows\SendTo\发送到手机"; Filename: "{app}\md3-notify.exe"; Parameters: "--send"; WorkingDir: "{app}"; IconFilename: "{app}\app_icon.ico"; Comment: "通过内置或外部 KDE Connect 发送到手机"

[Run]
Filename: "{app}\md3-notify.exe"; Description: "启动 MD3 Notify (Rust)"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "taskkill.exe"; Parameters: "/F /IM md3-notify.exe"; Flags: runhidden waituntilterminated; RunOnceId: "StopMD3NotifyRust"
Filename: "taskkill.exe"; Parameters: "/F /IM scrcpy.exe"; Flags: runhidden waituntilterminated; RunOnceId: "StopScrcpyOnUninstall"
Filename: "taskkill.exe"; Parameters: "/F /IM adb.exe"; Flags: runhidden waituntilterminated; RunOnceId: "StopAdbOnUninstall"
Filename: "taskkill.exe"; Parameters: "/F /IM syncthing.exe"; Flags: runhidden waituntilterminated; RunOnceId: "StopSyncthingOnUninstall"

[UninstallDelete]
Type: files; Name: "{userappdata}\Microsoft\Windows\SendTo\发送到手机.lnk"
Type: filesandordirs; Name: "{app}\scrcpy"
Type: filesandordirs; Name: "{app}\licenses"

[Code]
procedure StopRunningInstance();
var
  ResultCode: Integer;
begin
  // 升级前结束正在运行的进程，避免 exe / DLL 被占用导致覆盖失败
  Exec('taskkill.exe', '/F /IM md3-notify.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Exec('taskkill.exe', '/F /IM scrcpy.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Exec('taskkill.exe', '/F /IM adb.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Exec('taskkill.exe', '/F /IM syncthing.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  StopRunningInstance();
  Result := '';
end;
