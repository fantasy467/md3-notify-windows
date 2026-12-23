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
$SendSuccessMs     = 2600
$DeviceId          = ""
$DeviceLabel       = "My Phone"
$PhoneScrcpyEnabled = $true
$ScrcpyExePath      = ""
$ScrcpyArgs         = "--turn-screen-off --stay-awake --no-audio --no-clipboard-autosync --window-height=1080"
$ScrcpySerial       = ""
$AutoOpenScrcpy     = $true
$ToggleHotkey       = "Alt+."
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
        if ($null -ne $cfg.ScrcpySerial)       { $ScrcpySerial       = [string]$cfg.ScrcpySerial }
        if ($null -ne $cfg.AutoOpenScrcpy)     { $AutoOpenScrcpy     = [bool]$cfg.AutoOpenScrcpy }
        if ($null -ne $cfg.ToggleHotkey)       { $ToggleHotkey       = [string]$cfg.ToggleHotkey }
        if ($null -ne $cfg.SendSuccessMs)      { $SendSuccessMs      = [int]$cfg.SendSuccessMs }
        if ($null -ne $cfg.DeviceId)           { $DeviceId           = [string]$cfg.DeviceId }
        if ($null -ne $cfg.DeviceLabel)        { $DeviceLabel        = [string]$cfg.DeviceLabel }
        if ($null -ne $cfg.MaxStackedToasts)   { $MaxStackedToasts   = [int]$cfg.MaxStackedToasts }
        if ($null -ne $cfg.ToastGapPx)         { $ToastGapPx         = [int]$cfg.ToastGapPx }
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

    [DllImport("user32.dll")]
    public static extern bool IsWindow(IntPtr hWnd);

    [DllImport("user32.dll")]
    public static extern bool IsWindowVisible(IntPtr hWnd);

    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool DestroyIcon(IntPtr hIcon);

    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool RegisterHotKey(IntPtr hWnd, int id, uint fsModifiers, uint vk);

    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool UnregisterHotKey(IntPtr hWnd, int id);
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
$script:crashLogPath = Join-Path $PSScriptRoot "crash.log"
function Write-CrashLog {
    param([string]$Tag, $Ex)
    try {
        $msg = if ($Ex) { "$($Ex.GetType().FullName): $($Ex.Message)`r`n$($Ex.StackTrace)" } else { "Unknown error" }
        $line = "[$(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')] [$Tag] $msg`r`n---`r`n"
        [System.IO.File]::AppendAllText($script:crashLogPath, $line, [System.Text.Encoding]::UTF8)
    } catch {}
}
$app.Add_DispatcherUnhandledException({
    param($sender, $e)
    Write-CrashLog -Tag "Dispatcher" -Ex $e.Exception
    $e.Handled = $true
})
[System.AppDomain]::CurrentDomain.add_UnhandledException({
    param($sender, $e)
    Write-CrashLog -Tag "AppDomain" -Ex ($e.ExceptionObject -as [Exception])
})

# 加载自定义 MD3 图标（同目录 app_icon.ico）
$AppIconPath = Join-Path $PSScriptRoot "app_icon.ico"
$AppIconHiddenPath = Join-Path $PSScriptRoot "app_icon_hidden.ico"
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

function Get-AdbOnlineDevices {
    param([string]$ScrcpyExe)
    $result = New-Object 'System.Collections.Generic.List[object]'
    $adbExe = Join-Path (Split-Path -Parent $ScrcpyExe) "adb.exe"
    if (-not (Test-Path -LiteralPath $adbExe -PathType Leaf)) { return $result }
    try {
        $psi = New-Object System.Diagnostics.ProcessStartInfo
        $psi.FileName = $adbExe
        $psi.Arguments = "devices -l"
        $psi.UseShellExecute = $false
        $psi.CreateNoWindow = $true
        $psi.RedirectStandardOutput = $true
        $psi.RedirectStandardError = $true
        $pr = [System.Diagnostics.Process]::Start($psi)
        $out = $pr.StandardOutput.ReadToEnd()
        $pr.WaitForExit(3000) | Out-Null
        foreach ($line in ($out -split "`r?`n")) {
            $ln = $line.Trim()
            if (-not $ln -or $ln.StartsWith("List of devices") -or $ln.StartsWith("*")) { continue }
            if ($ln -match '^(\S+)\s+device\b(.*)$') {
                $serial = $matches[1]
                $rest = $matches[2]
                $model = ""
                if ($rest -match 'model:(\S+)') { $model = ($matches[1] -replace "_", " ") }
                $connType = if ($serial -match ':|_adb-tls-connect') { "无线" } else { "USB" }
                $label = if ($model) { "$model ($connType)" } else { "$serial ($connType)" }
                [void]$result.Add([pscustomobject]@{
                    Serial   = $serial
                    Model    = $model
                    ConnType = $connType
                    Label    = $label
                })
            }
        }
    } catch {}
    return $result
}

function Write-ScrcpyLog {
    param([string]$Message)
    try {
        $logPath = Join-Path $PSScriptRoot "scrcpy_error.log"
        $line = "[$(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')] $Message`r`n"
        [System.IO.File]::AppendAllText($logPath, $line, [System.Text.Encoding]::UTF8)
    } catch {}
}

function Start-ScrcpyProcess {
    param(
        [string]$Exe,
        [string]$ExtraArgs = ""
    )
    $workDir = Split-Path -Parent $Exe
    $argList = $ExtraArgs.Trim()
    try {
        # Launch via ProcessStartInfo with CreateNoWindow=true and NO redirected pipes
        # so scrcpy SDL2 GUI window opens normally and can never deadlock on pipe buffers
        $psi = New-Object System.Diagnostics.ProcessStartInfo
        $psi.FileName = $Exe
        $psi.Arguments = $argList
        $psi.WorkingDirectory = $workDir
        $psi.UseShellExecute = $false
        $psi.CreateNoWindow = $true
        $psi.RedirectStandardError = $false
        $psi.RedirectStandardOutput = $false

        Write-ScrcpyLog "START: $Exe $argList"
        $proc = [System.Diagnostics.Process]::Start($psi)
        if (-not $proc) {
            Write-ScrcpyLog "FAILED: Process.Start returned null"
            Show-Md3Toast -Title "启动 scrcpy 失败" -Body $Exe -Kind "notif" -DurationMs 3500 -Silent
            return
        }

        $chkTimer = New-Object System.Windows.Threading.DispatcherTimer
        $chkTimer.Interval = [TimeSpan]::FromMilliseconds(2000)
        $chkTimer.Tag = [pscustomobject]@{ Proc = $proc; Exe = $Exe; Args = $argList }
        $chkTimer.Add_Tick({
            param($sender, $e)
            $sender.Stop()
            try {
                $pr = $sender.Tag.Proc
                if ($pr -and $pr.HasExited -and $pr.ExitCode -ne 0) {
                    Write-ScrcpyLog "EXITED: code=$($pr.ExitCode) args=$($sender.Tag.Args)"
                    Show-Md3Toast -Title "投屏启动失败" -Body "scrcpy 异常退出（代码 $($pr.ExitCode)），详见 scrcpy_error.log" -Kind "notif" -DurationMs 4000 -Silent
                }
            } catch {}
        })
        $chkTimer.Start()
    } catch {
        Write-ScrcpyLog "EXCEPTION: $($_.Exception.Message)"
        Show-Md3Toast -Title "投屏启动异常" -Body $_.Exception.Message -Kind "notif" -DurationMs 4000 -Silent
    }
}

function Show-ScrcpyDevicePicker {
    param(
        [string]$Exe,
        $Devices,
        [string]$BaseArgs = ""
    )
    Sync-Md3Brushes
    $t = $script:Md3Theme
    $md3ResXml = Get-Md3ResourcesXml
    [xml]$px = @"
<Window xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
        xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
        Title="选择要投屏的手机"
        Width="340" SizeToContent="Height"
        ResizeMode="NoResize"
        WindowStartupLocation="CenterScreen"
        Background="$($t.surfaceContainer)"
        FontFamily="$Md3FontFamily"
        TextOptions.TextFormattingMode="Ideal"
        TextOptions.TextRenderingMode="ClearType"
        UseLayoutRounding="True">
    <Window.Resources>
$md3ResXml
    </Window.Resources>
    <StackPanel Margin="18,16,18,16">
        <TextBlock Text="检测到多台设备，请选择要投屏的手机"
                   FontSize="$($script:Md3Type.TitleSmall)"
                   FontWeight="Medium"
                   Foreground="$($t.onSurface)"
                   Margin="2,0,0,12"/>
        <StackPanel Name="DeviceListPanel"/>
    </StackPanel>
</Window>
"@
    $pr = New-Object System.Xml.XmlNodeReader $px
    $pw = [Windows.Markup.XamlReader]::Load($pr)
    if ($script:wpfIcon) { $pw.Icon = $script:wpfIcon }
    $panel = $pw.FindName("DeviceListPanel")
    $cardBg = Get-Md3Brush "surfaceContainerLowest"
    $cardHover = Get-Md3Brush "surfaceContainerHigh"
    $bdBrush = Get-Md3Brush "outlineVariant"
    $fgMain = Get-Md3Brush "onSurface"
    $fgSub = Get-Md3Brush "onSurfaceVariant"

    foreach ($dev in $Devices) {
        $btn = New-Object System.Windows.Controls.Border
        $btn.Background = $cardBg
        $btn.BorderBrush = $bdBrush
        $btn.BorderThickness = New-Object System.Windows.Thickness(1)
        $btn.CornerRadius = New-Object System.Windows.CornerRadius(14)
        $btn.Padding = New-Object System.Windows.Thickness(14, 10, 14, 10)
        $btn.Margin = New-Object System.Windows.Thickness(0, 0, 0, 8)
        $btn.Cursor = [System.Windows.Input.Cursors]::Hand
        $btn.Tag = [pscustomobject]@{
            Win    = $pw
            Exe    = $Exe
            Serial = $dev.Serial
            Args   = $BaseArgs
            Bg     = $cardBg
            Hover  = $cardHover
        }
        $sp = New-Object System.Windows.Controls.StackPanel
        $t1 = New-Object System.Windows.Controls.TextBlock
        $t1.Text = $dev.Label
        $t1.FontSize = $script:Md3Type.BodyMedium
        $t1.FontWeight = [System.Windows.FontWeights]::Medium
        $t1.Foreground = $fgMain
        $t2 = New-Object System.Windows.Controls.TextBlock
        $t2.Text = $dev.Serial
        $t2.FontSize = $script:Md3Type.LabelMedium
        $t2.Foreground = $fgSub
        [System.Windows.Documents.Typography]::SetNumeralAlignment($t2, [System.Windows.FontNumeralAlignment]::Tabular)
        [void]$sp.Children.Add($t1)
        [void]$sp.Children.Add($t2)
        $btn.Child = $sp
        $btn.Add_MouseEnter({ param($s, $e) $s.Background = $s.Tag.Hover })
        $btn.Add_MouseLeave({ param($s, $e) $s.Background = $s.Tag.Bg })
        $btn.Add_MouseLeftButtonUp({
            param($s, $e)
            try {
                $ctx = $s.Tag
                $ctx.Win.Close()
                $extra = if ($ctx.Args) { "-s `"$($ctx.Serial)`" $($ctx.Args)" } else { "-s `"$($ctx.Serial)`"" }
                Start-ScrcpyProcess -Exe $ctx.Exe -ExtraArgs $extra
            } catch {
                Write-ScrcpyLog "PICKER_CLICK_ERR: $($_.Exception.Message)"
                Show-Md3Toast -Title "投屏启动异常" -Body $_.Exception.Message -Kind "notif" -DurationMs 4000 -Silent
            }
        })
        [void]$panel.Children.Add($btn)
    }

    $pw.Add_KeyDown({
        param($s, $e)
        if ($e.Key -eq [System.Windows.Input.Key]::Escape) { $s.Close() }
    })
    $pw.Show()
    $pw.Activate() | Out-Null
}

$script:hiddenScrcpyByKey = @{}

function Get-ScrcpyTargetProcess {
    param([string]$Serial = "")
    try {
        $wmis = @(Get-CimInstance Win32_Process -Filter "Name='scrcpy.exe'" -ErrorAction SilentlyContinue)
        foreach ($w in $wmis) {
            if (-not $Serial -or ($w.CommandLine -and $w.CommandLine.Contains($Serial))) {
                $pr = Get-Process -Id $w.ProcessId -ErrorAction SilentlyContinue
                if ($pr) { return $pr }
            }
        }
    } catch {}
    return $null
}

$script:trayBadgeIconObj = $null
$script:trayBadgeHandle  = [IntPtr]::Zero

function Update-TrayScrcpyBadge {
    if (-not $script:notifyRef) { return }
    $hasHidden = $false
    foreach ($k in @($script:hiddenScrcpyByKey.Keys)) {
        $h = [IntPtr]$script:hiddenScrcpyByKey[$k]
        if ($h -ne [IntPtr]::Zero -and [NativeMethods]::IsWindow($h)) {
            $hasHidden = $true
        } else {
            $script:hiddenScrcpyByKey.Remove($k)
        }
    }
    if ($hasHidden) {
        if (-not $script:trayBadgeIconObj) {
            # Prefer pre-rendered multi-size app_icon_hidden.ico (simple green dot on original icon)
            if (Test-Path -LiteralPath $AppIconHiddenPath -PathType Leaf) {
                try {
                    $script:trayBadgeIconObj = New-Object System.Drawing.Icon($AppIconHiddenPath)
                } catch {}
            }
            # Fallback: draw simple green dot with white ring dynamically
            if (-not $script:trayBadgeIconObj) {
                try {
                    $sz = 64
                    $bmp = New-Object System.Drawing.Bitmap($sz, $sz, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
                    $g = [System.Drawing.Graphics]::FromImage($bmp)
                    $g.SmoothingMode     = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
                    $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
                    $g.PixelOffsetMode   = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
                    $g.Clear([System.Drawing.Color]::Transparent)
                    $baseIcon = if ($script:trayIconObj) { $script:trayIconObj } else { [System.Drawing.SystemIcons]::Information }
                    $g.DrawIcon($baseIcon, (New-Object System.Drawing.Rectangle(0, 0, $sz, $sz)))
                    $whiteBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::White)
                    $greenBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 34, 197, 94))
                    $g.FillEllipse($whiteBrush, 37, 37, 26, 26)
                    $g.FillEllipse($greenBrush, 41, 41, 18, 18)
                    $whiteBrush.Dispose()
                    $greenBrush.Dispose()
                    $g.Dispose()
                    $hIcon = $bmp.GetHicon()
                    $script:trayBadgeHandle = $hIcon
                    $script:trayBadgeIconObj = [System.Drawing.Icon]::FromHandle($hIcon)
                    $bmp.Dispose()
                } catch {}
            }
        }
        if ($script:trayBadgeIconObj) {
            $script:notifyRef.Icon = $script:trayBadgeIconObj
        }
        $hkHint = if ($script:ToggleHotkey) { "$($script:ToggleHotkey) 恢复" } else { "左键恢复" }
        $tipTxt = "MD3 通知卡片（投屏已隐藏，$hkHint）"
        if ($tipTxt.Length -gt 63) { $tipTxt = $tipTxt.Substring(0, 63) }
        $script:notifyRef.Text = $tipTxt
    } else {
        if ($script:trayIconObj) {
            $script:notifyRef.Icon = $script:trayIconObj
        }
        $script:notifyRef.Text = "MD3 通知卡片"
    }
}

function Restore-HiddenScrcpyForKey {
    param([string]$Key)
    if (-not $script:hiddenScrcpyByKey.ContainsKey($Key)) { return $false }
    $h = [IntPtr]$script:hiddenScrcpyByKey[$Key]
    if ($h -eq [IntPtr]::Zero -or -not [NativeMethods]::IsWindow($h)) {
        $script:hiddenScrcpyByKey.Remove($Key)
        return $false
    }
    [void][NativeMethods]::ShowWindow($h, 5) # SW_SHOW
    [void][NativeMethods]::ShowWindow($h, 9) # SW_RESTORE
    [void][NativeMethods]::SetForegroundWindow($h)
    $script:hiddenScrcpyByKey.Remove($Key)
    Update-TrayScrcpyBadge
    return $true
}

function Parse-HotkeySpec {
    param([string]$Spec)
    if ([string]::IsNullOrWhiteSpace($Spec)) { return $null }
    $mods = [uint32]0x4000 # MOD_NOREPEAT
    $vk = [uint32]0
    $parts = @($Spec -split '\+' | ForEach-Object { $_.Trim() } | Where-Object { $_ })
    foreach ($pt in $parts) {
        $u = $pt.ToUpperInvariant()
        switch ($u) {
            "ALT"   { $mods = $mods -bor 0x0001 }
            "CTRL"  { $mods = $mods -bor 0x0002 }
            "CONTROL" { $mods = $mods -bor 0x0002 }
            "SHIFT" { $mods = $mods -bor 0x0004 }
            "WIN"   { $mods = $mods -bor 0x0008 }
            "."     { $vk = 0xBE }
            "。"    { $vk = 0xBE }
            ","     { $vk = 0xBC }
            "，"    { $vk = 0xBC }
            ";"     { $vk = 0xBA }
            "/"     { $vk = 0xBF }
            "-"     { $vk = 0xBD }
            "="     { $vk = 0xBB }
            "["     { $vk = 0xDB }
            "]"     { $vk = 0xDD }
            "\"    { $vk = 0xDC }
            '`'     { $vk = 0xC0 }
            "SPACE" { $vk = 0x20 }
            "ESC"   { $vk = 0x1B }
            default {
                if ($u -match '^F([1-9]|1[0-2])$') {
                    $vk = [uint32](0x6F + [int]$matches[1])
                } elseif ($u.Length -eq 1 -and (($u[0] -ge 'A' -and $u[0] -le 'Z') -or ($u[0] -ge '0' -and $u[0] -le '9'))) {
                    $vk = [uint32][byte][char]$u[0]
                } else {
                    return $null
                }
            }
        }
    }
    if ($vk -eq 0 -or ($mods -band 0x000F) -eq 0) { return $null }
    return [pscustomobject]@{ Mods = $mods; Vk = $vk }
}

function Register-ToggleHotkey {
    param([string]$Spec, [switch]$NotifyOnFail)
    if (-not $script:hotkeySource) { return $false }
    try { [void][NativeMethods]::UnregisterHotKey($script:hotkeySource.Handle, $script:hotkeyId) } catch {}
    if ([string]::IsNullOrWhiteSpace($Spec)) { return $true }
    $parsed = Parse-HotkeySpec -Spec $Spec
    if (-not $parsed) {
        Write-ScrcpyLog "HOTKEY_INVALID: $Spec"
        if ($NotifyOnFail) {
            Show-Md3Toast -Title "快捷键格式无效" -Body "示例：Alt+. 或 Ctrl+Shift+M" -Kind "notif" -DurationMs 3500 -Silent
        }
        return $false
    }
    $ok = [NativeMethods]::RegisterHotKey($script:hotkeySource.Handle, $script:hotkeyId, $parsed.Mods, $parsed.Vk)
    if (-not $ok) {
        Write-ScrcpyLog "HOTKEY_WARN: $Spec register failed (possibly occupied)"
        if ($NotifyOnFail) {
            Show-Md3Toast -Title "快捷键被占用" -Body "$Spec 注册失败，请换一个组合" -Kind "notif" -DurationMs 3500 -Silent
        }
        return $false
    }
    return $true
}

function Restore-AllHiddenScrcpy {
    $keys = @($script:hiddenScrcpyByKey.Keys)
    foreach ($k in $keys) {
        [void](Restore-HiddenScrcpyForKey -Key $k)
    }
}

function Focus-ScrcpyForSerial {
    param([string]$Serial)
    if (-not $Serial) { return $false }
    if (Restore-HiddenScrcpyForKey -Key $Serial) { return $true }
    try {
        $pr = Get-ScrcpyTargetProcess -Serial $Serial
        if ($pr -and $pr.MainWindowHandle -ne [IntPtr]::Zero) {
            [void][NativeMethods]::ShowWindow($pr.MainWindowHandle, 9)
            [void][NativeMethods]::SetForegroundWindow($pr.MainWindowHandle)
            return $true
        }
    } catch {}
    return $false
}

function Toggle-PhoneScrcpy {
    if (-not $PhoneScrcpyEnabled) { return }
    $key = if ($script:ScrcpySerial) { $script:ScrcpySerial } else { "__default__" }
    # If hidden in tray, restore immediately (zero reconnect delay!)
    if (Restore-HiddenScrcpyForKey -Key $key) { return }
    # If running & visible, hide to tray (keeps connection alive & removes taskbar button)
    $pr = Get-ScrcpyTargetProcess -Serial $script:ScrcpySerial
    if ($pr -and $pr.MainWindowHandle -ne [IntPtr]::Zero -and [NativeMethods]::IsWindowVisible($pr.MainWindowHandle)) {
        $script:hiddenScrcpyByKey[$key] = $pr.MainWindowHandle
        [void][NativeMethods]::ShowWindow($pr.MainWindowHandle, 0) # SW_HIDE
        Update-TrayScrcpyBadge
        return
    }
    # Not running yet -> launch normally
    Open-PhoneScrcpy
}

function Open-ScrcpyForSerial {
    param([string]$Serial)
    if (-not $PhoneScrcpyEnabled -or -not $Serial) { return }
    $exe = Resolve-ScrcpyExe
    if (-not $exe) {
        Show-Md3Toast -Title "未找到 scrcpy" -Body "请使用最新安装包，或将 scrcpy-win64 解压至 D:\MD3Notify\scrcpy\" -Kind "notif" -DurationMs 3500 -Silent
        return
    }
    if (Focus-ScrcpyForSerial -Serial $Serial) { return }
    $baseArgs = if ([string]::IsNullOrWhiteSpace($ScrcpyArgs)) { "" } else { $ScrcpyArgs.Trim() }
    $extra = if ($baseArgs) { "-s `"$Serial`" $baseArgs" } else { "-s `"$Serial`"" }
    Start-ScrcpyProcess -Exe $exe -ExtraArgs $extra
}

function Open-PhoneScrcpy {
    if (-not $PhoneScrcpyEnabled) { return }
    try {
        $exe = Resolve-ScrcpyExe
        if (-not $exe) {
            Show-Md3Toast -Title "未找到 scrcpy" -Body "请使用最新安装包，或将 scrcpy-win64 解压至 D:\MD3Notify\scrcpy\" -Kind "notif" -DurationMs 3500 -Silent
            return
        }
        $baseArgs = if ([string]::IsNullOrWhiteSpace($ScrcpyArgs)) { "" } else { $ScrcpyArgs.Trim() }
        if ($baseArgs -match '(^|\s)(-s|--serial|-d|-e)(\s|=|$)') {
            Start-ScrcpyProcess -Exe $exe -ExtraArgs $baseArgs
            return
        }
        $devices = @(Get-AdbOnlineDevices -ScrcpyExe $exe)
        if ($devices.Count -eq 0) {
            Show-Md3Toast -Title "未检测到手机" -Body "请检查 USB 或无线调试连接是否已授权" -Kind "notif" -DurationMs 3500 -Silent
            return
        }
        # If Primary Phone (ScrcpySerial) is configured, ONLY open/focus the primary phone
        if ($ScrcpySerial) {
            $match = $devices | Where-Object { $_.Serial -eq $ScrcpySerial } | Select-Object -First 1
            if (-not $match) {
                Show-Md3Toast -Title "主力机未连接" -Body "当前未检测到主力机 ($ScrcpySerial)，可在托盘「投屏指定设备」手动打开其他手机" -Kind "notif" -DurationMs 3500 -Silent
                return
            }
            Open-ScrcpyForSerial -Serial $ScrcpySerial
            return
        }
        # 1-click: open ALL connected phones not yet running (or focus if all are already open)
        $launchedAny = $false
        foreach ($d in $devices) {
            $ser = [string]$d.Serial
            if (Test-ScrcpyRunningForSerial -Serial $ser) { continue }
            $launchedAny = $true
            $extra = if ($baseArgs) { "-s `"$ser`" $baseArgs" } else { "-s `"$ser`"" }
            Start-ScrcpyProcess -Exe $exe -ExtraArgs $extra
            if ($devices.Count -gt 1) { Start-Sleep -Milliseconds 300 }
        }
        if (-not $launchedAny) {
            $procs = @(Get-Process -Name "scrcpy" -ErrorAction SilentlyContinue)
            foreach ($pr in $procs) {
                if ($pr.MainWindowHandle -ne [IntPtr]::Zero) {
                    [void][NativeMethods]::ShowWindow($pr.MainWindowHandle, 9)
                    [void][NativeMethods]::SetForegroundWindow($pr.MainWindowHandle)
                }
            }
        }
    } catch {
        Write-ScrcpyLog "OPEN_ERR: $($_.Exception.Message)"
        Show-Md3Toast -Title "投屏启动异常" -Body $_.Exception.Message -Kind "notif" -DurationMs 4000 -Silent
    }
}

$script:autoOpenedSerials = New-Object 'System.Collections.Generic.HashSet[string]'

function Test-ScrcpyRunningForSerial {
    param([string]$Serial)
    if (-not $Serial) { return $false }
    try {
        $procs = @(Get-CimInstance Win32_Process -Filter "Name='scrcpy.exe'" -ErrorAction SilentlyContinue)
        foreach ($pr in $procs) {
            if ($pr.CommandLine -and $pr.CommandLine.Contains($Serial)) {
                return $true
            }
        }
    } catch {}
    return $false
}

function Invoke-AutoOpenScrcpy {
    if (-not $PhoneScrcpyEnabled -or -not $AutoOpenScrcpy) { return }
    $exe = Resolve-ScrcpyExe
    if (-not $exe) { return }
    $devices = @(Get-AdbOnlineDevices -ScrcpyExe $exe)
    $onlineSet = New-Object 'System.Collections.Generic.HashSet[string]'
    foreach ($d in $devices) {
        [void]$onlineSet.Add([string]$d.Serial)
    }
    # Remove disconnected serials so replugging will auto-open again
    $toRemove = @($script:autoOpenedSerials | Where-Object { -not $onlineSet.Contains($_) })
    foreach ($r in $toRemove) {
        [void]$script:autoOpenedSerials.Remove($r)
    }
    if ($devices.Count -eq 0) { return }

    $baseArgs = if ([string]::IsNullOrWhiteSpace($ScrcpyArgs)) { "" } else { $ScrcpyArgs.Trim() }
    $targets = if ($ScrcpySerial) {
        @($devices | Where-Object { $_.Serial -eq $ScrcpySerial })
    } else {
        $devices
    }
    foreach ($d in $targets) {
        $ser = [string]$d.Serial
        if ($script:autoOpenedSerials.Contains($ser)) { continue }
        [void]$script:autoOpenedSerials.Add($ser)
        if (Test-ScrcpyRunningForSerial -Serial $ser) { continue }
        $extra = if ($baseArgs) { "-s `"$ser`" $baseArgs" } else { "-s `"$ser`"" }
        Start-ScrcpyProcess -Exe $exe -ExtraArgs $extra
        Start-Sleep -Milliseconds 350
    }
}

function Save-Md3ConfigDict {
    param([hashtable]$Updates)
    try {
        $obj = $null
        if (Test-Path -LiteralPath $cfgFile -PathType Leaf) {
            $raw = [System.IO.File]::ReadAllText($cfgFile, [System.Text.Encoding]::UTF8).TrimStart([char]0xFEFF)
            if (-not [string]::IsNullOrWhiteSpace($raw)) {
                $obj = $raw | ConvertFrom-Json
            }
        }
        if ($null -eq $obj) {
            $obj = [pscustomobject]@{}
        }
        foreach ($k in $Updates.Keys) {
            $v = $Updates[$k]
            if ($obj.PSObject.Properties[$k]) {
                $obj.$k = $v
            } else {
                $obj | Add-Member -NotePropertyName $k -NotePropertyValue $v
            }
        }
        $json = $obj | ConvertTo-Json -Depth 6
        [System.IO.File]::WriteAllText($cfgFile, $json, (New-Object System.Text.UTF8Encoding($false)))
    } catch {
        Show-Md3Toast -Title "保存配置失败" -Body $_.Exception.Message -Kind "notif" -DurationMs 3500 -Silent
    }
}

function Save-ScrcpyConfigToFile {
    param(
        [bool]$AutoOpen,
        [string]$ArgsString,
        [string]$Serial = ""
    )
    $script:AutoOpenScrcpy = $AutoOpen
    $script:ScrcpyArgs = $ArgsString
    $script:ScrcpySerial = $Serial
    if ($script:autoScrcpyItem) {
        $script:autoScrcpyItem.Checked = $AutoOpen
    }
    Save-Md3ConfigDict -Updates @{
        "AutoOpenScrcpy" = $AutoOpen
        "ScrcpyArgs"     = $ArgsString
        "ScrcpySerial"   = $Serial
    }
}

function Parse-ScrcpyArgsState {
    param([string]$ArgsString)
    $s = if ($ArgsString) { $ArgsString } else { "" }

    $getVal = {
        param([string]$Pattern)
        if ($s -match $Pattern) { return $matches[1] }
        return ""
    }

    $height      = & $getVal '--window-height=(\d+)'
    $winTitle    = & $getVal '--window-title="([^"]*)"'
    if (-not $winTitle) { $winTitle = & $getVal '--window-title=(\S+)' }
    $maxSize     = & $getVal '--max-size=(\d+)'
    $fps         = & $getVal '--max-fps=(\d+)'
    $bitRate     = & $getVal '--video-bit-rate=(\S+)'
    $videoCodec  = & $getVal '--video-codec=(\S+)'
    $audioSource = & $getVal '--audio-source=(\S+)'
    $orientation = & $getVal '--display-orientation=(\d+)'
    $kbdMode     = & $getVal '--keyboard=(\S+)'
    $mouseMode   = & $getVal '--mouse=(\S+)'
    $shortcutMod = & $getVal '--shortcut-mod=(\S+)'

    $knownBoolFlags = @(
        "--turn-screen-off", "--stay-awake", "--power-off-on-close",
        "--no-audio", "--audio-dup", "--no-clipboard-autosync",
        "--window-borderless", "--always-on-top", "--fullscreen",
        "--disable-screensaver", "--show-touches", "--no-control",
        "--no-mouse-hover", "--no-power-on"
    )
    $extra = $s
    foreach ($fl in $knownBoolFlags) {
        $extra = $extra -replace ([regex]::Escape($fl) + '(?=\s|$)'), ''
    }
    foreach ($vp in @(
        '--window-height=\d+', '--window-title="[^"]*"', '--window-title=\S+',
        '--max-size=\d+', '--max-fps=\d+', '--video-bit-rate=\S+',
        '--video-codec=\S+', '--audio-source=\S+', '--display-orientation=\d+',
        '--keyboard=\S+', '--mouse=\S+', '--shortcut-mod=\S+'
    )) {
        $extra = $extra -replace $vp, ''
    }
    $extra = ($extra -replace '\s{2,}', ' ').Trim()

    return [pscustomobject]@{
        TurnScreenOff       = ($s -match '(^|\s)--turn-screen-off(\s|$)')
        StayAwake           = ($s -match '(^|\s)--stay-awake(\s|$)')
        PowerOffOnClose     = ($s -match '(^|\s)--power-off-on-close(\s|$)')
        AlwaysOnTop         = ($s -match '(^|\s)--always-on-top(\s|$)')
        Borderless          = ($s -match '(^|\s)--window-borderless(\s|$)')
        Fullscreen          = ($s -match '(^|\s)--fullscreen(\s|$)')
        DisableScreensaver  = ($s -match '(^|\s)--disable-screensaver(\s|$)')
        ShowTouches         = ($s -match '(^|\s)--show-touches(\s|$)')
        NoAudio             = ($s -match '(^|\s)--no-audio(\s|$)')
        AudioDup            = ($s -match '(^|\s)--audio-dup(\s|$)')
        NoClipboardAutosync = ($s -match '(^|\s)--no-clipboard-autosync(\s|$)')
        NoControl           = ($s -match '(^|\s)--no-control(\s|$)')
        NoMouseHover        = ($s -match '(^|\s)--no-mouse-hover(\s|$)')
        NoPowerOn           = ($s -match '(^|\s)--no-power-on(\s|$)')
        WindowHeight        = $height
        WindowTitle         = $winTitle
        MaxSize             = $maxSize
        MaxFps              = $fps
        VideoBitRate        = $bitRate
        VideoCodec          = $videoCodec
        AudioSource         = $audioSource
        Orientation         = $orientation
        KeyboardMode        = $kbdMode
        MouseMode           = $mouseMode
        ShortcutMod         = $shortcutMod
        ExtraArgs           = $extra
    }
}

function Set-ComboByTag {
    param($Combo, [string]$TagValue)
    if (-not $Combo) { return }
    for ($i = 0; $i -lt $Combo.Items.Count; $i++) {
        $item = $Combo.Items[$i]
        if ([string]$item.Tag -eq $TagValue) {
            $Combo.SelectedIndex = $i
            return
        }
    }
    $Combo.SelectedIndex = 0
}

function Show-SettingsWindow {
    if ($script:settingsWin -and $script:settingsWin.IsVisible) {
        $script:settingsWin.Activate() | Out-Null
        return
    }
    Sync-Md3Brushes
    $t = $script:Md3Theme
    $md3ResXml = Get-Md3ResourcesXml
    $st = Parse-ScrcpyArgsState -ArgsString $script:ScrcpyArgs

    $b = { param($v) if ($v) { "True" } else { "False" } }
    $esc = { param($v) [System.Security.SecurityElement]::Escape([string]$v) }
    $watchedText = ($WatchedApps -join "`n")

    [xml]$sx = @"
<Window xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
        xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
        Title="MD3 Notify 设置"
        Width="490" Height="590"
        MinWidth="440" MinHeight="500"
        ResizeMode="CanResizeWithGrip"
        WindowStartupLocation="CenterScreen"
        Background="$($t.surfaceContainer)"
        FontFamily="$Md3FontFamily"
        TextOptions.TextFormattingMode="Ideal"
        TextOptions.TextRenderingMode="ClearType"
        UseLayoutRounding="True">
    <Window.Resources>
$md3ResXml
        <Style x:Key="Md3Chk" TargetType="CheckBox">
            <Setter Property="Foreground" Value="$($t.onSurface)"/>
            <Setter Property="FontSize" Value="$($script:Md3Type.BodyMedium)"/>
            <Setter Property="Margin" Value="0,0,0,8"/>
            <Setter Property="VerticalContentAlignment" Value="Center"/>
            <Setter Property="Cursor" Value="Hand"/>
        </Style>
        <Style x:Key="Md3Input" TargetType="TextBox">
            <Setter Property="Background" Value="$($t.surfaceContainerLowest)"/>
            <Setter Property="Foreground" Value="$($t.onSurface)"/>
            <Setter Property="BorderBrush" Value="$($t.outlineVariant)"/>
            <Setter Property="BorderThickness" Value="1"/>
            <Setter Property="Padding" Value="10,6,10,6"/>
            <Setter Property="FontSize" Value="$($script:Md3Type.BodyMedium)"/>
        </Style>
        <Style x:Key="Md3Lbl" TargetType="TextBlock">
            <Setter Property="FontSize" Value="$($script:Md3Type.LabelMedium)"/>
            <Setter Property="Foreground" Value="$($t.onSurfaceVariant)"/>
            <Setter Property="Margin" Value="0,0,0,4"/>
        </Style>
        <Style x:Key="Md3Card" TargetType="Border">
            <Setter Property="Background" Value="$($t.surfaceContainerLowest)"/>
            <Setter Property="BorderBrush" Value="$($t.outlineVariant)"/>
            <Setter Property="BorderThickness" Value="1"/>
            <Setter Property="CornerRadius" Value="$($script:Md3Shape.Card)"/>
            <Setter Property="Padding" Value="16,13,16,10"/>
            <Setter Property="Margin" Value="0,0,0,10"/>
        </Style>
    </Window.Resources>

    <Grid Margin="18,14,18,14">
        <Grid.RowDefinitions>
            <RowDefinition Height="*"/>
            <RowDefinition Height="Auto"/>
        </Grid.RowDefinitions>

        <TabControl Grid.Row="0" Background="Transparent" BorderThickness="0" Padding="0,10,0,0">
            <TabItem Header="投屏">
                <ScrollViewer VerticalScrollBarVisibility="Auto" FocusVisualStyle="{x:Null}" Focusable="False" Padding="0,0,2,0">
                    <StackPanel>
                        <Border Style="{StaticResource Md3Card}">
                            <StackPanel>
                                <TextBlock Style="{StaticResource Md3Lbl}" Text="主力机（默认投屏与手机通知跳转只打开该设备）"/>
                                <ComboBox Name="CmbPrimary" FontSize="$($script:Md3Type.BodyMedium)" Padding="8,5" Margin="0,0,0,10"/>
                                <CheckBox Name="ChkScrcpyEn" Style="{StaticResource Md3Chk}" IsChecked="$(& $b $script:PhoneScrcpyEnabled)" Content="启用 scrcpy 投屏集成"/>
                                <CheckBox Name="ChkAutoOpen" Style="{StaticResource Md3Chk}" IsChecked="$(& $b $script:AutoOpenScrcpy)" Content="连接时自动投屏（设了主力机则只开主力机）"/>
                                <CheckBox Name="ChkTurnOff"  Style="{StaticResource Md3Chk}" IsChecked="$(& $b $st.TurnScreenOff)" Content="启动后熄灭手机屏幕 (--turn-screen-off)"/>
                                <CheckBox Name="ChkAwake"    Style="{StaticResource Md3Chk}" IsChecked="$(& $b $st.StayAwake)" Content="投屏期间保持不锁屏 (--stay-awake)"/>
                                <CheckBox Name="ChkPowOff"   Style="{StaticResource Md3Chk}" IsChecked="$(& $b $st.PowerOffOnClose)" Content="关闭窗口时锁屏手机 (--power-off-on-close)"/>
                                <CheckBox Name="ChkTop"      Style="{StaticResource Md3Chk}" IsChecked="$(& $b $st.AlwaysOnTop)" Content="投屏窗口置顶 (--always-on-top)"/>
                                <CheckBox Name="ChkBorder"   Style="{StaticResource Md3Chk}" IsChecked="$(& $b $st.Borderless)" Content="无边框窗口 (--window-borderless，按 Alt+F4 关闭)"/>
                                <CheckBox Name="ChkFull"     Style="{StaticResource Md3Chk}" IsChecked="$(& $b $st.Fullscreen)" Content="全屏启动 (--fullscreen)"/>
                                <CheckBox Name="ChkNoSaver"  Style="{StaticResource Md3Chk}" IsChecked="$(& $b $st.DisableScreensaver)" Content="禁用电脑屏保 (--disable-screensaver)"/>
                                <CheckBox Name="ChkTouches"  Style="{StaticResource Md3Chk}" IsChecked="$(& $b $st.ShowTouches)" Content="显示触摸圆点 (--show-touches)"/>
                            </StackPanel>
                        </Border>
                        <Border Style="{StaticResource Md3Card}" Padding="16,12,16,14">
                            <StackPanel>
                                <Grid Margin="0,0,0,10">
                                    <Grid.ColumnDefinitions>
                                        <ColumnDefinition Width="*"/>
                                        <ColumnDefinition Width="12"/>
                                        <ColumnDefinition Width="*"/>
                                    </Grid.ColumnDefinitions>
                                    <StackPanel Grid.Column="0">
                                        <TextBlock Style="{StaticResource Md3Lbl}" Text="窗口高度 (px，如 1080)"/>
                                        <TextBox Name="TxtHeight" Style="{StaticResource Md3Input}" Text="$(& $esc $st.WindowHeight)" Typography.NumeralAlignment="Tabular"/>
                                    </StackPanel>
                                    <StackPanel Grid.Column="2">
                                        <TextBlock Style="{StaticResource Md3Lbl}" Text="自定义窗口标题 (留空默认)"/>
                                        <TextBox Name="TxtTitle" Style="{StaticResource Md3Input}" Text="$(& $esc $st.WindowTitle)"/>
                                    </StackPanel>
                                </Grid>
                                <TextBlock Style="{StaticResource Md3Lbl}" Text="自定义 scrcpy.exe 路径 (留空优先使用内置 scrcpy\)"/>
                                <TextBox Name="TxtScrcpyExe" Style="{StaticResource Md3Input}" Text="$(& $esc $script:ScrcpyExePath)" Margin="0,0,0,10"/>
                                <TextBlock Style="{StaticResource Md3Lbl}" Text="显隐投屏全局快捷键 (如 Alt+. / Ctrl+Shift+M，留空禁用)"/>
                                <TextBox Name="TxtHotkey" Style="{StaticResource Md3Input}" Text="$(& $esc $script:ToggleHotkey)"/>
                            </StackPanel>
                        </Border>
                    </StackPanel>
                </ScrollViewer>
            </TabItem>

            <TabItem Header="画质与控制">
                <ScrollViewer VerticalScrollBarVisibility="Auto" FocusVisualStyle="{x:Null}" Focusable="False" Padding="0,0,2,0">
                    <StackPanel>
                        <Border Style="{StaticResource Md3Card}">
                            <StackPanel>
                                <CheckBox Name="ChkNoAudio"   Style="{StaticResource Md3Chk}" IsChecked="$(& $b $st.NoAudio)" Content="不转发手机音频 (--no-audio)"/>
                                <CheckBox Name="ChkAudioDup"  Style="{StaticResource Md3Chk}" IsChecked="$(& $b $st.AudioDup)" Content="音频复制：手机与电脑同时出声 (--audio-dup)"/>
                                <CheckBox Name="ChkNoClip"    Style="{StaticResource Md3Chk}" IsChecked="$(& $b $st.NoClipboardAutosync)" Content="关闭自带剪贴板同步 (--no-clipboard-autosync)"/>
                                <CheckBox Name="ChkNoControl" Style="{StaticResource Md3Chk}" IsChecked="$(& $b $st.NoControl)" Content="只读观看模式 (--no-control)"/>
                                <CheckBox Name="ChkNoHover"   Style="{StaticResource Md3Chk}" IsChecked="$(& $b $st.NoMouseHover)" Content="禁用鼠标悬停事件 (--no-mouse-hover)"/>
                                <CheckBox Name="ChkNoPowerOn" Style="{StaticResource Md3Chk}" IsChecked="$(& $b $st.NoPowerOn)" Content="启动时不唤醒手机 (--no-power-on)"/>
                            </StackPanel>
                        </Border>
                        <Border Style="{StaticResource Md3Card}" Padding="16,12,16,14">
                            <StackPanel>
                                <Grid Margin="0,0,0,10">
                                    <Grid.ColumnDefinitions>
                                        <ColumnDefinition Width="*"/>
                                        <ColumnDefinition Width="12"/>
                                        <ColumnDefinition Width="*"/>
                                    </Grid.ColumnDefinitions>
                                    <StackPanel Grid.Column="0">
                                        <TextBlock Style="{StaticResource Md3Lbl}" Text="最高分辨率 (--max-size)"/>
                                        <TextBox Name="TxtMaxSize" Style="{StaticResource Md3Input}" Text="$(& $esc $st.MaxSize)" Typography.NumeralAlignment="Tabular"/>
                                    </StackPanel>
                                    <StackPanel Grid.Column="2">
                                        <TextBlock Style="{StaticResource Md3Lbl}" Text="最高帧率 (--max-fps)"/>
                                        <TextBox Name="TxtFps" Style="{StaticResource Md3Input}" Text="$(& $esc $st.MaxFps)" Typography.NumeralAlignment="Tabular"/>
                                    </StackPanel>
                                </Grid>
                                <Grid Margin="0,0,0,10">
                                    <Grid.ColumnDefinitions>
                                        <ColumnDefinition Width="*"/>
                                        <ColumnDefinition Width="12"/>
                                        <ColumnDefinition Width="*"/>
                                    </Grid.ColumnDefinitions>
                                    <StackPanel Grid.Column="0">
                                        <TextBlock Style="{StaticResource Md3Lbl}" Text="视频码率 (如 8M / 12M)"/>
                                        <TextBox Name="TxtBitRate" Style="{StaticResource Md3Input}" Text="$(& $esc $st.VideoBitRate)"/>
                                    </StackPanel>
                                    <StackPanel Grid.Column="2">
                                        <TextBlock Style="{StaticResource Md3Lbl}" Text="视频编码 (--video-codec)"/>
                                        <ComboBox Name="CmbCodec" FontSize="$($script:Md3Type.BodyMedium)" Padding="8,5">
                                            <ComboBoxItem Tag="" Content="默认"/>
                                            <ComboBoxItem Tag="h264" Content="H.264"/>
                                            <ComboBoxItem Tag="h265" Content="H.265"/>
                                            <ComboBoxItem Tag="av1" Content="AV1"/>
                                        </ComboBox>
                                    </StackPanel>
                                </Grid>
                                <Grid Margin="0,0,0,10">
                                    <Grid.ColumnDefinitions>
                                        <ColumnDefinition Width="*"/>
                                        <ColumnDefinition Width="12"/>
                                        <ColumnDefinition Width="*"/>
                                    </Grid.ColumnDefinitions>
                                    <StackPanel Grid.Column="0">
                                        <TextBlock Style="{StaticResource Md3Lbl}" Text="音频来源 (--audio-source)"/>
                                        <ComboBox Name="CmbAudioSource" FontSize="$($script:Md3Type.BodyMedium)" Padding="8,5">
                                            <ComboBoxItem Tag="" Content="默认（设备输出）"/>
                                            <ComboBoxItem Tag="mic" Content="麦克风 (mic)"/>
                                        </ComboBox>
                                    </StackPanel>
                                    <StackPanel Grid.Column="2">
                                        <TextBlock Style="{StaticResource Md3Lbl}" Text="画面旋转 (--display-orientation)"/>
                                        <ComboBox Name="CmbOrient" FontSize="$($script:Md3Type.BodyMedium)" Padding="8,5">
                                            <ComboBoxItem Tag="" Content="自动"/>
                                            <ComboBoxItem Tag="0" Content="0°"/>
                                            <ComboBoxItem Tag="90" Content="90°"/>
                                            <ComboBoxItem Tag="180" Content="180°"/>
                                            <ComboBoxItem Tag="270" Content="270°"/>
                                        </ComboBox>
                                    </StackPanel>
                                </Grid>
                                <Grid Margin="0,0,0,10">
                                    <Grid.ColumnDefinitions>
                                        <ColumnDefinition Width="*"/>
                                        <ColumnDefinition Width="12"/>
                                        <ColumnDefinition Width="*"/>
                                    </Grid.ColumnDefinitions>
                                    <StackPanel Grid.Column="0">
                                        <TextBlock Style="{StaticResource Md3Lbl}" Text="键盘模式 (--keyboard)"/>
                                        <ComboBox Name="CmbKbd" FontSize="$($script:Md3Type.BodyMedium)" Padding="8,5">
                                            <ComboBoxItem Tag="" Content="默认 (sdk)"/>
                                            <ComboBoxItem Tag="uhid" Content="UHID"/>
                                            <ComboBoxItem Tag="aoa" Content="AOA (仅USB)"/>
                                            <ComboBoxItem Tag="disabled" Content="禁用"/>
                                        </ComboBox>
                                    </StackPanel>
                                    <StackPanel Grid.Column="2">
                                        <TextBlock Style="{StaticResource Md3Lbl}" Text="鼠标模式 (--mouse)"/>
                                        <ComboBox Name="CmbMouse" FontSize="$($script:Md3Type.BodyMedium)" Padding="8,5">
                                            <ComboBoxItem Tag="" Content="默认 (sdk)"/>
                                            <ComboBoxItem Tag="uhid" Content="UHID"/>
                                            <ComboBoxItem Tag="aoa" Content="AOA (仅USB)"/>
                                            <ComboBoxItem Tag="disabled" Content="禁用"/>
                                        </ComboBox>
                                    </StackPanel>
                                </Grid>
                                <TextBlock Style="{StaticResource Md3Lbl}" Text="快捷键修饰键 (--shortcut-mod)"/>
                                <ComboBox Name="CmbMod" FontSize="$($script:Md3Type.BodyMedium)" Padding="8,5" Margin="0,0,0,10">
                                    <ComboBoxItem Tag="" Content="默认 (lalt,lsuper)"/>
                                    <ComboBoxItem Tag="lalt" Content="左 Alt"/>
                                    <ComboBoxItem Tag="lctrl" Content="左 Ctrl"/>
                                    <ComboBoxItem Tag="lsuper" Content="左 Win"/>
                                </ComboBox>
                                <TextBlock Style="{StaticResource Md3Lbl}" Text="附加参数（自由扩展）"/>
                                <TextBox Name="TxtExtra" Style="{StaticResource Md3Input}" Text="$(& $esc $st.ExtraArgs)"/>
                            </StackPanel>
                        </Border>
                    </StackPanel>
                </ScrollViewer>
            </TabItem>

            <TabItem Header="通知卡片">
                <ScrollViewer VerticalScrollBarVisibility="Auto" FocusVisualStyle="{x:Null}" Focusable="False" Padding="0,0,2,0">
                    <StackPanel>
                        <Border Style="{StaticResource Md3Card}" Padding="16,12,16,14">
                            <StackPanel>
                                <TextBlock Style="{StaticResource Md3Lbl}" Text="弹窗位置 (CardPosition)"/>
                                <ComboBox Name="CmbCardPos" FontSize="$($script:Md3Type.BodyMedium)" Padding="8,5" Margin="0,0,0,10">
                                    <ComboBoxItem Tag="BottomRight" Content="右下角 (BottomRight)"/>
                                    <ComboBoxItem Tag="TopRight" Content="右上角 (TopRight)"/>
                                    <ComboBoxItem Tag="TopCenter" Content="上方居中 (TopCenter)"/>
                                </ComboBox>
                                <Grid Margin="0,0,0,10">
                                    <Grid.ColumnDefinitions>
                                        <ColumnDefinition Width="*"/>
                                        <ColumnDefinition Width="12"/>
                                        <ColumnDefinition Width="*"/>
                                        <ColumnDefinition Width="12"/>
                                        <ColumnDefinition Width="*"/>
                                    </Grid.ColumnDefinitions>
                                    <StackPanel Grid.Column="0">
                                        <TextBlock Style="{StaticResource Md3Lbl}" Text="圆角 (px)"/>
                                        <TextBox Name="TxtCorner" Style="{StaticResource Md3Input}" Text="$CornerRadius" Typography.NumeralAlignment="Tabular"/>
                                    </StackPanel>
                                    <StackPanel Grid.Column="2">
                                        <TextBlock Style="{StaticResource Md3Lbl}" Text="顶部偏移"/>
                                        <TextBox Name="TxtTopOff" Style="{StaticResource Md3Input}" Text="$TopOffsetPx" Typography.NumeralAlignment="Tabular"/>
                                    </StackPanel>
                                    <StackPanel Grid.Column="4">
                                        <TextBlock Style="{StaticResource Md3Lbl}" Text="边缘偏移"/>
                                        <TextBox Name="TxtEdgeOff" Style="{StaticResource Md3Input}" Text="$EdgeOffsetPx" Typography.NumeralAlignment="Tabular"/>
                                    </StackPanel>
                                </Grid>
                                <Grid Margin="0,0,0,10">
                                    <Grid.ColumnDefinitions>
                                        <ColumnDefinition Width="*"/>
                                        <ColumnDefinition Width="12"/>
                                        <ColumnDefinition Width="*"/>
                                    </Grid.ColumnDefinitions>
                                    <StackPanel Grid.Column="0">
                                        <TextBlock Style="{StaticResource Md3Lbl}" Text="剪贴板停留 (ms)"/>
                                        <TextBox Name="TxtClipMs" Style="{StaticResource Md3Input}" Text="$ClipDisplayMs" Typography.NumeralAlignment="Tabular"/>
                                    </StackPanel>
                                    <StackPanel Grid.Column="2">
                                        <TextBlock Style="{StaticResource Md3Lbl}" Text="手机通知停留 (ms)"/>
                                        <TextBox Name="TxtNotifMs" Style="{StaticResource Md3Input}" Text="$NotifDisplayMs" Typography.NumeralAlignment="Tabular"/>
                                    </StackPanel>
                                </Grid>
                                <Grid>
                                    <Grid.ColumnDefinitions>
                                        <ColumnDefinition Width="*"/>
                                        <ColumnDefinition Width="12"/>
                                        <ColumnDefinition Width="*"/>
                                    </Grid.ColumnDefinitions>
                                    <StackPanel Grid.Column="0">
                                        <TextBlock Style="{StaticResource Md3Lbl}" Text="最大堆叠数"/>
                                        <TextBox Name="TxtMaxStack" Style="{StaticResource Md3Input}" Text="$MaxStackedToasts" Typography.NumeralAlignment="Tabular"/>
                                    </StackPanel>
                                    <StackPanel Grid.Column="2">
                                        <TextBlock Style="{StaticResource Md3Lbl}" Text="卡片间距 (px)"/>
                                        <TextBox Name="TxtToastGap" Style="{StaticResource Md3Input}" Text="$ToastGapPx" Typography.NumeralAlignment="Tabular"/>
                                    </StackPanel>
                                </Grid>
                            </StackPanel>
                        </Border>
                        <Border Style="{StaticResource Md3Card}" Padding="16,12,16,14">
                            <StackPanel>
                                <CheckBox Name="ChkNotifSound" Style="{StaticResource Md3Chk}" IsChecked="$(& $b $NotifSoundEnabled)" Content="手机通知播放提示音"/>
                                <CheckBox Name="ChkClipSound"  Style="{StaticResource Md3Chk}" IsChecked="$(& $b $ClipSoundEnabled)" Content="剪贴板更新播放提示音"/>
                                <TextBlock Style="{StaticResource Md3Lbl}" Text="提示音文件 (NotifSoundFile，相对目录或完整路径，留空系统默认)"/>
                                <TextBox Name="TxtSoundFile" Style="{StaticResource Md3Input}" Text="$(& $esc $NotifSoundFile)"/>
                            </StackPanel>
                        </Border>
                    </StackPanel>
                </ScrollViewer>
            </TabItem>

            <TabItem Header="应用与跳转">
                <ScrollViewer VerticalScrollBarVisibility="Auto" FocusVisualStyle="{x:Null}" Focusable="False" Padding="0,0,2,0">
                    <StackPanel>
                        <Border Style="{StaticResource Md3Card}" Padding="16,12,16,14">
                            <StackPanel>
                                <TextBlock Style="{StaticResource Md3Lbl}" Text="监听并自动分组的应用（每行一个 Windows 通知显示名）"/>
                                <TextBox Name="TxtWatched" Style="{StaticResource Md3Input}" AcceptsReturn="True" VerticalScrollBarVisibility="Auto" Height="112" Text="$(& $esc $watchedText)"/>
                            </StackPanel>
                        </Border>
                        <Border Style="{StaticResource Md3Card}" Padding="16,12,16,14">
                            <StackPanel>
                                <TextBlock Style="{StaticResource Md3Lbl}" Text="SyncTrayzor 点击打开目录 (SyncTrayzorFolder，留空打开软件)"/>
                                <TextBox Name="TxtSyncDir" Style="{StaticResource Md3Input}" Text="$(& $esc $SyncTrayzorFolder)" Margin="0,0,0,10"/>
                                <TextBlock Style="{StaticResource Md3Lbl}" Text="Telegram / AyuGram 路径 (TelegramExePath，留空自动查找)"/>
                                <TextBox Name="TxtTgExe" Style="{StaticResource Md3Input}" Text="$(& $esc $TelegramExePath)"/>
                            </StackPanel>
                        </Border>
                    </StackPanel>
                </ScrollViewer>
            </TabItem>

            <TabItem Header="KDE Connect">
                <Border Style="{StaticResource Md3Card}" Padding="16,12,16,14" VerticalAlignment="Top">
                    <StackPanel>
                        <TextBlock Style="{StaticResource Md3Lbl}" Text="默认设备 ID (DeviceId，用于右键发送到手机)"/>
                        <TextBox Name="TxtDevId" Style="{StaticResource Md3Input}" Text="$(& $esc $DeviceId)" Margin="0,0,0,10"/>
                        <TextBlock Style="{StaticResource Md3Lbl}" Text="显示设备名 (DeviceLabel)"/>
                        <TextBox Name="TxtDevLabel" Style="{StaticResource Md3Input}" Text="$(& $esc $DeviceLabel)" Margin="0,0,0,10"/>
                        <TextBlock Style="{StaticResource Md3Lbl}" Text="发送成功卡片停留时长 (SendSuccessMs，毫秒)"/>
                        <TextBox Name="TxtSendMs" Style="{StaticResource Md3Input}" Text="$SendSuccessMs" Typography.NumeralAlignment="Tabular"/>
                    </StackPanel>
                </Border>
            </TabItem>
        </TabControl>

        <DockPanel Grid.Row="1" Margin="0,12,0,0">
            <StackPanel Orientation="Horizontal" DockPanel.Dock="Right">
                <Button Name="BtnCancel" Style="{StaticResource Md3TextBtn}" Content="取消" Margin="0,0,6,0" Foreground="$($t.onSurfaceVariant)"/>
                <Button Name="BtnSave" Style="{StaticResource Md3PillBtn}" Content="保存"/>
            </StackPanel>
            <Button Name="BtnSaveRestart" Style="{StaticResource Md3TextBtn}" Content="保存并重开投屏" HorizontalAlignment="Left" Foreground="$($t.primary)"/>
        </DockPanel>
    </Grid>
</Window>
"@
    $sr = New-Object System.Xml.XmlNodeReader $sx
    $sw = [Windows.Markup.XamlReader]::Load($sr)
    $script:settingsWin = $sw
    if ($script:wpfIcon) { $sw.Icon = $script:wpfIcon }

    $cmbPrimary = $sw.FindName("CmbPrimary")
    $noneItem = New-Object System.Windows.Controls.ComboBoxItem
    $noneItem.Tag = ""
    $noneItem.Content = "不指定（打开全部已连接设备）"
    [void]$cmbPrimary.Items.Add($noneItem)
    $scExeForList = Resolve-ScrcpyExe
    $onlineDevs = if ($scExeForList) { @(Get-AdbOnlineDevices -ScrcpyExe $scExeForList) } else { @() }
    $seenSaved = $false
    foreach ($d in $onlineDevs) {
        $ci = New-Object System.Windows.Controls.ComboBoxItem
        $ci.Tag = [string]$d.Serial
        $ci.Content = "$($d.Label) — $($d.Serial)"
        [void]$cmbPrimary.Items.Add($ci)
        if ($script:ScrcpySerial -and $d.Serial -eq $script:ScrcpySerial) { $seenSaved = $true }
    }
    if ($script:ScrcpySerial -and -not $seenSaved) {
        $ci = New-Object System.Windows.Controls.ComboBoxItem
        $ci.Tag = $script:ScrcpySerial
        $ci.Content = "$($script:ScrcpySerial)（当前离线）"
        [void]$cmbPrimary.Items.Add($ci)
    }
    Set-ComboByTag -Combo $cmbPrimary            -TagValue $script:ScrcpySerial
    Set-ComboByTag -Combo $sw.FindName("CmbCardPos")     -TagValue $CardPosition
    Set-ComboByTag -Combo $sw.FindName("CmbAudioSource") -TagValue $st.AudioSource
    Set-ComboByTag -Combo $sw.FindName("CmbCodec")       -TagValue $st.VideoCodec
    Set-ComboByTag -Combo $sw.FindName("CmbOrient")      -TagValue $st.Orientation
    Set-ComboByTag -Combo $sw.FindName("CmbKbd")         -TagValue $st.KeyboardMode
    Set-ComboByTag -Combo $sw.FindName("CmbMouse")       -TagValue $st.MouseMode
    Set-ComboByTag -Combo $sw.FindName("CmbMod")         -TagValue $st.ShortcutMod

    $parseInt = {
        param([string]$Txt, [int]$Fallback, [int]$MinVal = 0)
        $n = 0
        if ([int]::TryParse($Txt.Trim(), [ref]$n) -and $n -ge $MinVal) { return $n }
        return $Fallback
    }

    $buildAndSave = {
        $parts = New-Object 'System.Collections.Generic.List[string]'
        if ($sw.FindName("ChkTurnOff").IsChecked)   { [void]$parts.Add("--turn-screen-off") }
        if ($sw.FindName("ChkAwake").IsChecked)     { [void]$parts.Add("--stay-awake") }
        if ($sw.FindName("ChkPowOff").IsChecked)    { [void]$parts.Add("--power-off-on-close") }
        if ($sw.FindName("ChkTop").IsChecked)       { [void]$parts.Add("--always-on-top") }
        if ($sw.FindName("ChkBorder").IsChecked)    { [void]$parts.Add("--window-borderless") }
        if ($sw.FindName("ChkFull").IsChecked)      { [void]$parts.Add("--fullscreen") }
        if ($sw.FindName("ChkNoSaver").IsChecked)   { [void]$parts.Add("--disable-screensaver") }
        if ($sw.FindName("ChkTouches").IsChecked)   { [void]$parts.Add("--show-touches") }
        if ($sw.FindName("ChkNoAudio").IsChecked)   { [void]$parts.Add("--no-audio") }
        if ($sw.FindName("ChkAudioDup").IsChecked)  { [void]$parts.Add("--audio-dup") }
        if ($sw.FindName("ChkNoClip").IsChecked)    { [void]$parts.Add("--no-clipboard-autosync") }
        if ($sw.FindName("ChkNoControl").IsChecked) { [void]$parts.Add("--no-control") }
        if ($sw.FindName("ChkNoHover").IsChecked)   { [void]$parts.Add("--no-mouse-hover") }
        if ($sw.FindName("ChkNoPowerOn").IsChecked) { [void]$parts.Add("--no-power-on") }

        $hText = $sw.FindName("TxtHeight").Text.Trim()
        if ($hText -match '^\d+$' -and [int]$hText -ge 200) { [void]$parts.Add("--window-height=$hText") }
        $tText = $sw.FindName("TxtTitle").Text.Trim()
        if ($tText) { [void]$parts.Add("--window-title=`"$tText`"") }
        $msText = $sw.FindName("TxtMaxSize").Text.Trim()
        if ($msText -match '^\d+$' -and [int]$msText -gt 0) { [void]$parts.Add("--max-size=$msText") }
        $fText = $sw.FindName("TxtFps").Text.Trim()
        if ($fText -match '^\d+$' -and [int]$fText -gt 0) { [void]$parts.Add("--max-fps=$fText") }
        $brText = $sw.FindName("TxtBitRate").Text.Trim()
        if ($brText) { [void]$parts.Add("--video-bit-rate=$brText") }

        $addCombo = {
            param([string]$Name, [string]$Flag)
            $sel = $sw.FindName($Name).SelectedItem
            if ($sel -and [string]$sel.Tag) { [void]$parts.Add("$Flag=$([string]$sel.Tag)") }
        }
        & $addCombo "CmbAudioSource" "--audio-source"
        & $addCombo "CmbCodec"       "--video-codec"
        & $addCombo "CmbOrient"      "--display-orientation"
        & $addCombo "CmbKbd"         "--keyboard"
        & $addCombo "CmbMouse"       "--mouse"
        & $addCombo "CmbMod"         "--shortcut-mod"

        $eText = $sw.FindName("TxtExtra").Text.Trim()
        if ($eText) { [void]$parts.Add($eText) }

        $selPri    = $sw.FindName("CmbPrimary").SelectedItem
        $serVal    = if ($selPri -and $null -ne $selPri.Tag) { [string]$selPri.Tag } else { "" }
        $scEnVal   = [bool]$sw.FindName("ChkScrcpyEn").IsChecked
        $autoVal   = [bool]$sw.FindName("ChkAutoOpen").IsChecked
        $scExeVal  = $sw.FindName("TxtScrcpyExe").Text.Trim()
        $hkVal     = $sw.FindName("TxtHotkey").Text.Trim()
        $argStr    = ($parts -join " ").Trim()

        $selPos    = $sw.FindName("CmbCardPos").SelectedItem
        $posVal    = if ($selPos -and $selPos.Tag) { [string]$selPos.Tag } else { $CardPosition }
        $cornerVal = & $parseInt $sw.FindName("TxtCorner").Text $CornerRadius 0
        $topVal    = & $parseInt $sw.FindName("TxtTopOff").Text $TopOffsetPx 0
        $edgeVal   = & $parseInt $sw.FindName("TxtEdgeOff").Text $EdgeOffsetPx 0
        $clipMsVal = & $parseInt $sw.FindName("TxtClipMs").Text $ClipDisplayMs 300
        $notMsVal  = & $parseInt $sw.FindName("TxtNotifMs").Text $NotifDisplayMs 300
        $stackVal  = & $parseInt $sw.FindName("TxtMaxStack").Text $MaxStackedToasts 1
        $gapVal    = & $parseInt $sw.FindName("TxtToastGap").Text $ToastGapPx 0
        $nSoundVal = [bool]$sw.FindName("ChkNotifSound").IsChecked
        $cSoundVal = [bool]$sw.FindName("ChkClipSound").IsChecked
        $soundFile = $sw.FindName("TxtSoundFile").Text.Trim()

        $watchArr  = @($sw.FindName("TxtWatched").Text -split "`r?`n" | ForEach-Object { $_.Trim() } | Where-Object { $_ })
        if ($watchArr.Count -eq 0) { $watchArr = @("KDE Connect") }
        $syncDir   = $sw.FindName("TxtSyncDir").Text.Trim()
        $tgExe     = $sw.FindName("TxtTgExe").Text.Trim()

        $devIdVal  = $sw.FindName("TxtDevId").Text.Trim()
        $devLblVal = $sw.FindName("TxtDevLabel").Text.Trim()
        $sendMsVal = & $parseInt $sw.FindName("TxtSendMs").Text $SendSuccessMs 300

        # Apply immediately in memory
        $script:PhoneScrcpyEnabled = $scEnVal
        $script:AutoOpenScrcpy     = $autoVal
        $script:ScrcpyExePath      = $scExeVal
        $script:ToggleHotkey       = $hkVal
        $script:ScrcpySerial       = $serVal
        $script:ScrcpyArgs         = $argStr
        $script:CardPosition       = $posVal
        $script:CornerRadius       = $cornerVal
        $script:TopOffsetPx        = $topVal
        $script:EdgeOffsetPx       = $edgeVal
        $script:ClipDisplayMs      = $clipMsVal
        $script:NotifDisplayMs     = $notMsVal
        $script:MaxStackedToasts   = $stackVal
        $script:ToastGapPx         = $gapVal
        $script:NotifSoundEnabled  = $nSoundVal
        $script:ClipSoundEnabled   = $cSoundVal
        $script:NotifSoundFile     = $soundFile
        $script:WatchedApps        = $watchArr
        $script:SyncTrayzorFolder  = $syncDir
        $script:TelegramExePath    = $tgExe
        $script:DeviceId           = $devIdVal
        $script:DeviceLabel        = $devLblVal
        $script:SendSuccessMs      = $sendMsVal

        if ($script:autoScrcpyItem) { $script:autoScrcpyItem.Checked = $autoVal }
        [void](Register-ToggleHotkey -Spec $hkVal -NotifyOnFail)
        Update-TrayScrcpyBadge

        Save-Md3ConfigDict -Updates @{
            "PhoneScrcpyEnabled" = $scEnVal
            "AutoOpenScrcpy"     = $autoVal
            "ScrcpyExePath"      = $scExeVal
            "ToggleHotkey"       = $hkVal
            "ScrcpySerial"       = $serVal
            "ScrcpyArgs"         = $argStr
            "CardPosition"       = $posVal
            "CornerRadius"       = $cornerVal
            "TopOffsetPx"        = $topVal
            "EdgeOffsetPx"       = $edgeVal
            "ClipDisplayMs"      = $clipMsVal
            "NotifDisplayMs"     = $notMsVal
            "MaxStackedToasts"   = $stackVal
            "ToastGapPx"         = $gapVal
            "NotifSoundEnabled"  = $nSoundVal
            "ClipSoundEnabled"   = $cSoundVal
            "NotifSoundFile"     = $soundFile
            "WatchedApps"        = $watchArr
            "SyncTrayzorFolder"  = $syncDir
            "TelegramExePath"    = $tgExe
            "DeviceId"           = $devIdVal
            "DeviceLabel"        = $devLblVal
            "SendSuccessMs"      = $sendMsVal
        }
    }.GetNewClosure()

    $sw.FindName("BtnCancel").Add_Click({ $sw.Close() }.GetNewClosure())
    $sw.FindName("BtnSave").Add_Click({
        & $buildAndSave
        $sw.Close()
        Show-Md3Toast -Title "设置已保存" -Body "大部分设置已立即生效" -Kind "clip" -DurationMs 2200 -Silent
    }.GetNewClosure())
    $sw.FindName("BtnSaveRestart").Add_Click({
        & $buildAndSave
        $sw.Close()
        try {
            Get-Process -Name "scrcpy" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
        } catch {}
        $script:autoOpenedSerials.Clear()
        Start-Sleep -Milliseconds 300
        Invoke-AutoOpenScrcpy
    }.GetNewClosure())
    $sw.Add_KeyDown({
        param($s, $e)
        if ($e.Key -eq [System.Windows.Input.Key]::Escape) { $s.Close() }
    })
    $sw.Add_Closed({ $script:settingsWin = $null })

    $sw.Show()
    $sw.Activate() | Out-Null
}

function Show-ScrcpySettingsWindow {
    Show-SettingsWindow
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
$script:notifyRef = $notify
$notify.Visible = $true
$notify.Add_MouseClick({
    param($sender, $e)
    if ($e.Button -eq [System.Windows.Forms.MouseButtons]::Left) {
        Toggle-PhoneScrcpy
    }
})

$menu = New-Object System.Windows.Forms.ContextMenuStrip
$sysMenuFont = Get-Md3MenuFont
if ($sysMenuFont) { $menu.Font = $sysMenuFont }

$scrcpyItem = New-Object System.Windows.Forms.ToolStripMenuItem("打开手机投屏")
$scrcpyItem.Font = New-Object System.Drawing.Font($scrcpyItem.Font, [System.Drawing.FontStyle]::Bold)
$scrcpyItem.Add_Click({ Open-PhoneScrcpy })

$historyItem = New-Object System.Windows.Forms.ToolStripMenuItem("查看通知记录")
$historyItem.Add_Click({ Show-HistoryWindow })

$scrcpyDevMenu = New-Object System.Windows.Forms.ToolStripMenuItem("投屏指定设备")
$scrcpyDevMenu.Add_DropDownOpening({
    $scrcpyDevMenu.DropDownItems.Clear()
    $exe = Resolve-ScrcpyExe
    if (-not $exe) {
        $mi = New-Object System.Windows.Forms.ToolStripMenuItem("未找到 scrcpy")
        $mi.Enabled = $false
        [void]$scrcpyDevMenu.DropDownItems.Add($mi)
        return
    }
    $devs = @(Get-AdbOnlineDevices -ScrcpyExe $exe)
    if ($devs.Count -eq 0) {
        $mi = New-Object System.Windows.Forms.ToolStripMenuItem("当前无已连接手机")
        $mi.Enabled = $false
        [void]$scrcpyDevMenu.DropDownItems.Add($mi)
        return
    }
    foreach ($d in $devs) {
        $badge = if ($script:ScrcpySerial -and $d.Serial -eq $script:ScrcpySerial) { " [主力机]" } else { "" }
        $mi = New-Object System.Windows.Forms.ToolStripMenuItem("$($d.Label)$badge")
        $mi.Tag = [string]$d.Serial
        $mi.Add_Click({
            param($sender, $e)
            Open-ScrcpyForSerial -Serial ([string]$sender.Tag)
        })
        [void]$scrcpyDevMenu.DropDownItems.Add($mi)
    }
})

$notifToggleMenu = New-Object System.Windows.Forms.ToolStripMenuItem("通知开关")
$autoScrcpyItem = New-Object System.Windows.Forms.ToolStripMenuItem("连接时自动投屏")
$autoScrcpyItem.CheckOnClick = $true
$autoScrcpyItem.Checked = $AutoOpenScrcpy
$script:autoScrcpyItem = $autoScrcpyItem
$autoScrcpyItem.Add_Click({
    Save-ScrcpyConfigToFile -AutoOpen $autoScrcpyItem.Checked -ArgsString $script:ScrcpyArgs -Serial $script:ScrcpySerial
    if ($script:AutoOpenScrcpy) {
        $script:autoOpenedSerials.Clear()
        Invoke-AutoOpenScrcpy
    }
})

$pauseClipItem = New-Object System.Windows.Forms.ToolStripMenuItem("暂停剪贴板通知")
$pauseClipItem.CheckOnClick = $true
$pauseClipItem.Add_Click({ $script:clipPaused = $pauseClipItem.Checked })

$pauseNotifItem = New-Object System.Windows.Forms.ToolStripMenuItem("暂停手机通知")
$pauseNotifItem.CheckOnClick = $true
$pauseNotifItem.Add_Click({ $script:notifPaused = $pauseNotifItem.Checked })

$muteSoundItem = New-Object System.Windows.Forms.ToolStripMenuItem("静音提示音")
$muteSoundItem.CheckOnClick = $true
$muteSoundItem.Add_Click({ $script:soundMuted = $muteSoundItem.Checked })

[void]$notifToggleMenu.DropDownItems.Add($pauseClipItem)
[void]$notifToggleMenu.DropDownItems.Add($pauseNotifItem)
[void]$notifToggleMenu.DropDownItems.Add($muteSoundItem)

$testNotifItem = New-Object System.Windows.Forms.ToolStripMenuItem("测试手机通知卡片")
$testNotifItem.Add_Click({
    Show-Md3Toast -Title "手机通知测试" -Body "如果你看到这张卡片，说明 MD3 通知渲染正常工作。" -Kind "notif" -DurationMs $NotifDisplayMs -SourceApp "KDE Connect"
})

$settingsItem = New-Object System.Windows.Forms.ToolStripMenuItem("设置…")
$settingsItem.Add_Click({ Show-SettingsWindow })

$restartItem = New-Object System.Windows.Forms.ToolStripMenuItem("重启脚本")
$restartItem.Add_Click({
    $scriptPath = $script:MyInvocation.MyCommand.Path
    if (-not $scriptPath) { $scriptPath = $PSCommandPath }
    $pollTimer.Stop()
    $notifTimer.Stop()
    if ($script:scrcpyWatchTimer) { $script:scrcpyWatchTimer.Stop() }
    if ($script:hotkeySource) {
        try { [void][NativeMethods]::UnregisterHotKey($script:hotkeySource.Handle, $script:hotkeyId) } catch {}
        try { $script:hotkeySource.Dispose() } catch {}
        $script:hotkeySource = $null
    }
    Restore-AllHiddenScrcpy
    $notify.Visible = $false
    $notify.Dispose()
    if ($script:trayBadgeIconObj) { try { $script:trayBadgeIconObj.Dispose() } catch {}; $script:trayBadgeIconObj = $null }
    if ($script:trayBadgeHandle -ne [IntPtr]::Zero) { try { [void][NativeMethods]::DestroyIcon($script:trayBadgeHandle) } catch {}; $script:trayBadgeHandle = [IntPtr]::Zero }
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
    if ($script:scrcpyWatchTimer) { $script:scrcpyWatchTimer.Stop() }
    if ($script:hotkeySource) {
        try { [void][NativeMethods]::UnregisterHotKey($script:hotkeySource.Handle, $script:hotkeyId) } catch {}
        try { $script:hotkeySource.Dispose() } catch {}
        $script:hotkeySource = $null
    }
    Restore-AllHiddenScrcpy
    $notify.Visible = $false
    $notify.Dispose()
    if ($script:trayBadgeIconObj) { try { $script:trayBadgeIconObj.Dispose() } catch {}; $script:trayBadgeIconObj = $null }
    if ($script:trayBadgeHandle -ne [IntPtr]::Zero) { try { [void][NativeMethods]::DestroyIcon($script:trayBadgeHandle) } catch {}; $script:trayBadgeHandle = [IntPtr]::Zero }
    $script:isExiting = $true
    if ($script:historyWindow) { try { $script:historyWindow.Close() } catch {} }
    Close-AllToasts
    $app.Shutdown()
})

# 投屏组
[void]$menu.Items.Add($scrcpyItem)
[void]$menu.Items.Add($scrcpyDevMenu)
[void]$menu.Items.Add($autoScrcpyItem)
[void]$menu.Items.Add((New-Object System.Windows.Forms.ToolStripSeparator))
# 通知组
[void]$menu.Items.Add($historyItem)
[void]$menu.Items.Add($notifToggleMenu)
[void]$menu.Items.Add($testNotifItem)
[void]$menu.Items.Add((New-Object System.Windows.Forms.ToolStripSeparator))
# 系统组
[void]$menu.Items.Add($settingsItem)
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

# 启动后 2.5 秒首次检查并自动打开所有已连接手机窗口；之后每 5 秒检测新连接
$script:scrcpyWatchTimer = New-Object System.Windows.Threading.DispatcherTimer
$script:scrcpyWatchTimer.Interval = [TimeSpan]::FromMilliseconds(2500)
$script:scrcpyWatchTimer.Add_Tick({
    $script:scrcpyWatchTimer.Interval = [TimeSpan]::FromMilliseconds(5000)
    try {
        Invoke-AutoOpenScrcpy
    } catch {}
})
$script:scrcpyWatchTimer.Start()

# 注册全局快捷键 Alt + .（。）：一键显示/隐藏主力机投屏窗口
$script:hotkeySource = $null
$script:hotkeyId = 9001
try {
    $hkParams = New-Object System.Windows.Interop.HwndSourceParameters("MD3NotifyHotkeyHost")
    $hkParams.ParentWindow = [IntPtr](-3) # HWND_MESSAGE
    $hkParams.Width = 0
    $hkParams.Height = 0
    $script:hotkeySource = New-Object System.Windows.Interop.HwndSource($hkParams)
    $hkHook = [System.Windows.Interop.HwndSourceHook]{
        param([IntPtr]$hwnd, [int]$msg, [IntPtr]$wParam, [IntPtr]$lParam, [ref]$handled)
        if ($msg -eq 0x0312 -and $wParam.ToInt32() -eq $script:hotkeyId) {
            try { Toggle-PhoneScrcpy } catch {}
            $handled.Value = $true
        }
        return [IntPtr]::Zero
    }
    $script:hotkeySource.AddHook($hkHook)
    [void](Register-ToggleHotkey -Spec $script:ToggleHotkey)
} catch {
    Write-ScrcpyLog "HOTKEY_ERR: $($_.Exception.Message)"
}

[void]$app.Run()
