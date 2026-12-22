# ===== 统一配置（优先读取同目录下的 md3_config.json）=====
$ClipDisplayMs = 1500
$NotifDisplayMs = 3000
$CardPosition = "BottomRight"
$TopOffsetPx = 42
$EdgeOffsetPx = 6
$CornerRadius = 20
$NotifSoundEnabled = $true
$ClipSoundEnabled = $false
$NotifSoundFile = ""
$WatchedApps       = @("KDE Connect", "AyuGram", "Telegram", "SyncTrayzor")
$TelegramExePath   = ""
$SyncTrayzorFolder = "E:\截图"
$PhoneScrcpyEnabled = $true
$ScrcpyExePath      = ""
$ScrcpyArgs         = ""
$MaxStackedToasts = 5
$ToastGapPx = 10
$ShadowMarginPx = 18

$cfgFile = Join-Path $PSScriptRoot "md3_config.json"
if (Test-Path -LiteralPath $cfgFile) {
    try {
        $cfg = Get-Content -LiteralPath $cfgFile -Raw -Encoding UTF8 | ConvertFrom-Json
        if ($null -ne $cfg.ClipDisplayMs)     { $ClipDisplayMs     = [int]$cfg.ClipDisplayMs }
        if ($null -ne $cfg.NotifDisplayMs)    { $NotifDisplayMs    = [int]$cfg.NotifDisplayMs }
        if ($cfg.CardPosition)                { $CardPosition      = [string]$cfg.CardPosition }
        if ($null -ne $cfg.TopOffsetPx)       { $TopOffsetPx       = [int]$cfg.TopOffsetPx }
        if ($null -ne $cfg.EdgeOffsetPx)      { $EdgeOffsetPx      = [int]$cfg.EdgeOffsetPx }
        if ($null -ne $cfg.CornerRadius)      { $CornerRadius      = [int]$cfg.CornerRadius }
        if ($null -ne $cfg.NotifSoundEnabled) { $NotifSoundEnabled = [bool]$cfg.NotifSoundEnabled }
        if ($null -ne $cfg.ClipSoundEnabled)  { $ClipSoundEnabled  = [bool]$cfg.ClipSoundEnabled }
        if ($null -ne $cfg.NotifSoundFile)    { $NotifSoundFile    = [string]$cfg.NotifSoundFile }
        if ($cfg.WatchedApps)                 { $WatchedApps       = @($cfg.WatchedApps | ForEach-Object { [string]$_ } | Where-Object { $_ }) }
        if ($null -ne $cfg.TelegramExePath)   { $TelegramExePath   = [string]$cfg.TelegramExePath }
        if ($null -ne $cfg.SyncTrayzorFolder)  { $SyncTrayzorFolder  = [string]$cfg.SyncTrayzorFolder }
        if ($null -ne $cfg.PhoneScrcpyEnabled) { $PhoneScrcpyEnabled = [bool]$cfg.PhoneScrcpyEnabled }
        if ($null -ne $cfg.ScrcpyExePath)      { $ScrcpyExePath      = [string]$cfg.ScrcpyExePath }
        if ($null -ne $cfg.ScrcpyArgs)         { $ScrcpyArgs         = [string]$cfg.ScrcpyArgs }
    } catch {}
}

# 启用高分屏清晰渲染（避免 Windows 缩放导致字体发糊）
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class NativeMethods {
    [DllImport("user32.dll")]
    public static extern bool SetProcessDPIAware();

    [DllImport("user32.dll", SetLastError = true)]
    public static extern int GetWindowLong(IntPtr hWnd, int nIndex);

    [DllImport("user32.dll")]
    public static extern int SetWindowLong(IntPtr hWnd, int nIndex, int dwNewLong);

    [DllImport("user32.dll")]
    public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);

    [DllImport("user32.dll")]
    public static extern bool SetForegroundWindow(IntPtr hWnd);
}
"@
Add-Type -AssemblyName PresentationFramework
Add-Type -AssemblyName PresentationCore
Add-Type -AssemblyName WindowsBase
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing

if (-not ("Md3HistoryCardVm" -as [type])) {
    Add-Type -ReferencedAssemblies @("PresentationCore", "PresentationFramework", "WindowsBase") -TypeDefinition @"
using System.Windows;
using System.Windows.Media;

public class Md3HistoryCardVm {
    public string GroupKey { get; set; }
    public string Title { get; set; }
    public string Body { get; set; }
    public string TimeText { get; set; }
    public string CopyText { get; set; }
    public Visibility TitleVisibility { get; set; }
    public Thickness BodyMargin { get; set; }
    public Brush DotBg { get; set; }
    public Brush IconFg { get; set; }
    public string IconGlyph { get; set; }
    public string IconPath { get; set; }
    public Visibility GlyphVisibility { get; set; }
    public Visibility PathVisibility { get; set; }
}
"@
}

. (Join-Path $PSScriptRoot "md3_theme.ps1")
Enable-Md3PerMonitorDpi

$brushConverter = $script:Md3BrushConverter
$ClipBg = Get-Md3Brush "primaryContainer"
$ClipFg = Get-Md3Brush "primary"
$NotifBg = Get-Md3Brush "tertiaryContainer"
$NotifFg = Get-Md3Brush "tertiary"
$Md3FontFamily = Get-Md3FontFamilyString

function Sync-Md3Brushes {
    [void](Update-Md3Theme)
    $script:ClipBg = Get-Md3Brush "primaryContainer"
    $script:ClipFg = Get-Md3Brush "primary"
    $script:NotifBg = Get-Md3Brush "tertiaryContainer"
    $script:NotifFg = Get-Md3Brush "tertiary"
    $script:Md3FontFamily = Get-Md3FontFamilyString
}

# MD3 Emphasized-like easing curves
$easeOut = New-Object System.Windows.Media.Animation.CubicEase
$easeOut.EasingMode = [System.Windows.Media.Animation.EasingMode]::EaseOut
$easeIn = New-Object System.Windows.Media.Animation.CubicEase
$easeIn.EasingMode = [System.Windows.Media.Animation.EasingMode]::EaseIn

$app = New-Object System.Windows.Application
$app.ShutdownMode = [System.Windows.ShutdownMode]::OnExplicitShutdown

# 加载自定义 MD3 图标（同目录 app_icon.ico）
$AppIconPath = Join-Path $PSScriptRoot "app_icon.ico"
$script:trayIconObj = $null
$script:wpfIcon = $null
if (Test-Path -LiteralPath $AppIconPath -PathType Leaf) {
    try {
        $script:trayIconObj = New-Object System.Drawing.Icon($AppIconPath)
        $icoStream = [System.IO.File]::OpenRead($AppIconPath)
        try {
            $decoder = New-Object System.Windows.Media.Imaging.IconBitmapDecoder(
                $icoStream,
                [System.Windows.Media.Imaging.BitmapCreateOptions]::PreservePixelFormat,
                [System.Windows.Media.Imaging.BitmapCacheOption]::OnLoad
            )
            $bestFrame = $decoder.Frames | Sort-Object PixelWidth -Descending | Select-Object -First 1
            if ($bestFrame) {
                $bestFrame.Freeze()
                $script:wpfIcon = $bestFrame
            }
        } finally {
            $icoStream.Dispose()
        }
    } catch {}
}

$script:soundMuted = $false
$script:activeToasts = New-Object 'System.Collections.Generic.List[object]'

function Play-ToastSound {
    param([string]$Kind = "notif")
    if ($script:soundMuted) { return }
    if ($Kind -eq "notif" -and -not $NotifSoundEnabled) { return }
    if ($Kind -eq "clip"  -and -not $ClipSoundEnabled)  { return }
    try {
        $resolvedSound = $NotifSoundFile
        if ($resolvedSound -and -not [System.IO.Path]::IsPathRooted($resolvedSound)) {
            $resolvedSound = Join-Path $PSScriptRoot $resolvedSound
        }
        if ($resolvedSound -and (Test-Path -LiteralPath $resolvedSound -PathType Leaf)) {
            $sp = New-Object System.Media.SoundPlayer($resolvedSound)
            $sp.Play()
        } else {
            [System.Media.SystemSounds]::Asterisk.Play()
        }
    } catch {}
}

function Build-ToastWindow {
    param(
        [string]$Title,
        [string]$Body,
        [string]$Kind = "clip"
    )
    Sync-Md3Brushes
    $t = $script:Md3Theme
    $totalLen = $Title.Length + $Body.Length
    $cardWidth = if ($totalLen -gt 80) { 500 } elseif ($totalLen -gt 28) { 440 } else { 380 }

    [xml]$xaml = @"
<Window xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
        xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
        WindowStyle="None"
        AllowsTransparency="True"
        Background="Transparent"
        Topmost="True"
        ShowInTaskbar="False"
        ShowActivated="False"
        ResizeMode="NoResize"
        SizeToContent="Height"
        Width="$cardWidth"
        UseLayoutRounding="True"
        SnapsToDevicePixels="True"
        TextOptions.TextFormattingMode="Ideal"
        TextOptions.TextRenderingMode="ClearType">
    <Border Name="CardRoot"
            Margin="$ShadowMarginPx"
            CornerRadius="$($script:Md3Shape.Card)"
            Background="$($t.surfaceContainerLowest)"
            BorderBrush="$($t.outlineVariant)"
            BorderThickness="1"
            Padding="16,14,18,14"
            Cursor="Hand">
        <Border.RenderTransform>
            <TranslateTransform x:Name="SlideTransform" X="0" Y="0"/>
        </Border.RenderTransform>
        <Border.Effect>
            <DropShadowEffect Color="$($t.shadowColor)"
                              Opacity="$($t.shadowOpacity)"
                              BlurRadius="20"
                              ShadowDepth="4"
                              Direction="270"/>
        </Border.Effect>
        <Grid>
            <Grid.ColumnDefinitions>
                <ColumnDefinition Width="Auto"/>
                <ColumnDefinition Width="*"/>
            </Grid.ColumnDefinitions>

            <Border Name="IconBg"
                    Grid.Column="0"
                    Width="40"
                    Height="40"
                    CornerRadius="20"
                    VerticalAlignment="Center"
                    Margin="0,0,14,0">
                <Path Name="IconPath"
                      Width="20"
                      Height="20"
                      Stretch="Uniform"
                      HorizontalAlignment="Center"
                      VerticalAlignment="Center"/>
            </Border>

            <StackPanel Grid.Column="1" VerticalAlignment="Center">
                <TextBlock Name="TitleText"
                           FontFamily="$Md3FontFamily"
                           FontWeight="Medium"
                           FontSize="$($script:Md3Type.TitleSmall)"
                           Foreground="$($t.onSurface)"
                           TextTrimming="CharacterEllipsis"
                           Margin="0,0,0,2"/>
                <TextBlock Name="BodyText"
                           FontFamily="$Md3FontFamily"
                           FontWeight="Normal"
                           FontSize="$($script:Md3Type.BodyMedium)"
                           Foreground="$($t.onSurfaceVariant)"
                           TextWrapping="Wrap"
                           MaxHeight="280"
                           LineHeight="20"
                           TextTrimming="CharacterEllipsis"/>
            </StackPanel>
        </Grid>
    </Border>
</Window>
"@

    $reader = New-Object System.Xml.XmlNodeReader $xaml
    $win = [Windows.Markup.XamlReader]::Load($reader)
    $iconBg = $win.FindName("IconBg")
    $titleText = $win.FindName("TitleText")
    $bodyText = $win.FindName("BodyText")
    $slide = $win.FindName("SlideTransform")

    if ($Kind -eq "notif") {
        $iconBg.Background = $NotifBg
        $iconBg.Child = (New-Md3IconElement -Name "notifications" -Size 20 -ColorRole "tertiary")
    } else {
        $iconBg.Background = $ClipBg
        $iconBg.Child = (New-Md3IconElement -Name "content_paste" -Size 20 -ColorRole "primary")
    }

    $titleText.Text = $Title
    $bodyText.Text = $Body

    $win.Add_SourceInitialized({
        param($sender, $e)
        $helper = New-Object System.Windows.Interop.WindowInteropHelper($sender)
        $hwnd = $helper.Handle
        $exStyle = [NativeMethods]::GetWindowLong($hwnd, -20)
        $newStyle = $exStyle -bor 0x08000000 -bor 0x00000080
        [void][NativeMethods]::SetWindowLong($hwnd, -20, $newStyle)
    })

    return [pscustomobject]@{
        Window    = $win
        Slide     = $slide
        Width     = $cardWidth
        Duration  = 1500
        Timer     = $null
        Closing   = $false
        IsNew     = $true
    }
}

function Reposition-Toasts {
    $wa = (Get-Md3ActiveWorkArea)
    # 减去两倍阴影外边距，让相邻两张卡片的可见间距正好等于 $ToastGapPx
    $stepOffset = ($ShadowMarginPx * 2) - $ToastGapPx
    $cursor = 0.0

    for ($i = 0; $i -lt $script:activeToasts.Count; $i++) {
        $t = $script:activeToasts[$i]
        if ($t.Closing) { continue }
        $win = $t.Window
        $w = if ($win.ActualWidth -gt 0) { $win.ActualWidth } else { $t.Width }
        $h = if ($win.ActualHeight -gt 0) { $win.ActualHeight } else { 114 }
        $visibleH = [Math]::Max(40, $h - $stepOffset)

        switch ($CardPosition) {
            "TopCenter" {
                $targetLeft = $wa.Left + ($wa.Width - $w) / 2
                $targetTop  = $wa.Top + $TopOffsetPx + $cursor
            }
            "TopRight" {
                $targetLeft = $wa.Right - $w + $EdgeOffsetPx
                $targetTop  = $wa.Top + $TopOffsetPx + $cursor
            }
            default {
                $targetLeft = $wa.Right - $w + $EdgeOffsetPx
                $targetTop  = $wa.Bottom - $h + $EdgeOffsetPx - $cursor
            }
        }

        $win.Left = $targetLeft

        if ($t.IsNew) {
            $win.Top = $targetTop
            $t.IsNew = $false
        } else {
            $animTop = New-Object System.Windows.Media.Animation.DoubleAnimation
            $animTop.From = $win.Top
            $animTop.To = $targetTop
            $animTop.Duration = [System.Windows.Duration]::new([TimeSpan]::FromMilliseconds(260))
            $animTop.EasingFunction = $easeOut
            $win.BeginAnimation([System.Windows.Window]::TopProperty, $animTop)
        }

        $cursor += $visibleH
    }
}

function Dismiss-Toast {
    param($Toast, [switch]$Instant)
    if (-not $Toast -or $Toast.Closing) { return }
    $Toast.Closing = $true
    if ($Toast.Timer) {
        try { $Toast.Timer.Stop() } catch {}
    }

    [void]$script:activeToasts.Remove($Toast)
    Reposition-Toasts

    $win = $Toast.Window
    if ($Instant) {
        try { $win.Close() } catch {}
        return
    }

    $fadeOut = New-Object System.Windows.Media.Animation.DoubleAnimation(1.0, 0.0, [System.Windows.Duration]::new([TimeSpan]::FromMilliseconds(180)))
    $fadeOut.EasingFunction = $easeIn
    $fadeOut.Add_Completed({
        try { $win.Close() } catch {}
    }.GetNewClosure())

    $slideOutY = if ($CardPosition -eq "BottomRight") { -14.0 } else { 14.0 }
    $slideOut = New-Object System.Windows.Media.Animation.DoubleAnimation(0.0, $slideOutY, [System.Windows.Duration]::new([TimeSpan]::FromMilliseconds(180)))
    $slideOut.EasingFunction = $easeIn

    $Toast.Slide.BeginAnimation([System.Windows.Media.TranslateTransform]::YProperty, $slideOut)
    $win.BeginAnimation([System.Windows.Window]::OpacityProperty, $fadeOut)
}

$EditorStateFile = Join-Path $PSScriptRoot "editor_state.json"

function Read-WindowState {
    if (Test-Path -LiteralPath $EditorStateFile) {
        try {
            $raw = [System.IO.File]::ReadAllText($EditorStateFile, [System.Text.Encoding]::UTF8)
            if ($raw) { return ($raw | ConvertFrom-Json) }
        } catch {}
    }
    return $null
}

function Write-WindowState {
    param([hashtable]$Updates)
    try {
        $existing = Read-WindowState
        $data = [ordered]@{}
        if ($existing) {
            foreach ($p in $existing.PSObject.Properties) {
                $data[$p.Name] = $p.Value
            }
        }
        foreach ($k in $Updates.Keys) {
            $data[$k] = $Updates[$k]
        }
        $json = ([pscustomobject]$data) | ConvertTo-Json
        [System.IO.File]::WriteAllText($EditorStateFile, $json, (New-Object System.Text.UTF8Encoding($false)))
    } catch {}
}

function Get-EditorSize {
    $defW = 440.0
    $defH = 520.0
    $st = Read-WindowState
    if ($st) {
        if ($st.Width -and [double]$st.Width -ge 340)   { $defW = [double]$st.Width }
        if ($st.Height -and [double]$st.Height -ge 320) { $defH = [double]$st.Height }
    }
    $wa = (Get-Md3ActiveWorkArea)
    $defW = [Math]::Min($defW, [Math]::Max(340.0, $wa.Width - 40))
    $defH = [Math]::Min($defH, [Math]::Max(320.0, $wa.Height - 40))
    return @{ Width = [Math]::Round($defW); Height = [Math]::Round($defH) }
}

function Save-EditorSize {
    param([double]$Width, [double]$Height)
    if ($Width -lt 340 -or $Height -lt 320) { return }
    Write-WindowState @{
        Width  = [Math]::Round($Width)
        Height = [Math]::Round($Height)
    }
}

function Get-HistorySize {
    $defW = 470.0
    $defH = 620.0
    $st = Read-WindowState
    if ($st) {
        if ($st.HistoryWidth -and [double]$st.HistoryWidth -ge 380)   { $defW = [double]$st.HistoryWidth }
        if ($st.HistoryHeight -and [double]$st.HistoryHeight -ge 420) { $defH = [double]$st.HistoryHeight }
    }
    $wa = (Get-Md3ActiveWorkArea)
    $defW = [Math]::Min($defW, [Math]::Max(380.0, $wa.Width - 40))
    $defH = [Math]::Min($defH, [Math]::Max(420.0, $wa.Height - 40))
    return @{ Width = [Math]::Round($defW); Height = [Math]::Round($defH) }
}

function Save-HistorySize {
    param([double]$Width, [double]$Height)
    if ($Width -lt 380 -or $Height -lt 420) { return }
    Write-WindowState @{
        HistoryWidth  = [Math]::Round($Width)
        HistoryHeight = [Math]::Round($Height)
    }
}

function Show-ClipboardEditor {
    param([string]$InitialText)
    if ($null -eq $InitialText) { $InitialText = "" }
    Sync-Md3Brushes
    $t = $script:Md3Theme
    $md3ResXml = Get-Md3ResourcesXml
    $savedSize = Get-EditorSize
    $ewWidth = $savedSize.Width
    $ewHeight = $savedSize.Height

    [xml]$ex = @"
<Window xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
        xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
        Title="编辑剪贴板"
        Width="$ewWidth" Height="$ewHeight"
        MinWidth="340" MinHeight="320"
        Background="$($t.surfaceContainer)"
        WindowStartupLocation="CenterScreen"
        FontFamily="$Md3FontFamily"
        TextOptions.TextFormattingMode="Ideal"
        TextOptions.TextRenderingMode="ClearType"
        UseLayoutRounding="True">
    <Window.Resources>
$md3ResXml
    </Window.Resources>
    <Grid Margin="20,16,20,14">
        <Grid.RowDefinitions>
            <RowDefinition Height="Auto"/>
            <RowDefinition Height="*"/>
            <RowDefinition Height="Auto"/>
        </Grid.RowDefinitions>

        <DockPanel Grid.Row="0" Margin="0,0,0,14" LastChildFill="False">
            <StackPanel DockPanel.Dock="Left" Orientation="Horizontal" VerticalAlignment="Center">
                <Border Name="EditorSrcIcon" Width="30" Height="30" CornerRadius="15" Background="$($t.primaryContainer)" Margin="0,0,10,0"/>
                <TextBlock Text="剪贴板" FontSize="$($script:Md3Type.TitleMedium)" FontWeight="Medium" Foreground="$($t.onSurface)" VerticalAlignment="Center"/>
            </StackPanel>

            <StackPanel DockPanel.Dock="Right" Orientation="Horizontal" VerticalAlignment="Center">
                <Button Name="SaveTxtBtn"
                        Style="{StaticResource Md3PillBtn}"
                        Padding="16,8"
                        Margin="0,0,8,0"
                        Foreground="$($t.onPrimaryContainer)"
                        Background="$($t.primaryContainer)">
                    <StackPanel Orientation="Horizontal" VerticalAlignment="Center">
                        <Border Name="SaveBtnIcon" Margin="0,0,6,0" VerticalAlignment="Center"/>
                        <TextBlock Text="保存为 TXT" VerticalAlignment="Center"/>
                    </StackPanel>
                </Button>
                <Button Name="DoneBtn"
                        Style="{StaticResource Md3PillBtn}"
                        Padding="22,8"
                        Content="完成"
                        Foreground="$($t.onPrimary)"
                        Background="$($t.primary)"/>
            </StackPanel>
        </DockPanel>

        <Border Grid.Row="1"
                Background="$($t.surfaceContainerLowest)"
                BorderBrush="$($t.outlineVariant)"
                BorderThickness="1"
                CornerRadius="$($script:Md3Shape.Card)"
                Padding="22,20">
            <TextBox Name="EditorBox"
                     FontSize="$($script:Md3Type.BodyMedium)"
                     Foreground="$($t.onSurface)"
                     CaretBrush="$($t.primary)"
                     Background="Transparent"
                     BorderThickness="0"
                     TextWrapping="Wrap"
                     AcceptsReturn="True"
                     VerticalScrollBarVisibility="Auto"
                     VerticalContentAlignment="Top"/>
        </Border>

        <DockPanel Grid.Row="2" Margin="4,10,4,0" LastChildFill="False">
            <TextBlock Name="MetaText"
                       DockPanel.Dock="Left"
                       Text="共 0 字"
                       FontSize="$($script:Md3Type.LabelMedium)"
                       Typography.NumeralAlignment="Tabular"
                       Foreground="$($t.onSurfaceVariant)"
                       VerticalAlignment="Center"/>
            <TextBlock DockPanel.Dock="Right"
                       Text="Ctrl+Enter 完成 · Esc 取消"
                       FontSize="$($script:Md3Type.LabelSmall)"
                       Foreground="$($t.outline)"
                       VerticalAlignment="Center"/>
        </DockPanel>
    </Grid>
</Window>
"@

    $er = New-Object System.Xml.XmlNodeReader $ex
    $ew = [Windows.Markup.XamlReader]::Load($er)
    $box = $ew.FindName("EditorBox")
    $meta = $ew.FindName("MetaText")
    $doneBtn = $ew.FindName("DoneBtn")
    $saveTxtBtn = $ew.FindName("SaveTxtBtn")

    $ew.FindName("EditorSrcIcon").Child = (New-Md3IconElement -Name "content_paste" -Size 16 -ColorRole "onPrimaryContainer")
    $ew.FindName("SaveBtnIcon").Child = (New-Md3IconElement -Name "save" -Size 15 -ColorRole "onPrimaryContainer")
    $box.Text = $InitialText
    $meta.Text = "共 $($box.Text.Length) 字"

    $box.Add_TextChanged({
        $meta.Text = "共 $($box.Text.Length) 字"
    }.GetNewClosure())

    $saveAndClose = {
        try {
            $newText = $box.Text
            $script:suppressNextClipToast = $true
            $script:lastText = $newText
            [System.Windows.Forms.Clipboard]::SetText($newText)
            $preview = ($newText -replace "\r\n", "`n" -replace "(`n){3,}", "`n`n").Trim()
            if ($preview.Length -gt 260) { $preview = $preview.Substring(0, 260) + "..." }
            if ($preview) {
                Add-HistoryItem -Kind "clip" -Title "剪贴板已编辑" -Body $preview -FullText $newText
            }
        } catch {}
        $ew.Close()
    }.GetNewClosure()

    $doneBtn.Add_Click($saveAndClose)
    $saveTxtBtn.Add_Click({
        try {
            $dlg = New-Object Microsoft.Win32.SaveFileDialog
            $dlg.Title = "保存剪贴板内容为 TXT"
            $dlg.Filter = "文本文件 (*.txt)|*.txt|所有文件 (*.*)|*.*"
            $dlg.DefaultExt = ".txt"
            $dlg.FileName = "剪贴板_$((Get-Date).ToString('yyyyMMdd_HHmmss')).txt"
            if ($dlg.ShowDialog($ew) -eq $true) {
                [System.IO.File]::WriteAllText($dlg.FileName, $box.Text, (New-Object System.Text.UTF8Encoding($false)))
                $meta.Text = "已保存：$($dlg.FileName)"
                $saveTxtBtn.Content = "已保存"
            }
        } catch {
            $meta.Text = "保存失败：$($_.Exception.Message)"
        }
    }.GetNewClosure())

    $ew.Add_PreviewKeyDown({
        param($sender, $e)
        if ($e.Key -eq [System.Windows.Input.Key]::Escape) {
            $e.Handled = $true
            $ew.Close()
        } elseif ($e.Key -eq [System.Windows.Input.Key]::Enter -and ([System.Windows.Input.Keyboard]::Modifiers -band [System.Windows.Input.ModifierKeys]::Control)) {
            $e.Handled = $true
            & $saveAndClose
        }
    }.GetNewClosure())

    $ew.Add_Closing({
        if ($ew.WindowState -eq [System.Windows.WindowState]::Normal) {
            Save-EditorSize -Width $ew.ActualWidth -Height $ew.ActualHeight
        }
    }.GetNewClosure())

    if ($script:wpfIcon) { $ew.Icon = $script:wpfIcon }
    $ew.Show()
    $ew.Activate() | Out-Null
    $box.Focus() | Out-Null
    $box.CaretIndex = 0
}

function Resolve-ScrcpyExe {
    $bundled = Join-Path $PSScriptRoot "scrcpy\scrcpy.exe"
    if (Test-Path -LiteralPath $bundled -PathType Leaf) {
        return $bundled
    }
    if ($ScrcpyExePath -and (Test-Path -LiteralPath $ScrcpyExePath -PathType Leaf)) {
        return $ScrcpyExePath
    }
    try {
        $cmd = Get-Command "scrcpy.exe" -ErrorAction SilentlyContinue
        if ($cmd -and $cmd.Source) { return $cmd.Source }
    } catch {}
    $candidates = @(
        "D:\scrcpy\scrcpy.exe",
        "C:\scrcpy\scrcpy.exe",
        "C:\Tools\scrcpy\scrcpy.exe",
        (Join-Path $env:LOCALAPPDATA "Microsoft\WinGet\Links\scrcpy.exe")
    )
    foreach ($c in $candidates) {
        if ($c -and (Test-Path -LiteralPath $c -PathType Leaf)) { return $c }
    }
    try {
        $wingetDir = Join-Path $env:LOCALAPPDATA "Microsoft\WinGet\Packages"
        if (Test-Path -LiteralPath $wingetDir -PathType Container) {
            $found = Get-ChildItem -LiteralPath $wingetDir -Filter "scrcpy.exe" -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1
            if ($found) { return $found.FullName }
        }
    } catch {}
    return ""
}

function Open-PhoneScrcpy {
    if (-not $PhoneScrcpyEnabled) { return }
    try {
        # Focus existing scrcpy window if already running
        $procs = @(Get-Process -Name "scrcpy" -ErrorAction SilentlyContinue)
        foreach ($pr in $procs) {
            if ($pr.MainWindowHandle -ne [IntPtr]::Zero) {
                [void][NativeMethods]::ShowWindow($pr.MainWindowHandle, 9) # SW_RESTORE
                [void][NativeMethods]::SetForegroundWindow($pr.MainWindowHandle)
                return
            }
        }
        $exe = Resolve-ScrcpyExe
        if (-not $exe) { return }
        $workDir = Split-Path -Parent $exe
        $argList = if ([string]::IsNullOrWhiteSpace($ScrcpyArgs)) { $null } else { $ScrcpyArgs }
        $noconsoleVbs = Join-Path $workDir "scrcpy-noconsole.vbs"
        if (-not $argList -and (Test-Path -LiteralPath $noconsoleVbs -PathType Leaf)) {
            Start-Process -FilePath "wscript.exe" -ArgumentList "`"$noconsoleVbs`"" -WorkingDirectory $workDir | Out-Null
            return
        }
        if ($argList) {
            Start-Process -FilePath $exe -ArgumentList $argList -WorkingDirectory $workDir -WindowStyle Hidden | Out-Null
        } else {
            Start-Process -FilePath $exe -WorkingDirectory $workDir -WindowStyle Hidden | Out-Null
        }
    } catch {}
}

function Open-DesktopApp {
    param([string]$AppName)
    if ([string]::IsNullOrWhiteSpace($AppName)) { return }
    try {
        $isTg = ($AppName -match "AyuGram|Telegram")
        if ($AppName -match "AyuGram") {
            $procNames = @("AyuGram", "Telegram")
        } elseif ($AppName -match "Telegram") {
            $procNames = @("Telegram", "AyuGram")
        } elseif ($AppName -match "SyncTrayzor") {
            if ($SyncTrayzorFolder -and (Test-Path -LiteralPath $SyncTrayzorFolder -PathType Container)) {
                Start-Process -FilePath "explorer.exe" -ArgumentList "`"$SyncTrayzorFolder`"" | Out-Null
                return
            }
            $procNames = @("SyncTrayzor")
        } else {
            $compact = ($AppName -replace "\s+", "")
            $procNames = @($AppName.Trim(), $compact) | Select-Object -Unique
        }
        foreach ($pn in $procNames) {
            $procs = @(Get-Process -Name $pn -ErrorAction SilentlyContinue)
            foreach ($pr in $procs) {
                if ($pr.MainWindowHandle -ne [IntPtr]::Zero) {
                    [void][NativeMethods]::ShowWindow($pr.MainWindowHandle, 9) # SW_RESTORE
                    [void][NativeMethods]::SetForegroundWindow($pr.MainWindowHandle)
                    return
                }
            }
            # Running minimized to tray (no visible window handle) -> re-launch exe to trigger single-instance restore
            foreach ($pr in $procs) {
                if ($pr.Path -and (Test-Path -LiteralPath $pr.Path -PathType Leaf)) {
                    Start-Process -FilePath $pr.Path | Out-Null
                    return
                }
            }
        }
        if ($isTg) {
            if ($TelegramExePath -and (Test-Path -LiteralPath $TelegramExePath -PathType Leaf)) {
                Start-Process -FilePath $TelegramExePath | Out-Null
                return
            }
            # Final fallback via registered tg:// protocol handler
            Start-Process "tg://" | Out-Null
        }
    } catch {}
}

function Show-Md3Toast {
    param(
        [string]$Title,
        [string]$Body,
        [string]$Kind = "clip",
        [int]$DurationMs = 1500,
        [switch]$Silent,
        [string]$FullText = "",
        [string]$SourceApp = ""
    )

    # 超出最大堆叠数时，提前平滑收起最旧的一条
    while ($script:activeToasts.Count -ge $MaxStackedToasts) {
        $oldest = $script:activeToasts[$script:activeToasts.Count - 1]
        Dismiss-Toast -Toast $oldest
    }

    $toast = Build-ToastWindow -Title $Title -Body $Body -Kind $Kind
    $toast.Duration = $DurationMs
    $win = $toast.Window

    $timer = New-Object System.Windows.Threading.DispatcherTimer
    $timer.Interval = [TimeSpan]::FromMilliseconds($DurationMs)
    $toast.Timer = $timer

    $timer.Add_Tick({
        if ($win.IsMouseOver) {
            $timer.Stop()
            return
        }
        $timer.Stop()
        Dismiss-Toast -Toast $toast
    }.GetNewClosure())

    $win.Add_MouseEnter({
        $timer.Stop()
        $win.BeginAnimation([System.Windows.Window]::OpacityProperty, $null)
        $win.Opacity = 1.0
    }.GetNewClosure())

    $win.Add_MouseLeave({
        if (-not $toast.Closing) {
            $timer.Stop()
            $timer.Interval = [TimeSpan]::FromMilliseconds([Math]::Min($toast.Duration, 1400))
            $timer.Start()
        }
    }.GetNewClosure())

    $editPayload = if ($FullText) { $FullText } else { $Body }
    $isEditableClip = ($Kind -eq "clip" -and -not $Silent)
    $toastSourceApp = $SourceApp
    $win.Add_MouseLeftButtonDown({
        Dismiss-Toast -Toast $toast
        if ($isEditableClip) {
            Show-ClipboardEditor -InitialText $editPayload
        } elseif ($toastSourceApp -match "KDE Connect") {
            Open-PhoneScrcpy
        } elseif ($toastSourceApp) {
            Open-DesktopApp -AppName $toastSourceApp
        }
    }.GetNewClosure())

    # 先放到队列最前面（最新的一条占底部/顶部基准位），并触发旧卡片平滑推开
    $script:activeToasts.Insert(0, $toast)

    $win.Opacity = 0.0
    $win.Show()
    $win.UpdateLayout()
    Reposition-Toasts

    # MD3 柔和滑入 + 淡入动画
    $startY = if ($CardPosition -eq "BottomRight") { 26.0 } else { -26.0 }
    $toast.Slide.Y = $startY

    $fadeIn = New-Object System.Windows.Media.Animation.DoubleAnimation(0.0, 1.0, [System.Windows.Duration]::new([TimeSpan]::FromMilliseconds(220)))
    $fadeIn.EasingFunction = $easeOut

    $slideIn = New-Object System.Windows.Media.Animation.DoubleAnimation($startY, 0.0, [System.Windows.Duration]::new([TimeSpan]::FromMilliseconds(280)))
    $slideIn.EasingFunction = $easeOut

    if (-not $Silent) { Play-ToastSound -Kind $Kind }
    $toast.Slide.BeginAnimation([System.Windows.Media.TranslateTransform]::YProperty, $slideIn)
    $win.BeginAnimation([System.Windows.Window]::OpacityProperty, $fadeIn)

    if (-not $win.IsMouseOver) {
        $timer.Start()
    }
}

# ===== 通知记录（保存在同目录 notify_history.json）=====
$HistoryMaxItems = 200
$ScriptBaseDir = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
$HistoryFile = Join-Path $ScriptBaseDir "notify_history.json"
$script:historyList = New-Object 'System.Collections.Generic.List[object]'
$script:historyWindow = $null
$script:historyFilter = "all"
$script:historyPageSize = 40
$script:historyVisibleLimit = 40
$script:historyDirty = $true
$script:isExiting = $false
$script:historyGroupLabels = @{}
$script:historyChipButtons = @{}
$script:suppressNextClipToast = $false

function Load-History {
    $script:historyList.Clear()
    if (-not (Test-Path -LiteralPath $HistoryFile -PathType Leaf)) { return }
    try {
        $raw = [System.IO.File]::ReadAllText($HistoryFile, [System.Text.Encoding]::UTF8)
        if ([string]::IsNullOrWhiteSpace($raw)) { return }
        $parsed = $raw.TrimStart([char]0xFEFF) | ConvertFrom-Json
        if ($null -eq $parsed) { return }
        $items = if ($parsed -is [System.Array]) { $parsed } else { @($parsed) }
        foreach ($item in $items) {
            if ($null -ne $item -and ($item.Title -or $item.Body)) {
                $script:historyList.Add([pscustomobject]@{
                    Time   = [string]$item.Time
                    Kind   = if ($item.Kind) { [string]$item.Kind } else { "notif" }
                    Source = if ($item.Source) { [string]$item.Source } else { "" }
                    Title  = [string]$item.Title
                    Body   = [string]$item.Body
                    Full   = if ($item.Full) { [string]$item.Full } else { [string]$item.Body }
                })
            }
        }
    } catch {
        try {
            $errLine = "[$(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')] Load-History error: $($_.Exception.Message)`r`n"
            [System.IO.File]::AppendAllText((Join-Path $ScriptBaseDir "history_error.log"), $errLine, [System.Text.Encoding]::UTF8)
        } catch {}
    }
}

function Save-History {
    try {
        $arr = $script:historyList.ToArray()
        if ($arr.Count -eq 0) {
            $json = "[]"
        } else {
            $json = ConvertTo-Json -InputObject $arr -Depth 4
            if (-not $json) {
                $json = "[]"
            } elseif ($arr.Count -eq 1 -and -not $json.TrimStart().StartsWith('[')) {
                $json = "[$json]"
            }
        }
        $tmp = "$HistoryFile.tmp"
        [System.IO.File]::WriteAllText($tmp, $json, (New-Object System.Text.UTF8Encoding($false)))
        Move-Item -LiteralPath $tmp -Destination $HistoryFile -Force
    } catch {
        try {
            $errLine = "[$(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')] Save-History error: $($_.Exception.Message)`r`n"
            [System.IO.File]::AppendAllText((Join-Path $ScriptBaseDir "history_error.log"), $errLine, [System.Text.Encoding]::UTF8)
        } catch {}
    }
}

function Get-HistoryGroupInfo {
    param([string]$Kind, [string]$Source)
    if ($Kind -eq "clip") {
        return [pscustomobject]@{ Key = "clip"; Label = "剪贴板" }
    }
    $s = if ($Source) { $Source.Trim() } else { "" }
    if (-not $s -or $s -match "KDE Connect") {
        return [pscustomobject]@{ Key = "notif"; Label = "手机通知" }
    }
    if ($s -match "AyuGram|Telegram") {
        return [pscustomobject]@{ Key = "app:telegram"; Label = "Telegram" }
    }
    if ($s -match "SyncTrayzor") {
        return [pscustomobject]@{ Key = "app:synctrayzor"; Label = "SyncTrayzor" }
    }
    $slug = ($s.ToLowerInvariant() -replace "[^a-z0-9\u4e00-\u9fff]+", "_").Trim("_")
    if (-not $slug) { $slug = "other" }
    return [pscustomobject]@{ Key = "app:$slug"; Label = $s }
}

function Add-HistoryItem {
    param(
        [string]$Kind,
        [string]$Title,
        [string]$Body,
        [string]$FullText = "",
        [string]$Source = ""
    )
    $entry = [pscustomobject]@{
        Time   = (Get-Date).ToString("MM-dd HH:mm:ss")
        Kind   = $Kind
        Source = $Source
        Title  = $Title
        Body   = $Body
        Full   = if ($FullText) { $FullText } else { $Body }
    }
    $script:historyList.Insert(0, $entry)
    while ($script:historyList.Count -gt $HistoryMaxItems) {
        $script:historyList.RemoveAt($script:historyList.Count - 1)
    }
    $script:historyDirty = $true
    Save-History
    if ($script:historyWindow -and $script:historyWindow.IsVisible) {
        Refresh-HistoryView
    }
}

function Format-HistoryTimeFast {
    param([string]$RawTime, [string]$TodayMd)
    if ([string]::IsNullOrWhiteSpace($RawTime)) { return "" }
    $s = $RawTime.Trim()
    # Format: "yyyy-MM-dd HH:mm:ss"
    if ($s.Length -ge 16 -and $s[4] -eq '-' -and $s[7] -eq '-') {
        $md = $s.Substring(5, 5)
        $hm = $s.Substring(11, 5)
        if ($md -eq $TodayMd) { return $hm }
        return "$md $hm"
    }
    # Format: "MM-dd HH:mm:ss"
    if ($s.Length -ge 11 -and $s[2] -eq '-' -and $s[5] -eq ' ') {
        $md = $s.Substring(0, 5)
        $hm = $s.Substring(6, 5)
        if ($md -eq $TodayMd) { return $hm }
        return "$md $hm"
    }
    return $s
}

function Init-HistoryLayoutCache {
    if ($script:histLayoutReady) { return }
    $script:histCardBorderThick = New-Object System.Windows.Thickness(1)
    $script:histCardCorner      = New-Object System.Windows.CornerRadius($script:Md3Shape.Card)
    $script:histCardPadding     = New-Object System.Windows.Thickness(14, 12, 10, 12)
    $script:histCardMargin      = New-Object System.Windows.Thickness(0, 0, 0, 8)
    $script:histDotCorner       = New-Object System.Windows.CornerRadius(16)
    $script:histDotMargin       = New-Object System.Windows.Thickness(0, 2, 12, 0)
    $script:histBodyMargin      = New-Object System.Windows.Thickness(0, 3, 0, 0)
    $script:histTrailMargin     = New-Object System.Windows.Thickness(10, 0, 0, 0)
    $script:histTimeMargin      = New-Object System.Windows.Thickness(0, 0, 8, 2)
    $script:histChipCorner      = New-Object System.Windows.CornerRadius(16)
    $script:histChipPadding     = New-Object System.Windows.Thickness(12, 6, 12, 6)
    $script:histChipMargin      = New-Object System.Windows.Thickness(0, 0, 6, 0)
    $script:histChipBorderZero  = New-Object System.Windows.Thickness(0)
    $script:histChipBorderFocus = New-Object System.Windows.Thickness(1.5)
    $script:histMoreMargin      = New-Object System.Windows.Thickness(0, 2, 0, 8)
    $script:histStarLen         = New-Object System.Windows.GridLength(1, [System.Windows.GridUnitType]::Star)
    $script:histLayoutReady     = $true
}

function Update-HistoryChips {
    param(
        $ChipsPanel,
        [string[]]$OrderedKeys,
        [hashtable]$Counts,
        [hashtable]$Labels,
        [int]$TotalCount
    )
    $selBg   = Get-Md3Brush "secondaryContainer"
    $selFg   = Get-Md3Brush "onSecondaryContainer"
    $idleBg  = Get-Md3Brush "surfaceContainerHighest"
    $idleFg  = Get-Md3Brush "onSurfaceVariant"
    $hoverBg = Get-Md3Brush "surfaceContainerHigh"
    $focusBd = Get-Md3Brush "outline"

    $script:histChipSelBg   = $selBg
    $script:histChipIdleBg  = $idleBg
    $script:histChipHoverBg = $hoverBg
    $script:histChipFocusBd = $focusBd

    $existingKeys = ($ChipsPanel.Children | ForEach-Object { [string]$_.Tag }) -join "|"
    $desiredKeys  = $OrderedKeys -join "|"
    if ($existingKeys -ne $desiredKeys) {
        $ChipsPanel.Children.Clear()
        $script:historyChipButtons = @{}
        if (-not $script:histChipTemplate) {
            $tmplXml = '<ControlTemplate xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation" TargetType="Button"><Border Background="{TemplateBinding Background}" BorderBrush="{TemplateBinding BorderBrush}" BorderThickness="{TemplateBinding BorderThickness}" CornerRadius="14" Padding="{TemplateBinding Padding}"><ContentPresenter HorizontalAlignment="Center" VerticalAlignment="Center"/></Border></ControlTemplate>'
            $script:histChipTemplate = [Windows.Markup.XamlReader]::Parse($tmplXml)
        }
        $chipPad = New-Object System.Windows.Thickness(10, 5, 10, 5)
        $chipMar = New-Object System.Windows.Thickness(0, 0, 6, 6)
        foreach ($key in $OrderedKeys) {
            $chip = New-Object System.Windows.Controls.Button
            $chip.Tag = $key
            $chip.Cursor = [System.Windows.Input.Cursors]::Hand
            $chip.FocusVisualStyle = $null
            $chip.Margin = $chipMar
            $chip.Padding = $chipPad
            $chip.BorderThickness = $script:histChipBorderZero
            $chip.FontSize = $script:Md3Type.LabelMedium
            $chip.FontWeight = [System.Windows.FontWeights]::Medium
            [System.Windows.Documents.Typography]::SetNumeralAlignment($chip, [System.Windows.FontNumeralAlignment]::Tabular)
            $chip.Template = $script:histChipTemplate

            $chip.Add_MouseEnter({
                param($sender, $e)
                if ([string]$sender.Tag -ne $script:historyFilter) {
                    $sender.Background = $script:histChipHoverBg
                }
            })
            $chip.Add_MouseLeave({
                param($sender, $e)
                if ([string]$sender.Tag -ne $script:historyFilter) {
                    $sender.Background = $script:histChipIdleBg
                }
            })
            $chip.Add_GotKeyboardFocus({
                param($sender, $e)
                if ($script:historyNavByTab) {
                    $sender.BorderBrush = $script:histChipFocusBd
                    $sender.BorderThickness = $script:histChipBorderFocus
                } else {
                    $sender.BorderThickness = $script:histChipBorderZero
                }
            })
            $chip.Add_LostKeyboardFocus({
                param($sender, $e)
                $sender.BorderThickness = $script:histChipBorderZero
            })
            $chip.Add_Click({
                param($sender, $e)
                $newFilter = [string]$sender.Tag
                if ($script:historyFilter -ne $newFilter) {
                    $script:historyFilter = $newFilter
                    Apply-HistoryFilter
                }
            })

            [void]$ChipsPanel.Children.Add($chip)
            $script:historyChipButtons[$key] = $chip
        }
    }

    foreach ($key in $OrderedKeys) {
        $chip = $script:historyChipButtons[$key]
        if (-not $chip) { continue }
        $cnt = if ($key -eq "all") { $TotalCount } elseif ($Counts.ContainsKey($key)) { $Counts[$key] } else { 0 }
        $lbl = if ($key -eq "all") { "全部" } else { [string]$Labels[$key] }
        $chip.Content = "$lbl · $cnt"
        $isSel = ($key -eq $script:historyFilter)
        $chip.Background = if ($isSel) { $selBg } else { $idleBg }
        $chip.Foreground = if ($isSel) { $selFg } else { $idleFg }
    }
}

function Build-HistoryVmList {
    $iconInfo = Get-Md3IconFontInfo
    $useFont  = [bool]$iconInfo.Available
    $glyphVis = if ($useFont) { [System.Windows.Visibility]::Visible } else { [System.Windows.Visibility]::Collapsed }
    $pathVis  = if ($useFont) { [System.Windows.Visibility]::Collapsed } else { [System.Windows.Visibility]::Visible }
    $primaryBrush  = Get-Md3Brush "primary"
    $tertiaryBrush = Get-Md3Brush "tertiary"
    $todayMd       = (Get-Date).ToString("MM-dd")
    $visVisible    = [System.Windows.Visibility]::Visible
    $visCollapsed  = [System.Windows.Visibility]::Collapsed
    $zeroMargin    = New-Object System.Windows.Thickness(0)
    $bodyMargin    = $script:histBodyMargin

    $counts = @{}
    $labels = @{
        "notif" = "手机通知"
        "clip"  = "剪贴板"
    }
    $orderedAppKeys = New-Object 'System.Collections.Generic.List[string]'
    $seenAppKeys = New-Object 'System.Collections.Generic.HashSet[string]'
    foreach ($wa in $WatchedApps) {
        if (-not $wa -or $wa -match "KDE Connect") { continue }
        $gi = Get-HistoryGroupInfo -Kind "notif" -Source $wa
        if (-not $labels.ContainsKey($gi.Key)) { $labels[$gi.Key] = $gi.Label }
        if ($seenAppKeys.Add($gi.Key)) { [void]$orderedAppKeys.Add($gi.Key) }
    }

    $allVms = New-Object 'System.Collections.Generic.List[Md3HistoryCardVm]'
    $totalCount = $script:historyList.Count
    for ($i = 0; $i -lt $totalCount; $i++) {
        $it = $script:historyList[$i]
        $gi = Get-HistoryGroupInfo -Kind ([string]$it.Kind) -Source ([string]$it.Source)
        $gKey = $gi.Key
        if (-not $labels.ContainsKey($gKey)) { $labels[$gKey] = $gi.Label }
        if ($gKey.StartsWith("app:") -and $seenAppKeys.Add($gKey)) { [void]$orderedAppKeys.Add($gKey) }
        if ($counts.ContainsKey($gKey)) { $counts[$gKey]++ } else { $counts[$gKey] = 1 }

        $heroText = if ($it.Body) { [string]$it.Body } else { [string]$it.Title }
        $heroText = ($heroText -replace "\r\n", " " -replace "\n", " ").Trim()
        $copyText = if ($it.Full) { [string]$it.Full } else { $heroText }

        if ($gKey -eq "clip") {
            $iconDef = $script:Md3Icons["content_paste"]
            $dotBg = $ClipBg; $iconFg = $primaryBrush
        } elseif ($gKey -eq "app:telegram") {
            $iconDef = $script:Md3Icons["send"]
            $dotBg = $ClipBg; $iconFg = $primaryBrush
        } elseif ($gKey -eq "app:synctrayzor") {
            $iconDef = $script:Md3Icons["sync"]
            $dotBg = $NotifBg; $iconFg = $tertiaryBrush
        } else {
            $iconDef = $script:Md3Icons["notifications"]
            $dotBg = $NotifBg; $iconFg = $tertiaryBrush
        }

        $vm = New-Object Md3HistoryCardVm
        $vm.GroupKey        = $gKey
        $vm.Title           = [string]$it.Title
        $vm.Body            = $heroText
        $vm.TimeText        = Format-HistoryTimeFast -RawTime ([string]$it.Time) -TodayMd $todayMd
        $vm.CopyText        = $copyText
        $vm.TitleVisibility = if ($gKey -ne "clip") { $visVisible } else { $visCollapsed }
        $vm.BodyMargin      = if ($gKey -ne "clip") { $bodyMargin } else { $zeroMargin }
        $vm.DotBg           = $dotBg
        $vm.IconFg          = $iconFg
        $vm.IconGlyph       = [string]$iconDef.Glyph
        $vm.IconPath        = [string]$iconDef.Path
        $vm.GlyphVisibility = $glyphVis
        $vm.PathVisibility  = $pathVis
        [void]$allVms.Add($vm)
    }

    $orderedKeys = New-Object 'System.Collections.Generic.List[string]'
    [void]$orderedKeys.Add("all")
    [void]$orderedKeys.Add("notif")
    [void]$orderedKeys.Add("clip")
    foreach ($ak in $orderedAppKeys) { [void]$orderedKeys.Add($ak) }

    $script:historyAllVms      = $allVms
    $script:historyCounts      = $counts
    $script:historyLabels      = $labels
    $script:historyOrderedKeys = $orderedKeys.ToArray()
    $script:historyDirty       = $false
}

function Apply-HistoryFilter {
    if (-not $script:historyWindow) { return }
    $chipsPanel = $script:historyWindow.FindName("ChipsPanel")
    $listCtrl   = $script:historyWindow.FindName("ItemsList")
    $countTxt   = $script:historyWindow.FindName("CountText")
    $emptyBox   = $script:historyWindow.FindName("EmptyState")

    if (-not $script:historyLabels.ContainsKey($script:historyFilter) -and $script:historyFilter -ne "all") {
        $script:historyFilter = "all"
    }

    Update-HistoryChips -ChipsPanel $chipsPanel -OrderedKeys $script:historyOrderedKeys -Counts $script:historyCounts -Labels $script:historyLabels -TotalCount $script:historyAllVms.Count

    $f = $script:historyFilter
    if ($f -eq "all") {
        $viewItems = $script:historyAllVms
    } else {
        $viewItems = New-Object 'System.Collections.Generic.List[Md3HistoryCardVm]'
        foreach ($vm in $script:historyAllVms) {
            if ($vm.GroupKey -eq $f) { [void]$viewItems.Add($vm) }
        }
    }

    $listCtrl.ItemsSource = $viewItems
    $countTxt.Text = "最多保留 $HistoryMaxItems 条"
    $emptyBox.Visibility = if ($viewItems.Count -eq 0) {
        [System.Windows.Visibility]::Visible
    } else {
        [System.Windows.Visibility]::Collapsed
    }

    $sv = Get-VisualDescendant -Root $listCtrl -Type ([System.Windows.Controls.ScrollViewer])
    if ($sv) { $sv.ScrollToTop() }
}

function Get-VisualDescendant {
    param($Root, [type]$Type)
    if (-not $Root) { return $null }
    $cnt = [System.Windows.Media.VisualTreeHelper]::GetChildrenCount($Root)
    for ($i = 0; $i -lt $cnt; $i++) {
        $child = [System.Windows.Media.VisualTreeHelper]::GetChild($Root, $i)
        if ($Type.IsInstanceOfType($child)) { return $child }
        $sub = Get-VisualDescendant -Root $child -Type $Type
        if ($sub) { return $sub }
    }
    return $null
}

function Refresh-HistoryView {
    param([switch]$SkipTabAnim)
    if (-not $script:historyWindow) { return }
    Init-HistoryLayoutCache
    Sync-Md3Brushes
    Build-HistoryVmList
    Apply-HistoryFilter
}

function Show-HistoryWindow {
    param([switch]$Prewarm)
    if ($script:historyWindow) {
        if ($script:historyDirty) {
            Refresh-HistoryView
        }
        if (-not $Prewarm) {
            if (-not $script:historyWindow.IsVisible) {
                $script:historyWindow.Show()
            }
            $script:historyWindow.Activate() | Out-Null
        }
        return
    }
    Sync-Md3Brushes
    Init-HistoryLayoutCache
    $t = $script:Md3Theme
    $md3ResXml = Get-Md3ResourcesXml
    $savedHistorySize = Get-HistorySize
    $hwWidth = $savedHistorySize.Width
    $hwHeight = $savedHistorySize.Height
    $iconInfo = Get-Md3IconFontInfo
    $iconFontAttr = if ($iconInfo.Available) { "FontFamily=`"$($iconInfo.FontFamilyStr)`"" } else { "" }
    $copyGlyph = [string]($script:Md3Icons["content_copy"].Glyph)
    $copyPath  = [string]($script:Md3Icons["content_copy"].Path)
    $copyGlyphVis = if ($iconInfo.Available) { "Visible" } else { "Collapsed" }
    $copyPathVis  = if ($iconInfo.Available) { "Collapsed" } else { "Visible" }

    [xml]$hx = @"
<Window xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
        xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
        Title="MD3 通知记录"
        Width="$hwWidth" Height="$hwHeight"
        MinWidth="380" MinHeight="420"
        Background="$($t.surfaceContainer)"
        WindowStartupLocation="CenterScreen"
        FontFamily="$Md3FontFamily"
        TextOptions.TextFormattingMode="Ideal"
        TextOptions.TextRenderingMode="ClearType"
        UseLayoutRounding="True">
    <Window.Resources>
$md3ResXml
        <Style x:Key="Md3CardBorderStyle" TargetType="Border">
            <Setter Property="Background" Value="$($t.surfaceContainerLowest)"/>
            <Setter Property="BorderBrush" Value="$($t.outlineVariant)"/>
            <Setter Property="BorderThickness" Value="1"/>
            <Setter Property="CornerRadius" Value="$($script:Md3Shape.Card)"/>
            <Setter Property="Padding" Value="14,12,10,12"/>
            <Setter Property="Margin" Value="0,0,4,8"/>
            <Setter Property="Cursor" Value="Hand"/>
            <Style.Triggers>
                <Trigger Property="IsMouseOver" Value="True">
                    <Setter Property="Background" Value="$($t.surfaceContainerHigh)"/>
                </Trigger>
            </Style.Triggers>
        </Style>

        <Style x:Key="Md3VirtItemStyle" TargetType="ListBoxItem">
            <Setter Property="FocusVisualStyle" Value="{x:Null}"/>
            <Setter Property="Padding" Value="0"/>
            <Setter Property="Margin" Value="0"/>
            <Setter Property="HorizontalContentAlignment" Value="Stretch"/>
            <Setter Property="Template">
                <Setter.Value>
                    <ControlTemplate TargetType="ListBoxItem">
                        <ContentPresenter/>
                    </ControlTemplate>
                </Setter.Value>
            </Setter>
        </Style>

        <DataTemplate x:Key="Md3HistoryCardTemplate">
            <Border Style="{StaticResource Md3CardBorderStyle}">
                <Grid>
                    <Grid.ColumnDefinitions>
                        <ColumnDefinition Width="Auto"/>
                        <ColumnDefinition Width="*"/>
                        <ColumnDefinition Width="Auto"/>
                    </Grid.ColumnDefinitions>

                    <Border Grid.Column="0"
                            Width="32" Height="32"
                            CornerRadius="16"
                            VerticalAlignment="Top"
                            Margin="0,2,12,0"
                            Background="{Binding DotBg}">
                        <Grid HorizontalAlignment="Center" VerticalAlignment="Center">
                            <TextBlock Text="{Binding IconGlyph}"
                                       $iconFontAttr
                                       FontSize="16"
                                       Foreground="{Binding IconFg}"
                                       Visibility="{Binding GlyphVisibility}"
                                       HorizontalAlignment="Center"
                                       VerticalAlignment="Center"/>
                            <Path Data="{Binding IconPath}"
                                  Fill="{Binding IconFg}"
                                  Stretch="Uniform"
                                  Width="15" Height="15"
                                  Visibility="{Binding PathVisibility}"/>
                        </Grid>
                    </Border>

                    <StackPanel Grid.Column="1" VerticalAlignment="Center">
                        <TextBlock Text="{Binding Title}"
                                   FontSize="$($script:Md3Type.LabelMedium)"
                                   FontWeight="Normal"
                                   Foreground="$($t.onSurfaceVariant)"
                                   TextTrimming="CharacterEllipsis"
                                   Visibility="{Binding TitleVisibility}"/>
                        <TextBlock Text="{Binding Body}"
                                   FontSize="$($script:Md3Type.BodyMedium)"
                                   FontWeight="Normal"
                                   Foreground="$($t.onSurface)"
                                   LineHeight="20"
                                   TextWrapping="Wrap"
                                   MaxHeight="60"
                                   TextTrimming="CharacterEllipsis"
                                   Margin="{Binding BodyMargin}"/>
                    </StackPanel>

                    <StackPanel Grid.Column="2"
                                MinWidth="48"
                                Margin="10,0,0,0"
                                HorizontalAlignment="Right"
                                VerticalAlignment="Center">
                        <TextBlock Text="{Binding TimeText}"
                                   FontSize="$($script:Md3Type.LabelMedium)"
                                   FontWeight="Normal"
                                   Typography.NumeralAlignment="Tabular"
                                   Foreground="$($t.onSurfaceVariant)"
                                   HorizontalAlignment="Right"
                                   Margin="0,0,8,2"/>
                        <Button Style="{StaticResource Md3IconBtn}"
                                Tag="{Binding CopyText}"
                                ToolTip="复制"
                                Foreground="$($t.onSurfaceVariant)"
                                HorizontalAlignment="Right">
                            <Grid HorizontalAlignment="Center" VerticalAlignment="Center">
                                <TextBlock Text="$copyGlyph"
                                           $iconFontAttr
                                           FontSize="17"
                                           Foreground="$($t.onSurfaceVariant)"
                                           Visibility="$copyGlyphVis"
                                           HorizontalAlignment="Center"
                                           VerticalAlignment="Center"/>
                                <Path Data="$copyPath"
                                      Fill="$($t.onSurfaceVariant)"
                                      Stretch="Uniform"
                                      Width="16" Height="16"
                                      Visibility="$copyPathVis"/>
                            </Grid>
                        </Button>
                    </StackPanel>
                </Grid>
            </Border>
        </DataTemplate>
    </Window.Resources>

    <Grid Margin="18,14,18,12">
        <Grid.RowDefinitions>
            <RowDefinition Height="Auto"/>
            <RowDefinition Height="*"/>
            <RowDefinition Height="Auto"/>
        </Grid.RowDefinitions>

        <WrapPanel Name="ChipsPanel"
                   Grid.Row="0"
                   Orientation="Horizontal"
                   Margin="0,0,0,6"/>

        <Grid Grid.Row="1">
            <ListBox Name="ItemsList"
                     Background="Transparent"
                     BorderThickness="0"
                     Padding="0"
                     FocusVisualStyle="{x:Null}"
                     ScrollViewer.HorizontalScrollBarVisibility="Disabled"
                     ScrollViewer.VerticalScrollBarVisibility="Auto"
                     ScrollViewer.CanContentScroll="True"
                     VirtualizingPanel.IsVirtualizing="True"
                     VirtualizingPanel.VirtualizationMode="Recycling"
                     VirtualizingPanel.ScrollUnit="Pixel"
                     ItemContainerStyle="{StaticResource Md3VirtItemStyle}"
                     ItemTemplate="{StaticResource Md3HistoryCardTemplate}"/>
            <StackPanel Name="EmptyState"
                        HorizontalAlignment="Center"
                        VerticalAlignment="Center"
                        Margin="0,56,0,0"
                        Visibility="Collapsed">
                <Border Name="EmptyIconHost" Width="56" Height="56" CornerRadius="28" Background="$($t.surfaceContainerHighest)" HorizontalAlignment="Center" Margin="0,0,0,12"/>
                <TextBlock Text="暂无记录" FontSize="$($script:Md3Type.TitleSmall)" FontWeight="Medium" Foreground="$($t.onSurface)" HorizontalAlignment="Center"/>
                <TextBlock Text="新通知或复制内容会自动保存在这里" FontSize="$($script:Md3Type.BodySmall)" Foreground="$($t.onSurfaceVariant)" HorizontalAlignment="Center" Margin="0,4,0,0"/>
            </StackPanel>
        </Grid>

        <DockPanel Grid.Row="2" Margin="0,10,0,0">
            <Button Name="ClearBtn"
                    Style="{StaticResource Md3TextBtn}"
                    Content="清空记录"
                    DockPanel.Dock="Right"
                    Foreground="$($t.error)"/>
            <TextBlock Name="CountText"
                       Text=""
                       FontSize="$($script:Md3Type.LabelMedium)"
                       Typography.NumeralAlignment="Tabular"
                       Foreground="$($t.outline)"
                       VerticalAlignment="Center"
                       Margin="4,0,0,0"/>
        </DockPanel>
    </Grid>
</Window>
"@
    $hr = New-Object System.Xml.XmlNodeReader $hx
    $hw = [Windows.Markup.XamlReader]::Load($hr)
    $script:historyWindow = $hw

    $hw.Add_PreviewKeyDown({
        param($sender, $e)
        if ($e.Key -eq [System.Windows.Input.Key]::Tab) { $script:historyNavByTab = $true }
    })
    $hw.Add_PreviewMouseDown({
        $script:historyNavByTab = $false
        foreach ($cb in $script:historyChipButtons.Values) {
            $cb.BorderThickness = $script:histChipBorderZero
        }
    })

    $itemsList = $hw.FindName("ItemsList")
    # Single routed handler for all copy buttons inside virtualized cards
    $itemsList.AddHandler(
        [System.Windows.UIElement]::PreviewMouseLeftButtonDownEvent,
        [System.Windows.Input.MouseButtonEventHandler]{
            param($sender, $e)
            $dep = $e.OriginalSource
            while ($dep -and $dep -ne $sender) {
                if ($dep -is [System.Windows.Controls.Button]) {
                    $script:skipNextCardEdit = $true
                    return
                }
                $dep = [System.Windows.Media.VisualTreeHelper]::GetParent($dep)
            }
        }
    )
    $itemsList.AddHandler(
        [System.Windows.Controls.Primitives.ButtonBase]::ClickEvent,
        [System.Windows.RoutedEventHandler]{
            param($sender, $e)
            $btn = $e.OriginalSource -as [System.Windows.Controls.Button]
            if (-not $btn) { return }
            $e.Handled = $true
            try {
                $val = [string]$btn.Tag
                $script:suppressNextClipToast = $true
                $script:lastText = $val
                [System.Windows.Forms.Clipboard]::SetText($val)
                $btn.Content = (New-Md3IconElement -Name "check" -Size 17 -ColorRole "success")
                $btn.ToolTip = "已复制"
            } catch {}
        }
    )
    $itemsList.Add_MouseLeftButtonUp({
        param($sender, $e)
        if ($script:skipNextCardEdit) {
            $script:skipNextCardEdit = $false
            return
        }
        $dep = $e.OriginalSource
        while ($dep -and $dep -ne $sender) {
            $fe = $dep -as [System.Windows.FrameworkElement]
            if ($fe -and $fe.DataContext -is [Md3HistoryCardVm]) {
                Show-ClipboardEditor -InitialText $fe.DataContext.CopyText
                return
            }
            $dep = [System.Windows.Media.VisualTreeHelper]::GetParent($dep)
        }
    })

    $hw.FindName("ClearBtn").Add_Click({
        $script:historyList.Clear()
        $script:historyDirty = $true
        Save-History
        Refresh-HistoryView
    })
    $hw.Add_Closing({
        param($sender, $e)
        if ($sender.WindowState -eq [System.Windows.WindowState]::Normal) {
            Save-HistorySize -Width $sender.ActualWidth -Height $sender.ActualHeight
        }
        if (-not $script:isExiting) {
            $e.Cancel = $true
            $sender.Hide()
        }
    })
    $hw.Add_Closed({
        $script:historyWindow = $null
    })

    $hw.FindName("EmptyIconHost").Child = (New-Md3IconElement -Name "notifications" -Size 24 -ColorRole "onSurfaceVariant")
    if ($script:wpfIcon) { $hw.Icon = $script:wpfIcon }
    Refresh-HistoryView -SkipTabAnim
    if (-not $Prewarm) {
        $hw.Show()
    }
}

Load-History

# 初始化 Windows 通知中心监听（WinRT API，用于接管 KDE Connect 手机通知）
$notifListener = $null
$notifReady = $false
$seenNotifIds = New-Object 'System.Collections.Generic.HashSet[uint32]'
$notifStatusTip = ""

function Await-WinRt {
    param($WinRtTask, $ResultType)
    $asTask = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
        $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1'
    })[0].MakeGenericMethod($ResultType)
    $netTask = $asTask.Invoke($null, @($WinRtTask))
    $netTask.Wait(3000) | Out-Null
    return $netTask.Result
}

try {
    Add-Type -AssemblyName System.Runtime.WindowsRuntime
    [void][Windows.UI.Notifications.Management.UserNotificationListener, Windows.UI.Notifications, ContentType = WindowsRuntime]
    [void][Windows.UI.Notifications.Management.UserNotificationListenerAccessStatus, Windows.UI.Notifications, ContentType = WindowsRuntime]
    [void][Windows.UI.Notifications.NotificationKinds, Windows.UI.Notifications, ContentType = WindowsRuntime]
    [void][Windows.UI.Notifications.UserNotification, Windows.UI.Notifications, ContentType = WindowsRuntime]
    [void][Windows.UI.Notifications.KnownNotificationBindings, Windows.UI.Notifications, ContentType = WindowsRuntime]

    $notifListener = [Windows.UI.Notifications.Management.UserNotificationListener]::Current
    $accessOp = $notifListener.RequestAccessAsync()
    $accessStatus = Await-WinRt -WinRtTask $accessOp -ResultType ([Windows.UI.Notifications.Management.UserNotificationListenerAccessStatus])

    if ($accessStatus -eq [Windows.UI.Notifications.Management.UserNotificationListenerAccessStatus]::Allowed) {
        $notifReady = $true
        $initOp = $notifListener.GetNotificationsAsync([Windows.UI.Notifications.NotificationKinds]::Toast)
        $initList = Await-WinRt -WinRtTask $initOp -ResultType ([System.Collections.Generic.IReadOnlyList[Windows.UI.Notifications.UserNotification]])
        if ($initList) {
            foreach ($n in $initList) {
                [void]$seenNotifIds.Add($n.Id)
            }
        }
    } else {
        $notifStatusTip = "未获通知读取权限（剪贴板仍正常）"
    }
} catch {
    $notifStatusTip = "通知监听初始化失败（剪贴板仍正常）"
}

$clipPaused = $false
$notifPaused = $false
$lastText = ""
try {
    if ([System.Windows.Forms.Clipboard]::ContainsText()) {
        $lastText = [System.Windows.Forms.Clipboard]::GetText()
    }
} catch {}

function Close-AllToasts {
    $snapshot = @($script:activeToasts)
    foreach ($t in $snapshot) {
        Dismiss-Toast -Toast $t -Instant
    }
}

# 托盘图标 + 右键菜单
$notify = New-Object System.Windows.Forms.NotifyIcon
$notify.Icon = if ($script:trayIconObj) { $script:trayIconObj } else { [System.Drawing.SystemIcons]::Information }
$notify.Text = "MD3 剪贴板与手机通知"
$notify.Visible = $true

$menu = New-Object System.Windows.Forms.ContextMenuStrip
$sysMenuFont = Get-Md3MenuFont
if ($sysMenuFont) { $menu.Font = $sysMenuFont }

$historyItem = New-Object System.Windows.Forms.ToolStripMenuItem("查看通知记录")
$historyItem.Font = New-Object System.Drawing.Font($historyItem.Font, [System.Drawing.FontStyle]::Bold)
$historyItem.Add_Click({ Show-HistoryWindow })
$scrcpyItem = New-Object System.Windows.Forms.ToolStripMenuItem("打开手机投屏")
$scrcpyItem.Add_Click({ Open-PhoneScrcpy })
$notify.Add_MouseClick({
    param($sender, $e)
    if ($e.Button -eq [System.Windows.Forms.MouseButtons]::Left) {
        Show-HistoryWindow
    }
})

$pauseClipItem = New-Object System.Windows.Forms.ToolStripMenuItem("暂停剪贴板通知")
$pauseClipItem.Add_Click({
    $script:clipPaused = -not $script:clipPaused
    $pauseClipItem.Text = if ($script:clipPaused) { "恢复剪贴板通知" } else { "暂停剪贴板通知" }
})

$pauseNotifItem = New-Object System.Windows.Forms.ToolStripMenuItem("暂停手机通知")
$pauseNotifItem.Add_Click({
    $script:notifPaused = -not $script:notifPaused
    $pauseNotifItem.Text = if ($script:notifPaused) { "恢复手机通知" } else { "暂停手机通知" }
})

$muteSoundItem = New-Object System.Windows.Forms.ToolStripMenuItem("静音提示音")
$muteSoundItem.Add_Click({
    $script:soundMuted = -not $script:soundMuted
    $muteSoundItem.Text = if ($script:soundMuted) { "开启提示音" } else { "静音提示音" }
})

$testSeq = 0
$testNotifItem = New-Object System.Windows.Forms.ToolStripMenuItem("测试手机通知卡片")
$testNotifItem.Add_Click({
    $script:testSeq++
    Show-Md3Toast -Title "手机通知 · 测试 #$($script:testSeq)" -Body "连点可查看 MD3 堆叠上推与平滑滑入动画" -Kind "notif" -DurationMs $NotifDisplayMs
})

$restartItem = New-Object System.Windows.Forms.ToolStripMenuItem("重启脚本")
$restartItem.Add_Click({
    $scriptPath = $script:MyInvocation.MyCommand.Path
    if (-not $scriptPath) { $scriptPath = $PSCommandPath }
    $pollTimer.Stop()
    $notifTimer.Stop()
    $notify.Visible = $false
    $notify.Dispose()
    $script:isExiting = $true
    if ($script:historyWindow) { try { $script:historyWindow.Close() } catch {} }
    Close-AllToasts
    if ($scriptPath) {
        $vbsPath = Join-Path (Split-Path -Parent $scriptPath) "run_hidden.vbs"
        if (Test-Path -LiteralPath $vbsPath) {
            Start-Process -FilePath "wscript.exe" -ArgumentList "`"$vbsPath`""
        } else {
            Start-Process -FilePath "powershell.exe" -ArgumentList @("-STA", "-NoProfile", "-WindowStyle", "Hidden", "-ExecutionPolicy", "Bypass", "-File", "`"$scriptPath`"") -WindowStyle Hidden
        }
    }
    $app.Shutdown()
})

$exitItem = New-Object System.Windows.Forms.ToolStripMenuItem("退出")
$exitItem.Add_Click({
    $pollTimer.Stop()
    $notifTimer.Stop()
    $notify.Visible = $false
    $notify.Dispose()
    $script:isExiting = $true
    if ($script:historyWindow) { try { $script:historyWindow.Close() } catch {} }
    Close-AllToasts
    $app.Shutdown()
})

[void]$menu.Items.Add($historyItem)
[void]$menu.Items.Add($scrcpyItem)
[void]$menu.Items.Add((New-Object System.Windows.Forms.ToolStripSeparator))
[void]$menu.Items.Add($pauseClipItem)
[void]$menu.Items.Add($pauseNotifItem)
[void]$menu.Items.Add($muteSoundItem)
[void]$menu.Items.Add($testNotifItem)
[void]$menu.Items.Add((New-Object System.Windows.Forms.ToolStripSeparator))
[void]$menu.Items.Add($restartItem)
[void]$menu.Items.Add($exitItem)
$notify.ContextMenuStrip = $menu

# 轮询剪贴板变化（400ms）
$pollTimer = New-Object System.Windows.Threading.DispatcherTimer
$pollTimer.Interval = [TimeSpan]::FromMilliseconds(400)
$pollTimer.Add_Tick({
    if ($script:clipPaused) { return }
    try {
        if ([System.Windows.Forms.Clipboard]::ContainsText()) {
            $text = [System.Windows.Forms.Clipboard]::GetText()
            if ($text -and $text -ne $script:lastText) {
                $script:lastText = $text
                $preview = ($text -replace "\r\n", "`n" -replace "(`n){3,}", "`n`n").Trim()
                if ($preview.Length -gt 260) {
                    $preview = $preview.Substring(0, 260) + "..."
                }
                if ($script:suppressNextClipToast) {
                    $script:suppressNextClipToast = $false
                } elseif ($preview) {
                    Add-HistoryItem -Kind "clip" -Title "剪贴板已更新" -Body $preview -FullText $text -Source "剪贴板"
                    Show-Md3Toast -Title "剪贴板已更新" -Body $preview -Kind "clip" -DurationMs $ClipDisplayMs -FullText $text
                }
            }
        }
    } catch {}
})
$pollTimer.Start()

# 轮询 Windows 通知中心里的 KDE Connect 新通知（700ms）
$notifTimer = New-Object System.Windows.Threading.DispatcherTimer
$notifTimer.Interval = [TimeSpan]::FromMilliseconds(700)
$notifTimer.Add_Tick({
    if ($script:notifPaused -or -not $script:notifReady) { return }
    try {
        $listOp = $script:notifListener.GetNotificationsAsync([Windows.UI.Notifications.NotificationKinds]::Toast)
        $list = Await-WinRt -WinRtTask $listOp -ResultType ([System.Collections.Generic.IReadOnlyList[Windows.UI.Notifications.UserNotification]])
        if (-not $list) { return }

        foreach ($n in $list) {
            if ($script:seenNotifIds.Contains($n.Id)) { continue }
            [void]$script:seenNotifIds.Add($n.Id)

            $appName = ""
            try { $appName = $n.AppInfo.DisplayInfo.DisplayName } catch {}
            $watchedPattern = ($WatchedApps | ForEach-Object { [regex]::Escape($_) }) -join "|"
            if (-not $appName -or $appName -notmatch $watchedPattern) { continue }

            $binding = $n.Notification.Visual.GetBinding([Windows.UI.Notifications.KnownNotificationBindings]::ToastGeneric)
            if (-not $binding) { continue }

            $texts = @($binding.GetTextElements() | ForEach-Object { $_.Text } | Where-Object { $_ })
            if ($texts.Count -eq 0) { continue }

            $nTitle = if ($texts.Count -ge 1) { $texts[0] } else { "手机通知" }
            $nBody = if ($texts.Count -ge 2) { ($texts[1..($texts.Count - 1)] -join " · ") } else { "" }
            $nBody = ($nBody -replace "\r\n", "`n" -replace "(`n){3,}", "`n`n").Trim()
            if ($nBody.Length -gt 360) {
                $nBody = $nBody.Substring(0, 360) + "..."
            }

            Add-HistoryItem -Kind "notif" -Title $nTitle -Body $nBody -FullText $nBody -Source $appName
            Show-Md3Toast -Title $nTitle -Body $nBody -Kind "notif" -DurationMs $NotifDisplayMs -SourceApp $appName
        }
    } catch {}
})
$notifTimer.Start()

$startupBody = if ($notifReady) { "剪贴板 1.5s + 手机通知 3s 均已就绪" } elseif ($notifStatusTip) { $notifStatusTip } else { "已启动" }
Show-Md3Toast -Title "MD3 通知卡片" -Body $startupBody -Kind "clip" -DurationMs 2200 -Silent

$prewarmTimer = New-Object System.Windows.Threading.DispatcherTimer
$prewarmTimer.Interval = [TimeSpan]::FromMilliseconds(1500)
$prewarmTimer.Add_Tick({
    $prewarmTimer.Stop()
    try {
        if (-not $script:historyWindow) {
            Show-HistoryWindow -Prewarm
        }
    } catch {}
})
$prewarmTimer.Start()

[void]$app.Run()
