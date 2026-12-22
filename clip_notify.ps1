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
}
"@
Add-Type -AssemblyName PresentationFramework
Add-Type -AssemblyName PresentationCore
Add-Type -AssemblyName WindowsBase
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing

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

function Show-Md3Toast {
    param(
        [string]$Title,
        [string]$Body,
        [string]$Kind = "clip",
        [int]$DurationMs = 1500,
        [switch]$Silent,
        [string]$FullText = ""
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
    $win.Add_MouseLeftButtonDown({
        Dismiss-Toast -Toast $toast
        if ($isEditableClip) {
            Show-ClipboardEditor -InitialText $editPayload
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
                    Time  = [string]$item.Time
                    Kind  = if ($item.Kind) { [string]$item.Kind } else { "notif" }
                    Title = [string]$item.Title
                    Body  = [string]$item.Body
                    Full  = if ($item.Full) { [string]$item.Full } else { [string]$item.Body }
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

function Add-HistoryItem {
    param(
        [string]$Kind,
        [string]$Title,
        [string]$Body,
        [string]$FullText = ""
    )
    $entry = [pscustomobject]@{
        Time  = (Get-Date).ToString("MM-dd HH:mm:ss")
        Kind  = $Kind
        Title = $Title
        Body  = $Body
        Full  = if ($FullText) { $FullText } else { $Body }
    }
    $script:historyList.Insert(0, $entry)
    while ($script:historyList.Count -gt $HistoryMaxItems) {
        $script:historyList.RemoveAt($script:historyList.Count - 1)
    }
    Save-History
    if ($script:historyWindow -and $script:historyWindow.IsVisible) {
        Refresh-HistoryView
    }
}

function Format-HistoryTime {
    param([string]$RawTime)
    if ([string]::IsNullOrWhiteSpace($RawTime)) { return "" }
    $todayMd = (Get-Date).ToString("MM-dd")
    $s = $RawTime.Trim()
    # Format: "MM-dd HH:mm:ss" or "yyyy-MM-dd HH:mm:ss"
    if ($s -match '^\d{4}-(\d{2}-\d{2})\s+(\d{2}:\d{2})') {
        if ($matches[1] -eq $todayMd) { return $matches[2] }
        return "$($matches[1]) $($matches[2])"
    }
    if ($s -match '^(\d{2}-\d{2})\s+(\d{2}:\d{2})') {
        if ($matches[1] -eq $todayMd) { return $matches[2] }
        return "$($matches[1]) $($matches[2])"
    }
    return $s
}

function Move-SegmentThumb {
    param([int]$Index, [switch]$Instant)
    if (-not $script:historyWindow) { return }
    $segGrid = $script:historyWindow.FindName("SegmentGrid")
    $thumbSlide = $script:historyWindow.FindName("SegmentThumbSlide")
    if (-not $segGrid -or -not $thumbSlide) { return }
    $colW = if ($segGrid.ActualWidth -gt 0) { $segGrid.ActualWidth / 3.0 } else { 0.0 }
    $targetX = $colW * $Index
    if ($Instant -or $colW -le 0) {
        $thumbSlide.BeginAnimation([System.Windows.Media.TranslateTransform]::XProperty, $null)
        $thumbSlide.X = $targetX
        return
    }
    $ease = New-Object System.Windows.Media.Animation.CubicEase
    $ease.EasingMode = [System.Windows.Media.Animation.EasingMode]::EaseOut
    $anim = New-Object System.Windows.Media.Animation.DoubleAnimation
    $anim.To = $targetX
    $anim.Duration = [System.Windows.Duration]::new([TimeSpan]::FromMilliseconds(200))
    $anim.EasingFunction = $ease
    $thumbSlide.BeginAnimation([System.Windows.Media.TranslateTransform]::XProperty, $anim)
}

function Refresh-HistoryView {
    param([switch]$SkipTabAnim)
    if (-not $script:historyWindow) { return }
    $panel = $script:historyWindow.FindName("ItemsPanel")
    $countTxt = $script:historyWindow.FindName("CountText")
    $emptyBox = $script:historyWindow.FindName("EmptyState")
    $btnAll = $script:historyWindow.FindName("TabAll")
    $btnNotif = $script:historyWindow.FindName("TabNotif")
    $btnClip = $script:historyWindow.FindName("TabClip")
    $iconBtnStyle = $script:historyWindow.FindResource("Md3IconBtn")

    Sync-Md3Brushes
    $activeFg = Get-Md3Brush "onSurface"
    $idleFg   = Get-Md3Brush "onSurfaceVariant"

    $totalCount = $script:historyList.Count
    $notifCount = @($script:historyList | Where-Object { $_.Kind -eq "notif" }).Count
    $clipCount  = @($script:historyList | Where-Object { $_.Kind -eq "clip" }).Count

    $btnAll.Content   = "全部 · $totalCount"
    $btnNotif.Content = "手机通知 · $notifCount"
    $btnClip.Content  = "剪贴板 · $clipCount"

    $selIndex = switch ($script:historyFilter) {
        "notif" { 1 }
        "clip"  { 2 }
        default { 0 }
    }
    $tabBtns = @($btnAll, $btnNotif, $btnClip)
    for ($i = 0; $i -lt 3; $i++) {
        $tabBtns[$i].Foreground = if ($i -eq $selIndex) { $activeFg } else { $idleFg }
    }
    Move-SegmentThumb -Index $selIndex -Instant:$SkipTabAnim

    $panel.Children.Clear()
    $items = @($script:historyList | Where-Object {
        $script:historyFilter -eq "all" -or $_.Kind -eq $script:historyFilter
    })
    $countTxt.Text = "最多保留 $HistoryMaxItems 条"
    $emptyBox.Visibility = if ($items.Count -eq 0) {
        [System.Windows.Visibility]::Visible
    } else {
        [System.Windows.Visibility]::Collapsed
    }

    $cardBg      = Get-Md3Brush "surfaceContainerLowest"
    $cardHoverBg = Get-Md3Brush "surfaceContainerHigh"
    $cardBorder  = Get-Md3Brush "outlineVariant"
    $metaFg      = Get-Md3Brush "onSurfaceVariant"
    $bodyFg      = Get-Md3Brush "onSurface"
    $actionFg    = Get-Md3Brush "onSurfaceVariant"

    foreach ($it in $items) {
        $card = New-Object System.Windows.Controls.Border
        $card.Background = $cardBg
        $card.BorderBrush = $cardBorder
        $card.BorderThickness = New-Object System.Windows.Thickness(1)
        $card.CornerRadius = New-Object System.Windows.CornerRadius($script:Md3Shape.Card)
        $card.Padding = New-Object System.Windows.Thickness(14, 12, 10, 12)
        $card.Margin = New-Object System.Windows.Thickness(0, 0, 0, 8)
        $card.VerticalAlignment = [System.Windows.VerticalAlignment]::Top
        $card.Cursor = [System.Windows.Input.Cursors]::Hand

        $card.Add_MouseEnter({
            param($sender, $e)
            $sender.Background = $cardHoverBg
        }.GetNewClosure())
        $card.Add_MouseLeave({
            param($sender, $e)
            $sender.Background = $cardBg
        }.GetNewClosure())

        $grid = New-Object System.Windows.Controls.Grid
        $c0 = New-Object System.Windows.Controls.ColumnDefinition; $c0.Width = [System.Windows.GridLength]::Auto
        $c1 = New-Object System.Windows.Controls.ColumnDefinition; $c1.Width = New-Object System.Windows.GridLength(1, [System.Windows.GridUnitType]::Star)
        $c2 = New-Object System.Windows.Controls.ColumnDefinition; $c2.Width = [System.Windows.GridLength]::Auto
        [void]$grid.ColumnDefinitions.Add($c0)
        [void]$grid.ColumnDefinitions.Add($c1)
        [void]$grid.ColumnDefinitions.Add($c2)

        $dot = New-Object System.Windows.Controls.Border
        $dot.Width = 32; $dot.Height = 32
        $dot.CornerRadius = New-Object System.Windows.CornerRadius(16)
        $dot.VerticalAlignment = [System.Windows.VerticalAlignment]::Top
        $dot.Margin = New-Object System.Windows.Thickness(0, 2, 12, 0)
        if ($it.Kind -eq "notif") {
            $dot.Background = $NotifBg
            $dot.Child = (New-Md3IconElement -Name "notifications" -Size 16 -ColorRole "tertiary")
        } else {
            $dot.Background = $ClipBg
            $dot.Child = (New-Md3IconElement -Name "content_paste" -Size 16 -ColorRole "primary")
        }
        [System.Windows.Controls.Grid]::SetColumn($dot, 0)
        [void]$grid.Children.Add($dot)

        $timeStr = Format-HistoryTime -RawTime ([string]$it.Time)
        $heroText = if ($it.Body) { [string]$it.Body } else { [string]$it.Title }
        $heroText = ($heroText -replace "\r\n", " " -replace "\n", " ").Trim()

        # Col 1 (content): takes full remaining width (*)
        $sp = New-Object System.Windows.Controls.StackPanel
        $sp.VerticalAlignment = [System.Windows.VerticalAlignment]::Center

        if ($it.Kind -eq "notif") {
            $sourceBlock = New-Object System.Windows.Controls.TextBlock
            $sourceBlock.Text = [string]$it.Title
            $sourceBlock.FontSize = $script:Md3Type.LabelMedium
            $sourceBlock.FontWeight = [System.Windows.FontWeights]::Normal
            $sourceBlock.Foreground = $metaFg
            $sourceBlock.TextTrimming = [System.Windows.TextTrimming]::CharacterEllipsis
            [void]$sp.Children.Add($sourceBlock)

            $bodyBlock = New-Object System.Windows.Controls.TextBlock
            $bodyBlock.Text = $heroText
            $bodyBlock.FontSize = $script:Md3Type.BodyMedium
            $bodyBlock.FontWeight = [System.Windows.FontWeights]::Normal
            $bodyBlock.Foreground = $bodyFg
            $bodyBlock.LineHeight = 20
            $bodyBlock.TextWrapping = [System.Windows.TextWrapping]::Wrap
            $bodyBlock.MaxHeight = 60
            $bodyBlock.TextTrimming = [System.Windows.TextTrimming]::CharacterEllipsis
            $bodyBlock.Margin = New-Object System.Windows.Thickness(0, 3, 0, 0)
            [void]$sp.Children.Add($bodyBlock)
        } else {
            $bodyBlock = New-Object System.Windows.Controls.TextBlock
            $bodyBlock.Text = $heroText
            $bodyBlock.FontSize = $script:Md3Type.BodyMedium
            $bodyBlock.FontWeight = [System.Windows.FontWeights]::Normal
            $bodyBlock.Foreground = $bodyFg
            $bodyBlock.LineHeight = 20
            $bodyBlock.TextWrapping = [System.Windows.TextWrapping]::Wrap
            $bodyBlock.MaxHeight = 60
            $bodyBlock.TextTrimming = [System.Windows.TextTrimming]::CharacterEllipsis
            [void]$sp.Children.Add($bodyBlock)
        }

        [System.Windows.Controls.Grid]::SetColumn($sp, 1)
        [void]$grid.Children.Add($sp)

        # Col 2 (trailing): compact right-aligned stack (time above + copy icon button below)
        $trailing = New-Object System.Windows.Controls.StackPanel
        $trailing.MinWidth = 48
        $trailing.Margin = New-Object System.Windows.Thickness(10, 0, 0, 0)
        $trailing.HorizontalAlignment = [System.Windows.HorizontalAlignment]::Right
        $trailing.VerticalAlignment = [System.Windows.VerticalAlignment]::Center

        $timeBlock = New-Object System.Windows.Controls.TextBlock
        $timeBlock.Text = $timeStr
        $timeBlock.FontSize = $script:Md3Type.LabelMedium
        $timeBlock.FontWeight = [System.Windows.FontWeights]::Normal
        [System.Windows.Documents.Typography]::SetNumeralAlignment($timeBlock, [System.Windows.FontNumeralAlignment]::Tabular)
        $timeBlock.Foreground = $metaFg
        $timeBlock.HorizontalAlignment = [System.Windows.HorizontalAlignment]::Right
        $timeBlock.Margin = New-Object System.Windows.Thickness(0, 0, 8, 2)
        [void]$trailing.Children.Add($timeBlock)

        $copyText = if ($it.Full) { $it.Full } else { $heroText }
        $copyBtn = New-Object System.Windows.Controls.Button
        $copyBtn.Style = $iconBtnStyle
        $copyBtn.Tag = $copyText
        $copyBtn.ToolTip = "复制"
        $copyBtn.Foreground = $actionFg
        $copyBtn.HorizontalAlignment = [System.Windows.HorizontalAlignment]::Right
        $copyBtn.Content = (New-Md3IconElement -Name "content_copy" -Size 17 -ColorRole "onSurfaceVariant")
        $copyBtn.Add_PreviewMouseLeftButtonDown({
            param($sender, $e)
            $script:skipNextCardEdit = $true
        })
        $copyBtn.Add_Click({
            param($sender, $e)
            $e.Handled = $true
            try {
                $val = [string]$sender.Tag
                $script:suppressNextClipToast = $true
                $script:lastText = $val
                [System.Windows.Forms.Clipboard]::SetText($val)
                $sender.Content = (New-Md3IconElement -Name "check" -Size 17 -ColorRole "success")
                $sender.ToolTip = "已复制"
            } catch {}
        }.GetNewClosure())
        [void]$trailing.Children.Add($copyBtn)

        [System.Windows.Controls.Grid]::SetColumn($trailing, 2)
        [void]$grid.Children.Add($trailing)

        $card.Tag = $copyText
        $card.Add_MouseLeftButtonUp({
            param($sender, $e)
            if ($script:skipNextCardEdit) {
                $script:skipNextCardEdit = $false
                return
            }
            Show-ClipboardEditor -InitialText ([string]$sender.Tag)
        }.GetNewClosure())

        $card.Child = $grid
        [void]$panel.Children.Add($card)
    }
}

function Show-HistoryWindow {
    if ($script:historyWindow -and $script:historyWindow.IsVisible) {
        Refresh-HistoryView
        $script:historyWindow.Activate() | Out-Null
        return
    }
    Sync-Md3Brushes
    $t = $script:Md3Theme
    $md3ResXml = Get-Md3ResourcesXml
    $savedHistorySize = Get-HistorySize
    $hwWidth = $savedHistorySize.Width
    $hwHeight = $savedHistorySize.Height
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
    </Window.Resources>

    <Grid Margin="18,14,18,12">
        <Grid.RowDefinitions>
            <RowDefinition Height="Auto"/>
            <RowDefinition Height="*"/>
            <RowDefinition Height="Auto"/>
        </Grid.RowDefinitions>

        <StackPanel Grid.Row="0" Margin="0,0,0,12">
            <Border Margin="0,0,0,0"
                    Background="$($t.surfaceContainerHighest)"
                    CornerRadius="20"
                    Padding="4">
                <Grid Name="SegmentGrid">
                    <Grid.ColumnDefinitions>
                        <ColumnDefinition Width="*"/>
                        <ColumnDefinition Width="*"/>
                        <ColumnDefinition Width="*"/>
                    </Grid.ColumnDefinitions>
                    <Border Name="SegmentThumb"
                            Grid.Column="0"
                            Background="$($t.surfaceContainerLowest)"
                            CornerRadius="16"
                            IsHitTestVisible="False">
                        <Border.RenderTransform>
                            <TranslateTransform x:Name="SegmentThumbSlide" X="0" Y="0"/>
                        </Border.RenderTransform>
                    </Border>
                    <Button Name="TabAll"   Grid.Column="0" Style="{StaticResource Md3TrackTab}" Typography.NumeralAlignment="Tabular" Content="全部"/>
                    <Button Name="TabNotif" Grid.Column="1" Style="{StaticResource Md3TrackTab}" Typography.NumeralAlignment="Tabular" Content="手机通知"/>
                    <Button Name="TabClip"  Grid.Column="2" Style="{StaticResource Md3TrackTab}" Typography.NumeralAlignment="Tabular" Content="剪贴板"/>
                </Grid>
            </Border>
        </StackPanel>

        <ScrollViewer Grid.Row="1"
                      VerticalScrollBarVisibility="Auto"
                      FocusVisualStyle="{x:Null}"
                      Focusable="False"
                      Padding="0,0,4,0">
            <Grid>
                <StackPanel Name="ItemsPanel"/>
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
        </ScrollViewer>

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

    $tabFocusBorder = Get-Md3Brush "outline"
    $hw.Add_PreviewKeyDown({
        param($sender, $e)
        if ($e.Key -eq [System.Windows.Input.Key]::Tab) { $script:historyNavByTab = $true }
    })
    $hw.Add_PreviewMouseDown({
        $script:historyNavByTab = $false
        foreach ($tb in @($hw.FindName("TabAll"), $hw.FindName("TabNotif"), $hw.FindName("TabClip"))) {
            $tb.BorderThickness = New-Object System.Windows.Thickness(0)
        }
    }.GetNewClosure())
    foreach ($tb in @($hw.FindName("TabAll"), $hw.FindName("TabNotif"), $hw.FindName("TabClip"))) {
        $tb.Add_GotKeyboardFocus({
            param($sender, $e)
            if ($script:historyNavByTab) {
                $sender.BorderBrush = $tabFocusBorder
                $sender.BorderThickness = New-Object System.Windows.Thickness(1.5)
            } else {
                $sender.BorderThickness = New-Object System.Windows.Thickness(0)
            }
        }.GetNewClosure())
        $tb.Add_LostKeyboardFocus({
            param($sender, $e)
            $sender.BorderThickness = New-Object System.Windows.Thickness(0)
        }.GetNewClosure())
    }
    $hw.FindName("TabAll").Add_Click({   $script:historyFilter = "all";   Refresh-HistoryView })
    $hw.FindName("TabNotif").Add_Click({ $script:historyFilter = "notif"; Refresh-HistoryView })
    $hw.FindName("TabClip").Add_Click({  $script:historyFilter = "clip";  Refresh-HistoryView })
    $hw.FindName("ClearBtn").Add_Click({
        $script:historyList.Clear()
        Save-History
        Refresh-HistoryView
    })
    $hw.Add_Closing({
        if ($hw.WindowState -eq [System.Windows.WindowState]::Normal) {
            Save-HistorySize -Width $hw.ActualWidth -Height $hw.ActualHeight
        }
    }.GetNewClosure())
    $hw.Add_Closed({
        $script:historyWindow = $null
    })

    $hw.FindName("EmptyIconHost").Child = (New-Md3IconElement -Name "notifications" -Size 24 -ColorRole "onSurfaceVariant")
    if ($script:wpfIcon) { $hw.Icon = $script:wpfIcon }
    $hw.FindName("SegmentGrid").Add_SizeChanged({
        $idx = switch ($script:historyFilter) {
            "notif" { 1 }
            "clip"  { 2 }
            default { 0 }
        }
        Move-SegmentThumb -Index $idx -Instant
    })
    Refresh-HistoryView -SkipTabAnim
    $hw.Show()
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
    if ($script:historyWindow) { try { $script:historyWindow.Close() } catch {} }
    Close-AllToasts
    $app.Shutdown()
})

[void]$menu.Items.Add($historyItem)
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
                    Add-HistoryItem -Kind "clip" -Title "剪贴板已更新" -Body $preview -FullText $text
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
            if ($appName -notmatch "KDE Connect") { continue }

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

            Add-HistoryItem -Kind "notif" -Title $nTitle -Body $nBody -FullText $nBody
            Show-Md3Toast -Title $nTitle -Body $nBody -Kind "notif" -DurationMs $NotifDisplayMs
        }
    } catch {}
})
$notifTimer.Start()

$startupBody = if ($notifReady) { "剪贴板 1.5s + 手机通知 3s 均已就绪" } elseif ($notifStatusTip) { $notifStatusTip } else { "已启动" }
Show-Md3Toast -Title "MD3 通知卡片" -Body $startupBody -Kind "clip" -DurationMs 2200 -Silent

[void]$app.Run()
