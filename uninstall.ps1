$startupLnk = Join-Path ([Environment]::GetFolderPath('Startup')) 'clip_notify.lnk'
$sendToBat  = Join-Path $env:APPDATA 'Microsoft\Windows\SendTo\发送到手机.bat'

if (Test-Path -LiteralPath $startupLnk) { Remove-Item -LiteralPath $startupLnk -Force; Write-Host "已移除开机自启：$startupLnk" }
if (Test-Path -LiteralPath $sendToBat)  { Remove-Item -LiteralPath $sendToBat  -Force; Write-Host "已移除右键菜单：$sendToBat" }
Write-Host "卸载完成（如脚本仍在运行，请在右下角托盘右键退出）。" -ForegroundColor Cyan
