$ErrorActionPreference = 'Stop'
$baseDir = $PSScriptRoot
$cfgPath = Join-Path $baseDir 'md3_config.json'
$examplePath = Join-Path $baseDir 'md3_config.example.json'

if (-not (Test-Path -LiteralPath $cfgPath) -and (Test-Path -LiteralPath $examplePath)) {
    Copy-Item -LiteralPath $examplePath -Destination $cfgPath
    Write-Host "[1/5] 已创建 md3_config.json" -ForegroundColor Green
} else {
    Write-Host "[1/5] 保留现有 md3_config.json" -ForegroundColor Yellow
}

# 自动探测 KDE Connect 在线设备并写入 DeviceId（无需手动填写）
try {
    $cfg = Get-Content -LiteralPath $cfgPath -Raw -Encoding UTF8 | ConvertFrom-Json
    if ([string]::IsNullOrWhiteSpace($cfg.DeviceId)) {
        $cli = Get-Command 'kdeconnect-cli' -ErrorAction SilentlyContinue
        if ($cli) {
            $out = & $cli.Source --list-available 2>$null
            $found = $null
            foreach ($line in @($out)) {
                if ($line -match '^\s*-\s+(.+?):\s+([0-9a-fA-F]{16,})\b') {
                    $found = [pscustomobject]@{ Name = $matches[1].Trim(); Id = $matches[2].Trim() }
                    break
                }
            }
            if ($found) {
                $cfg.DeviceId = $found.Id
                $cfg.DeviceLabel = $found.Name
                [System.IO.File]::WriteAllText($cfgPath, ($cfg | ConvertTo-Json -Depth 4), (New-Object System.Text.UTF8Encoding($false)))
                Write-Host "[2/5] 已自动识别手机：$($found.Name)（$($found.Id)）" -ForegroundColor Green
            } else {
                Write-Host "[2/5] 暂未检测到在线手机（首次右键发送时会自动识别）" -ForegroundColor Yellow
            }
        } else {
            Write-Host "[2/5] 未检测到 kdeconnect-cli（剪贴板卡片可独立使用，装好 KDE Connect 后右键发送会自动识别）" -ForegroundColor Yellow
        }
    } else {
        Write-Host "[2/5] 已存在 DeviceId 配置：$($cfg.DeviceLabel)" -ForegroundColor Green
    }
} catch {
    Write-Host "[2/5] 跳过设备自动探测（首次右键发送时会自动识别）" -ForegroundColor Yellow
}

# 生成无黑框 VBS 启动器（ANSI 编码兼容中文路径）
$vbsPath = Join-Path $baseDir 'run_hidden.vbs'
$clipPath = Join-Path $baseDir 'clip_notify.ps1'
$vbsContent = 'CreateObject("WScript.Shell").Run "powershell.exe -NoProfile -ExecutionPolicy Bypass -File ""' + $clipPath + '""", 0, False'
[System.IO.File]::WriteAllText($vbsPath, $vbsContent, [System.Text.Encoding]::Default)
Write-Host "[3/5] 已生成静默启动器 run_hidden.vbs" -ForegroundColor Green

# 创建开机自启快捷方式
$startupDir = [Environment]::GetFolderPath('Startup')
$lnkPath = Join-Path $startupDir 'clip_notify.lnk'
$shell = New-Object -ComObject WScript.Shell
$lnk = $shell.CreateShortcut($lnkPath)
$lnk.TargetPath = 'wscript.exe'
$lnk.Arguments = '"' + $vbsPath + '"'
$lnk.WorkingDirectory = $baseDir
$lnk.Save()
Write-Host "[4/5] 已添加到开机自启：$lnkPath" -ForegroundColor Green

# 创建右键「发送到 -> 发送到手机」
$sendToDir = Join-Path $env:APPDATA 'Microsoft\Windows\SendTo'
$sendPs1 = Join-Path $baseDir 'send_to_phone.ps1'
$batPath = Join-Path $sendToDir '发送到手机.bat'
$batContent = "@echo off`r`nchcp 65001 >nul`r`nstart `"`" powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File `"$sendPs1`" %*`r`n"
[System.IO.File]::WriteAllText($batPath, $batContent, (New-Object System.Text.UTF8Encoding($false)))
Write-Host "[5/5] 已添加到右键菜单：$batPath" -ForegroundColor Green

Start-Process wscript.exe -ArgumentList ('"' + $vbsPath + '"')
Write-Host "`n完成！MD3 通知卡片已在后台启动，可在右下角系统托盘看到图标。" -ForegroundColor Cyan
