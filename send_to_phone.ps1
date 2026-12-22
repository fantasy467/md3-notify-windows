param(
    [Parameter(ValueFromRemainingArguments = $true)]
    [string[]]$Files
)

$ErrorActionPreference = 'Stop'

# ===== 统一配置（优先读取同目录下的 md3_config.json）=====
$DeviceId      = ''
$DeviceLabel   = 'My Phone'
$CardPosition  = 'BottomRight'
$TopOffsetPx   = 42
$EdgeOffsetPx  = 6
$CornerRadius  = 20
$SuccessHoldMs = 2600

$cfgFile = Join-Path $PSScriptRoot 'md3_config.json'
if (Test-Path -LiteralPath $cfgFile) {
    try {
        $cfg = Get-Content -LiteralPath $cfgFile -Raw -Encoding UTF8 | ConvertFrom-Json
        if ($cfg.DeviceId)               { $DeviceId      = [string]$cfg.DeviceId }
        if ($cfg.DeviceLabel)            { $DeviceLabel   = [string]$cfg.DeviceLabel }
        if ($cfg.CardPosition)           { $CardPosition  = [string]$cfg.CardPosition }
        if ($null -ne $cfg.TopOffsetPx)  { $TopOffsetPx   = [int]$cfg.TopOffsetPx }
        if ($null -ne $cfg.EdgeOffsetPx) { $EdgeOffsetPx  = [int]$cfg.EdgeOffsetPx }
        if ($null -ne $cfg.CornerRadius) { $CornerRadius  = [int]$cfg.CornerRadius }
        if ($null -ne $cfg.SendSuccessMs){ $SuccessHoldMs = [int]$cfg.SendSuccessMs }
    } catch {}
}

# 统一 MD3 主题、色板、Per-Monitor V2 DPI、多屏工作区与动效库
Add-Type -AssemblyName PresentationFramework
Add-Type -AssemblyName PresentationCore
Add-Type -AssemblyName WindowsBase
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing

. (Join-Path $PSScriptRoot 'md3_theme.ps1')
Enable-Md3PerMonitorDpi
$t = Update-Md3Theme
$Md3FontFamily = Get-Md3FontFamilyString
$md3ResXml = Get-Md3ResourcesXml

function Format-FileSize([long]$bytes) {
    if ($bytes -ge 1GB) { return ('{0:N2} GB' -f ($bytes / 1GB)) }
    if ($bytes -ge 1MB) { return ('{0:N1} MB' -f ($bytes / 1MB)) }
    if ($bytes -ge 1KB) { return ('{0:N0} KB' -f ($bytes / 1KB)) }
    return "$bytes B"
}

function Invoke-Cli([string[]]$cliArgs) {
    $pinfo = New-Object System.Diagnostics.ProcessStartInfo
    $pinfo.FileName = 'kdeconnect-cli'
    $pinfo.Arguments = ($cliArgs | ForEach-Object {
        if ($_ -match '[\s"]') { '"' + ($_ -replace '"', '\"') + '"' } else { $_ }
    }) -join ' '
    $pinfo.RedirectStandardOutput = $true
    $pinfo.RedirectStandardError  = $true
    $pinfo.UseShellExecute = $false
    $pinfo.CreateNoWindow  = $true
    $pinfo.StandardOutputEncoding = [System.Text.Encoding]::UTF8
    $pinfo.StandardErrorEncoding  = [System.Text.Encoding]::UTF8

    $proc = New-Object System.Diagnostics.Process
    $proc.StartInfo = $pinfo
    [void]$proc.Start()
    $stdout = $proc.StandardOutput.ReadToEnd()
    $stderr = $proc.StandardError.ReadToEnd()
    $proc.WaitForExit()
    return [pscustomobject]@{
        ExitCode = $proc.ExitCode
        StdOut   = ($stdout | Out-String).Trim()
        StdErr   = ($stderr | Out-String).Trim()
    }
}

$validFiles = @()
$missingFiles = @()
if ($Files) {
    foreach ($f in $Files) {
        if ([string]::IsNullOrWhiteSpace($f)) { continue }
        $clean = $f.Trim('"')
        if (Test-Path -LiteralPath $clean -PathType Leaf) {
            $item = Get-Item -LiteralPath $clean
            $validFiles += $item
        } else {
            $missingFiles += $clean
        }
    }
}

[xml]$xaml = @"
<Window xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
        xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
        WindowStyle="None"
        AllowsTransparency="True"
        Background="Transparent"
        Topmost="True"
        ShowInTaskbar="False"
        SizeToContent="WidthAndHeight"
        ResizeMode="NoResize"
        FontFamily="$Md3FontFamily"
        TextOptions.TextFormattingMode="Ideal"
        TextOptions.TextRenderingMode="ClearType"
        UseLayoutRounding="True"
        SnapsToDevicePixels="True"
        Opacity="0">
    <Window.Resources>
$md3ResXml
    </Window.Resources>
    <Border x:Name="CardBorder"
            Margin="16"
            Background="$($t.surfaceContainerLowest)"
            BorderBrush="$($t.outlineVariant)"
            BorderThickness="1"
            CornerRadius="$($script:Md3Shape.Card)"
            Width="430"
            Padding="18,16,18,16">
        <Border.RenderTransform>
            <TranslateTransform x:Name="SlideTransform" X="0" Y="0"/>
        </Border.RenderTransform>
        <Border.Effect>
            <DropShadowEffect Color="$($t.shadowColor)" BlurRadius="20" ShadowDepth="4" Opacity="$($t.shadowOpacity)"/>
        </Border.Effect>
        <StackPanel>
            <Grid>
                <Grid.ColumnDefinitions>
                    <ColumnDefinition Width="Auto"/>
                    <ColumnDefinition Width="*"/>
                    <ColumnDefinition Width="Auto"/>
                </Grid.ColumnDefinitions>

                <Border x:Name="Badge"
                        Width="40" Height="40"
                        CornerRadius="20"
                        Background="$($t.primaryContainer)"
                        VerticalAlignment="Top"
                        Margin="0,0,12,0"/>

                <StackPanel Grid.Column="1" VerticalAlignment="Center">
                    <TextBlock x:Name="TitleText"
                               Text="正在发送到 My Phone"
                               FontSize="$($script:Md3Type.TitleSmall)"
                               FontWeight="SemiBold"
                               Foreground="$($t.onSurface)"
                               TextTrimming="CharacterEllipsis"/>
                    <TextBlock x:Name="SubText"
                               Text="正在检测设备连接状态..."
                               FontSize="$($script:Md3Type.BodyMedium)"
                               Foreground="$($t.onSurfaceVariant)"
                               Margin="0,3,0,0"
                               TextWrapping="Wrap"
                               MaxHeight="96"/>
                </StackPanel>

                <Button x:Name="CloseBtn"
                        Style="{StaticResource Md3ActionBtn}"
                        Grid.Column="2"
                        Content="✕"
                        FontSize="$($script:Md3Type.LabelMedium)"
                        Padding="0"
                        Width="28" Height="28"
                        Margin="8,0,0,0"
                        VerticalAlignment="Top"
                        Background="Transparent"
                        Foreground="$($t.onSurfaceVariant)"/>
            </Grid>

            <ProgressBar x:Name="Bar"
                         Height="4"
                         Margin="0,14,0,0"
                         Minimum="0"
                         Maximum="100"
                         IsIndeterminate="True"
                         Foreground="$($t.primary)"
                         Background="$($t.surfaceContainerHighest)"
                         BorderThickness="0"/>

            <TextBlock x:Name="FootText"
                       Text="提示：KDE Connect 命令行不返回字节百分比，大文件进度请看手机通知栏"
                       FontSize="$($script:Md3Type.LabelSmall)"
                       Foreground="$($t.outline)"
                       Margin="0,8,0,0"
                       TextWrapping="Wrap"/>
        </StackPanel>
    </Border>
</Window>
"@

$reader = New-Object System.Xml.XmlNodeReader $xaml
$win = [Windows.Markup.XamlReader]::Load($reader)

$badge     = $win.FindName('Badge')
$badge.Child = (New-Md3IconElement -Name 'upload' -Size 20 -ColorRole 'onPrimaryContainer')
$slide     = $win.FindName('SlideTransform')
$titleText = $win.FindName('TitleText')
$subText   = $win.FindName('SubText')
$bar       = $win.FindName('Bar')
$footText  = $win.FindName('FootText')
$closeBtn  = $win.FindName('CloseBtn')
$card      = $win.FindName('CardBorder')

$script:isHover = $false
$script:closeTimer = $null

$card.Add_MouseEnter({
    $script:isHover = $true
    if ($script:closeTimer) { $script:closeTimer.Stop() }
})
$card.Add_MouseLeave({
    $script:isHover = $false
    if ($script:canAutoClose -and $script:closeTimer) { $script:closeTimer.Start() }
})
$script:isClosing = $false
function Close-CardSmooth {
    if ($script:isClosing) { return }
    $script:isClosing = $true
    if ($script:closeTimer) { $script:closeTimer.Stop() }
    $endY = if ($CardPosition -eq 'BottomRight') { 16.0 } else { -16.0 }
    Invoke-Md3CardExit -Window $win -SlideTransform $slide -EndOffsetY $endY -OnCompleted { $win.Close() }
}

$closeBtn.Add_Click({
    Close-CardSmooth
})

$script:canAutoClose = $false

function Position-TopCenter {
    $win.UpdateLayout()
    $w = if ($win.ActualWidth -gt 0) { $win.ActualWidth } else { 462 }
    $h = if ($win.ActualHeight -gt 0) { $win.ActualHeight } else { 150 }
    $wa = Get-Md3ActiveWorkArea
    switch ($CardPosition) {
        'TopCenter' {
            $win.Left = [Math]::Round($wa.Left + ($wa.Width - $w) / 2)
            $win.Top  = $wa.Top + $TopOffsetPx
        }
        'TopRight' {
            $win.Left = $wa.Right - $w + $EdgeOffsetPx
            $win.Top  = $wa.Top + $TopOffsetPx
        }
        default {
            $win.Left = $wa.Right - $w + $EdgeOffsetPx
            $win.Top  = $wa.Bottom - $h + $EdgeOffsetPx
        }
    }
}

function Pump-UI {
    [System.Windows.Threading.Dispatcher]::CurrentDispatcher.Invoke(
        [Action]{},
        [System.Windows.Threading.DispatcherPriority]::Background
    )
}

function Set-Tone([string]$mode) {
    switch ($mode) {
        'ok' {
            $badge.Background = Get-Md3Brush 'successContainer'
            $badge.Child = (New-Md3IconElement -Name 'check_circle' -Size 20 -ColorRole 'onSuccessContainer')
            $bar.Foreground = Get-Md3Brush 'success'
            $bar.IsIndeterminate = $false
            $bar.Value = 100
        }
        'err' {
            $badge.Background = Get-Md3Brush 'errorContainer'
            $badge.Child = (New-Md3IconElement -Name 'error' -Size 20 -ColorRole 'onErrorContainer')
            $bar.Foreground = Get-Md3Brush 'error'
            $bar.IsIndeterminate = $false
            $bar.Value = 100
        }
        default {
            $badge.Background = Get-Md3Brush 'primaryContainer'
            $badge.Child = (New-Md3IconElement -Name 'upload' -Size 20 -ColorRole 'onPrimaryContainer')
            $bar.Foreground = Get-Md3Brush 'primary'
            $bar.IsIndeterminate = $true
        }
    }
}

function Show-DevicePicker {
    param([array]$Devices)
    $selected = $null
    $remember = $false

    [xml]$px = @"
<Window xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
        xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
        Title="选择接收设备"
        Width="390"
        SizeToContent="Height"
        WindowStyle="None"
        AllowsTransparency="True"
        Background="Transparent"
        Topmost="True"
        WindowStartupLocation="CenterScreen"
        FontFamily="$Md3FontFamily"
        TextOptions.TextFormattingMode="Ideal"
        TextOptions.TextRenderingMode="ClearType"
        UseLayoutRounding="True">
    <Window.Resources>
$md3ResXml
    </Window.Resources>
    <Border Margin="16"
            Background="$($t.surfaceContainerHigh)"
            BorderBrush="$($t.outlineVariant)"
            BorderThickness="1"
            CornerRadius="$($script:Md3Shape.Dialog)"
            Padding="20,18,20,18">
        <Border.Effect>
            <DropShadowEffect Color="$($t.shadowColor)" BlurRadius="24" ShadowDepth="6" Opacity="$($t.shadowOpacity)"/>
        </Border.Effect>
        <StackPanel>
            <DockPanel Margin="0,0,0,12">
                <Button Name="PickerCloseBtn"
                        Style="{StaticResource Md3ActionBtn}"
                        DockPanel.Dock="Right"
                        Content="✕"
                        FontSize="$($script:Md3Type.LabelMedium)"
                        Padding="0"
                        Width="28" Height="28"
                        Background="Transparent"
                        Foreground="$($t.onSurfaceVariant)"/>
                <TextBlock Text="选择接收文件的手机"
                           FontSize="$($script:Md3Type.TitleMedium)"
                           FontWeight="SemiBold"
                           Foreground="$($t.onSurface)"
                           VerticalAlignment="Center"/>
            </DockPanel>

            <StackPanel Name="DeviceListPanel"/>

            <CheckBox Name="RememberBox"
                      Content="设为默认设备（下次直接发送）"
                      FontSize="$($script:Md3Type.BodySmall)"
                      Foreground="$($t.onSurfaceVariant)"
                      Margin="2,10,0,0"/>
        </StackPanel>
    </Border>
</Window>
"@

    $pr = New-Object System.Xml.XmlNodeReader $px
    $pw = [Windows.Markup.XamlReader]::Load($pr)
    $listPanel = $pw.FindName('DeviceListPanel')
    $rememberBox = $pw.FindName('RememberBox')
    $bc = New-Object System.Windows.Media.BrushConverter

    $pw.FindName('PickerCloseBtn').Add_Click({ $pw.Close() }.GetNewClosure())

    foreach ($dev in $Devices) {
        $btn = New-Object System.Windows.Controls.Button
        $btn.Style = $pw.FindResource('Md3Chip')
        $btn.Tag = $dev
        $btn.Margin = New-Object System.Windows.Thickness(0, 0, 0, 8)
        $btn.Padding = New-Object System.Windows.Thickness(14, 10, 14, 10)
        $btn.HorizontalContentAlignment = [System.Windows.HorizontalAlignment]::Left
        $btn.Background = Get-Md3Brush 'surfaceContainerLowest'
        $btn.BorderBrush = Get-Md3Brush 'outlineVariant'
        $btn.Foreground = Get-Md3Brush 'onSurface'

        $sp = New-Object System.Windows.Controls.StackPanel
        $nm = New-Object System.Windows.Controls.TextBlock
        $nm.Text = $dev.Name
        $nm.FontSize = $script:Md3Type.TitleSmall
        $nm.FontWeight = [System.Windows.FontWeights]::SemiBold
        $nm.Foreground = Get-Md3Brush 'primary'
        [void]$sp.Children.Add($nm)

        $idTxt = New-Object System.Windows.Controls.TextBlock
        $shortId = if ($dev.Id.Length -gt 12) { $dev.Id.Substring(0, 12) + '...' } else { $dev.Id }
        $idTxt.Text = "ID: $shortId"
        $idTxt.FontSize = $script:Md3Type.LabelSmall
        [System.Windows.Documents.Typography]::SetNumeralAlignment($idTxt, [System.Windows.FontNumeralAlignment]::Tabular)
        $idTxt.Foreground = Get-Md3Brush 'onSurfaceVariant'
        $idTxt.Margin = New-Object System.Windows.Thickness(0, 2, 0, 0)
        [void]$sp.Children.Add($idTxt)

        $btn.Content = $sp
        $btn.Add_Click({
            param($sender, $e)
            $script:_pickedDevice = $sender.Tag
            $script:_rememberPicked = [bool]$rememberBox.IsChecked
            $pw.Close()
        }.GetNewClosure())
        [void]$listPanel.Children.Add($btn)
    }

    $script:_pickedDevice = $null
    $script:_rememberPicked = $false
    [void]$pw.ShowDialog()
    return [pscustomobject]@{
        Device   = $script:_pickedDevice
        Remember = $script:_rememberPicked
    }
}

$win.Add_SourceInitialized({
    Position-TopCenter
    $startY = if ($CardPosition -eq 'BottomRight') { 20.0 } else { -20.0 }
    Invoke-Md3CardEnter -Window $win -SlideTransform $slide -StartOffsetY $startY
})

$win.Add_ContentRendered({
    Position-TopCenter
    Pump-UI

    if ($validFiles.Count -eq 0) {
        Set-Tone 'err'
        $titleText.Text = '没有可发送的文件'
        if ($missingFiles.Count -gt 0) {
            $subText.Text = "找不到文件：`n$($missingFiles[0])"
        } else {
            $subText.Text = '只支持发送单个或多个文件，不支持直接发送文件夹。'
        }
        $footText.Text = '点击右上角 ✕ 关闭'
        Position-TopCenter
        return
    }

    # 1) 检测设备列表；如果未填 DeviceId，则自动识别当前在线设备
    $check = Invoke-Cli @('--list-available')
    if ($check.ExitCode -ne 0) {
        Set-Tone 'err'
        $titleText.Text = '未检测到 KDE Connect'
        $subText.Text = if ($check.StdErr) { $check.StdErr } else { '请确认已安装并启动 Windows 版 KDE Connect，且已与手机配对。' }
        $footText.Text = '点击右上角 ✕ 关闭'
        Position-TopCenter
        return
    }

    $discovered = @()
    foreach ($line in ($check.StdOut -split "`r?`n")) {
        if ($line -match '^\s*-\s+(.+?):\s+([0-9a-fA-F]{16,})\b') {
            $discovered += [pscustomobject]@{
                Name = $matches[1].Trim()
                Id   = $matches[2].Trim()
            }
        }
    }

    function Save-DefaultDevice([string]$devId, [string]$devName) {
        try {
            if (Test-Path -LiteralPath $cfgFile) {
                $c = Get-Content -LiteralPath $cfgFile -Raw -Encoding UTF8 | ConvertFrom-Json
                $c.DeviceId = $devId
                $c.DeviceLabel = $devName
                [System.IO.File]::WriteAllText($cfgFile, ($c | ConvertTo-Json -Depth 4), (New-Object System.Text.UTF8Encoding($false)))
            }
        } catch {}
    }

    if ([string]::IsNullOrWhiteSpace($DeviceId)) {
        if ($discovered.Count -eq 1) {
            $DeviceId = $discovered[0].Id
            $DeviceLabel = $discovered[0].Name
            Save-DefaultDevice $DeviceId $DeviceLabel
        } elseif ($discovered.Count -ge 2) {
            $pickRes = Show-DevicePicker -Devices $discovered
            if (-not $pickRes.Device) {
                $win.Close()
                return
            }
            $DeviceId = $pickRes.Device.Id
            $DeviceLabel = $pickRes.Device.Name
            if ($pickRes.Remember) {
                Save-DefaultDevice $DeviceId $DeviceLabel
            }
        } else {
            Set-Tone 'err'
            $titleText.Text = '没有发现已配对且在线的手机'
            $subText.Text = '请确认手机与电脑在同一局域网、手机 KDE Connect 正在运行且已完成配对。'
            $footText.Text = '下次手机上线后会自动识别 · 点击右上角 ✕ 关闭'
            Position-TopCenter
            return
        }
    }

    $online = ($check.StdOut -match [regex]::Escape($DeviceId))
    if (-not $online -and $discovered.Count -eq 1) {
        $DeviceId = $discovered[0].Id
        $DeviceLabel = $discovered[0].Name
        $online = $true
        Save-DefaultDevice $DeviceId $DeviceLabel
    } elseif (-not $online -and $discovered.Count -ge 2) {
        $pickRes = Show-DevicePicker -Devices $discovered
        if (-not $pickRes.Device) {
            $win.Close()
            return
        }
        $DeviceId = $pickRes.Device.Id
        $DeviceLabel = $pickRes.Device.Name
        $online = $true
        if ($pickRes.Remember) {
            Save-DefaultDevice $DeviceId $DeviceLabel
        }
    }
    if (-not $online) {
        Set-Tone 'err'
        $titleText.Text = "$DeviceLabel 当前未在线"
        $detail = if ($check.StdErr) { $check.StdErr } else { '请确认手机和电脑在同一局域网，且手机 KDE Connect 正在运行。' }
        $subText.Text = $detail
        $footText.Text = '本次发送未启动 · 点击右上角 ✕ 关闭'
        Position-TopCenter
        return
    }

    # 2) 逐个提交发送
    $total = $validFiles.Count
    $totalBytes = ($validFiles | Measure-Object -Property Length -Sum).Sum
    $failed = @()

    for ($i = 0; $i -lt $total; $i++) {
        $f = $validFiles[$i]
        $sizeStr = Format-FileSize $f.Length
        $idxLabel = if ($total -gt 1) { "[$($i + 1)/$total] " } else { '' }
        Set-Tone 'info'
        $titleText.Text = "正在发送到 $DeviceLabel"
        $subText.Text = "$idxLabel$($f.Name)（$sizeStr）"
        Position-TopCenter
        Pump-UI

        $res = Invoke-Cli @('-d', $DeviceId, '--share', $f.FullName)
        if ($res.ExitCode -ne 0) {
            $reason = if ($res.StdErr) { $res.StdErr } elseif ($res.StdOut) { $res.StdOut } else { "退出码 $($res.ExitCode)" }
            $failed += "$($f.Name)：$reason"
        }
    }

    if ($failed.Count -eq 0 -and $missingFiles.Count -eq 0) {
        Set-Tone 'ok'
        $totalStr = Format-FileSize $totalBytes
        if ($total -eq 1) {
            $titleText.Text = "已提交到 $DeviceLabel"
            $subText.Text = "$($validFiles[0].Name)（$totalStr）"
        } else {
            $titleText.Text = "已提交 $total 个文件到 $DeviceLabel"
            $subText.Text = "总大小 $totalStr"
        }
        $footText.Text = '请在手机通知栏确认接收进度，文件默认保存至 Download（悬停可保持显示）'
        $script:canAutoClose = $true
        $script:closeTimer = New-Object System.Windows.Threading.DispatcherTimer
        $script:closeTimer.Interval = [TimeSpan]::FromMilliseconds($SuccessHoldMs)
        $script:closeTimer.Add_Tick({
            $script:closeTimer.Stop()
            if (-not $script:isHover) { Close-CardSmooth }
        })
        if (-not $script:isHover) { $script:closeTimer.Start() }
    } else {
        Set-Tone 'err'
        $okCount = $total - $failed.Count
        $titleText.Text = "发送存在失败（成功 $okCount / 失败 $($failed.Count + $missingFiles.Count)）"
        $lines = @()
        if ($failed.Count -gt 0) { $lines += $failed }
        if ($missingFiles.Count -gt 0) { $lines += ($missingFiles | ForEach-Object { "跳过非文件/不存在：$_" }) }
        $subText.Text = ($lines | Select-Object -First 4) -join "`n"
        $footText.Text = '点击右上角 ✕ 关闭'
    }
    Position-TopCenter
})

[void]$win.ShowDialog()
