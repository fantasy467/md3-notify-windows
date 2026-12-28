; MD3 Notify for Windows (Rust 专用) - Inno Setup 6 Installer Script
; MD3 Notify 原生版独立安装脚本。
; 两个发行版本共用同一 AppId / 安装目录，可覆盖升级或互相切换：
;   Full 完整版：额外集成最新 scrcpy（{app}\scrcpy\scrcpy.exe）、Syncthing（{app}\syncthing.exe），并附带 KDE Connect 官方离线安装包（安装时可选安装）
;   Slim 精简版：不集成第三方二进制，程序自动查找本机已有 scrcpy / Syncthing
; 构建前请先执行 cargo build --release，并将以下产物放到 dist\：
;   dist\md3-notify.exe（CI Artifact md3-notify-rust-windows-x64 解压结构相同）
; 完整版构建前还需准备：
;   scrcpy\*（含 scrcpy.exe / scrcpy-server / DLL）
;   syncthing\syncthing.exe、syncthing\LICENSE.txt（AUTHORS.txt 可选）
;   kdeconnect\kdeconnect-setup.exe（KDE Connect 官方 Windows 离线安装包）
; 其他资源（图标 / 默认提示音）从仓库根目录读取。
#ifndef MyAppVersion
  #define MyAppVersion "2.8.0"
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

#if IncludeBundledTools == 1
[Tasks]
; 默认勾选；若本机已存在 KDE Connect（含商店版），[Files]/[Run] 的 Check 会自动跳过，避免重复安装/冲突
Name: "kdeconnect"; Description: "安装 KDE Connect（手机通知、文件互传与共享剪贴板联动；约 600 MB 为磁盘占用，后台常驻仅 3 个小进程、内存占用很低；已安装时自动跳过）"; GroupDescription: "完整版附加组件："
#endif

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
Source: "kdeconnect\kdeconnect-setup.exe"; DestDir: "{tmp}"; Flags: deleteafterinstall skipifsourcedoesntexist; Tasks: kdeconnect; Check: ShouldInstallKdeConnect
#endif

[Icons]
; 开始菜单快捷方式
Name: "{autoprograms}\MD3 Notify (Rust)"; Filename: "{app}\md3-notify.exe"; WorkingDir: "{app}"; IconFilename: "{app}\app_icon.ico"
; 零黑框「发送到手机」：资源管理器右键 → 发送到 → 发送到手机
; Windows SendTo 会把所选文件路径追加到 --send 之后，即 md3-notify.exe --send <file>...
Name: "{userappdata}\Microsoft\Windows\SendTo\发送到手机"; Filename: "{app}\md3-notify.exe"; Parameters: "--send"; WorkingDir: "{app}"; IconFilename: "{app}\app_icon.ico"; Comment: "通过 KDE Connect 发送到手机"

[Run]
#if IncludeBundledTools == 1
; 官方 NSIS 安装包：/S 静默 + /CurrentUser 当前用户安装（默认路径 %LOCALAPPDATA%\Programs\KDE Connect，免管理员）
Filename: "{tmp}\kdeconnect-setup.exe"; Parameters: "/S /CurrentUser"; StatusMsg: "正在安装 KDE Connect（手机通知与文件互传联动）…"; Flags: waituntilterminated runhidden; Tasks: kdeconnect; Check: ShouldInstallKdeConnect
#endif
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
function KdeConnectAlreadyInstalled(): Boolean;
begin
  Result :=
    FileExists(ExpandConstant('{localappdata}\Programs\KDE Connect\bin\kdeconnect-cli.exe')) or
    FileExists(ExpandConstant('{localappdata}\Programs\KDE Connect\kdeconnect-cli.exe')) or
    FileExists(ExpandConstant('{localappdata}\Programs\KDE\KDE Connect\bin\kdeconnect-cli.exe')) or
    FileExists(ExpandConstant('{localappdata}\Microsoft\WindowsApps\kdeconnect-cli.exe')) or
    FileExists(ExpandConstant('{pf}\KDE Connect\bin\kdeconnect-cli.exe')) or
    FileExists(ExpandConstant('{pf32}\KDE Connect\bin\kdeconnect-cli.exe'));
end;

function ShouldInstallKdeConnect(): Boolean;
begin
  Result := not KdeConnectAlreadyInstalled();
end;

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
