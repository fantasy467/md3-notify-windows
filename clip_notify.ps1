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
[void][NativeMethods]::SetProcessDPIAware()

Add-Type -AssemblyName PresentationFramework
Add-Type -AssemblyName PresentationCore
Add-Type -AssemblyName WindowsBase
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing

$ClipIconData = "M19,3H14.82C14.4,1.84 13.3,1 12,1C10.7,1 9.6,1.84 9.18,3H5C3.9,3 3,3.9 3,5V19C3,20.1 3.9,21 5,21H19C20.1,21 21,20.1 21,19V5C21,3.9 20.1,3 19,3M12,3A1,1 0 0,1 13,4A1,1 0 0,1 12,5A1,1 0 0,1 11,4A1,1 0 0,1 12,3M19,19H5V5H7V7H17V5H19V19Z"
$BellIconData = "M12,22A2,2 0 0,0 14,20H10A2,2 0 0,0 12,22M18,16V11C18,7.93 16.36,5.36 13.5,4.68V4A1.5,1.5 0 0,0 12,2.5A1.5,1.5 0 0,0 10.5,4V4.68C7.63,5.36 6,7.92 6,11V16L4,18V19H20V18L18,16Z"

$brushConverter = New-Object System.Windows.Media.BrushConverter
$ClipBg = $brushConverter.ConvertFromString("#D3E3FD")
$ClipFg = $brushConverter.ConvertFromString("#0B57D0")
$NotifBg = $brushConverter.ConvertFromString("#E8DEF8")
$NotifFg = $brushConverter.ConvertFromString("#6750A4")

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
            CornerRadius="$CornerRadius"
            Background="#FFFFFF"
            BorderBrush="#E0E3EB"
            BorderThickness="1"
            Padding="16,14,18,14"
            Cursor="Hand">
        <Border.RenderTransform>
            <TranslateTransform x:Name="SlideTransform" X="0" Y="0"/>
        </Border.RenderTransform>
        <Border.Effect>
            <DropShadowEffect Color="#1A1C1E"
                              Opacity="0.16"
                              BlurRadius="22"
                              ShadowDepth="6"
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
                           FontFamily="Microsoft YaHei UI, Microsoft YaHei"
                           FontWeight="SemiBold"
                           FontSize="14"
                           Foreground="#1F1F1F"
                           TextTrimming="CharacterEllipsis"
                           Margin="0,0,0,3"/>
                <TextBlock Name="BodyText"
                           FontFamily="Microsoft YaHei UI, Microsoft YaHei"
                           FontWeight="SemiBold"
                           FontSize="13"
                           Foreground="#444746"
                           TextWrapping="Wrap"
                           MaxHeight="280"
                           LineHeight="19"
                           TextTrimming="CharacterEllipsis"/>
            </StackPanel>
        </Grid>
    </Border>
</Window>
"@

    $reader = New-Object System.Xml.XmlNodeReader $xaml
    $win = [Windows.Markup.XamlReader]::Load($reader)
    $iconBg = $win.FindName("IconBg")
    $iconPath = $win.FindName("IconPath")
    $titleText = $win.FindName("TitleText")
    $bodyText = $win.FindName("BodyText")
    $slide = $win.FindName("SlideTransform")

    if ($Kind -eq "notif") {
        $iconBg.Background = $NotifBg
        $iconPath.Fill = $NotifFg
        $iconPath.Data = [System.Windows.Media.Geometry]::Parse($BellIconData)
    } else {
        $iconBg.Background = $ClipBg
        $iconPath.Fill = $ClipFg
        $iconPath.Data = [System.Windows.Media.Geometry]::Parse($ClipIconData)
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
    $wa = [System.Windows.SystemParameters]::WorkArea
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
    $wa = [System.Windows.SystemParameters]::WorkArea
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
    $wa = [System.Windows.SystemParameters]::WorkArea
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
    $savedSize = Get-EditorSize
    $ewWidth = $savedSize.Width
    $ewHeight = $savedSize.Height

    [xml]$ex = @"
<Window xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
        xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
        Title="编辑剪贴板"
        Width="$ewWidth" Height="$ewHeight"
        MinWidth="340" MinHeight="320"
        Background="#F6F8FC"
        WindowStartupLocation="CenterScreen"
        FontFamily="Microsoft YaHei UI, Microsoft YaHei"
        TextOptions.TextFormattingMode="Ideal"
        TextOptions.TextRenderingMode="ClearType"
        UseLayoutRounding="True">
    <Grid Margin="18">
        <Grid.RowDefinitions>
            <RowDefinition Height="Auto"/>
            <RowDefinition Height="Auto"/>
            <RowDefinition Height="*"/>
        </Grid.RowDefinitions>

        <DockPanel Grid.Row="0" Margin="0,0,0,14" LastChildFill="False">
            <Button Name="DoneBtn"
                    DockPanel.Dock="Left"
                    Content="完成"
                    Padding="22,8"
                    FontSize="13.5"
                    FontWeight="SemiBold"
                    Foreground="#FFFFFF"
                    Background="#2F5E7E"
                    BorderThickness="0"
                    FocusVisualStyle="{x:Null}"
                    Cursor="Hand">
                <Button.Template>
                    <ControlTemplate TargetType="Button">
                        <Border Background="{TemplateBinding Background}"
                                CornerRadius="18"
                                Padding="{TemplateBinding Padding}">
                            <ContentPresenter HorizontalAlignment="Center" VerticalAlignment="Center"/>
                        </Border>
                    </ControlTemplate>
                </Button.Template>
            </Button>

            <Button Name="SaveTxtBtn"
                    DockPanel.Dock="Right"
                    Content="保存为 TXT"
                    Padding="16,8"
                    FontSize="12.5"
                    FontWeight="SemiBold"
                    Foreground="#0B57D0"
                    Background="#E8F0FE"
                    BorderThickness="0"
                    FocusVisualStyle="{x:Null}"
                    Cursor="Hand">
                <Button.Template>
                    <ControlTemplate TargetType="Button">
                        <Border Background="{TemplateBinding Background}"
                                CornerRadius="18"
                                Padding="{TemplateBinding Padding}">
                            <ContentPresenter HorizontalAlignment="Center" VerticalAlignment="Center"/>
                        </Border>
                    </ControlTemplate>
                </Button.Template>
            </Button>
        </DockPanel>

        <TextBlock Name="MetaText"
                   Grid.Row="1"
                   Text="剪贴板内容"
                   FontSize="12"
                   Foreground="#5F6368"
                   Margin="4,0,0,8"/>

        <Border Grid.Row="2"
                Background="#FFFFFF"
                BorderBrush="#E0E3EB"
                BorderThickness="1"
                CornerRadius="18"
                Padding="14,12">
            <TextBox Name="EditorBox"
                     FontSize="14.5"
                     Foreground="#1F1F1F"
                     Background="Transparent"
                     BorderThickness="0"
                     TextWrapping="Wrap"
                     AcceptsReturn="True"
                     VerticalScrollBarVisibility="Auto"
                     VerticalContentAlignment="Top"/>
        </Border>
    </Grid>
</Window>
"@

    $er = New-Object System.Xml.XmlNodeReader $ex
    $ew = [Windows.Markup.XamlReader]::Load($er)
    $box = $ew.FindName("EditorBox")
    $meta = $ew.FindName("MetaText")
    $doneBtn = $ew.FindName("DoneBtn")
    $saveTxtBtn = $ew.FindName("SaveTxtBtn")

    $box.Text = $InitialText
    $meta.Text = "来自剪贴板 · 共 $($box.Text.Length) 字（Ctrl+Enter 完成，Esc 取消）"

    $box.Add_TextChanged({
        $meta.Text = "来自剪贴板 · 共 $($box.Text.Length) 字（Ctrl+Enter 完成，Esc 取消）"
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

function Refresh-HistoryView {
    if (-not $script:historyWindow) { return }
    $panel = $script:historyWindow.FindName("ItemsPanel")
    $countTxt = $script:historyWindow.FindName("CountText")
    $badgeTxt = $script:historyWindow.FindName("BadgeText")
    $emptyBox = $script:historyWindow.FindName("EmptyState")
    $btnAll = $script:historyWindow.FindName("TabAll")
    $btnNotif = $script:historyWindow.FindName("TabNotif")
    $btnClip = $script:historyWindow.FindName("TabClip")
    $actionStyle = $script:historyWindow.FindResource("Md3ActionBtn")

    $activeBg     = $brushConverter.ConvertFromString("#C2E7FF")
    $activeFg     = $brushConverter.ConvertFromString("#001D35")
    $activeBorder = $brushConverter.ConvertFromString("#C2E7FF")
    $idleBg       = $brushConverter.ConvertFromString("#FFFFFF")
    $idleFg       = $brushConverter.ConvertFromString("#444746")
    $idleBorder   = $brushConverter.ConvertFromString("#DCE1EA")

    $totalCount = $script:historyList.Count
    $notifCount = @($script:historyList | Where-Object { $_.Kind -eq "notif" }).Count
    $clipCount  = @($script:historyList | Where-Object { $_.Kind -eq "clip" }).Count

    $btnAll.Content   = "全部 · $totalCount"
    $btnNotif.Content = "手机通知 · $notifCount"
    $btnClip.Content  = "剪贴板 · $clipCount"

    foreach ($pair in @(
        @($btnAll,   "all"),
        @($btnNotif, "notif"),
        @($btnClip,  "clip")
    )) {
        if ($script:historyFilter -eq $pair[1]) {
            $pair[0].Background  = $activeBg
            $pair[0].Foreground  = $activeFg
            $pair[0].BorderBrush = $activeBorder
        } else {
            $pair[0].Background  = $idleBg
            $pair[0].Foreground  = $idleFg
            $pair[0].BorderBrush = $idleBorder
        }
    }

    $panel.Children.Clear()
    $items = @($script:historyList | Where-Object {
        $script:historyFilter -eq "all" -or $_.Kind -eq $script:historyFilter
    })
    $badgeTxt.Text = "$($items.Count) 条"
    $countTxt.Text = "共 $($items.Count) 条（最多保留 $HistoryMaxItems 条）"
    $emptyBox.Visibility = if ($items.Count -eq 0) {
        [System.Windows.Visibility]::Visible
    } else {
        [System.Windows.Visibility]::Collapsed
    }

    $cardBg          = $brushConverter.ConvertFromString("#FFFFFF")
    $cardBorder      = $brushConverter.ConvertFromString("#E3E7EF")
    $cardHoverBorder = $brushConverter.ConvertFromString("#A8C7FA")
    $editBg          = $brushConverter.ConvertFromString("#E8F0FE")
    $editFg          = $brushConverter.ConvertFromString("#0B57D0")
    $copyBg          = $brushConverter.ConvertFromString("#F1F4F9")
    $copyFg          = $brushConverter.ConvertFromString("#1F1F1F")
    $copiedBg        = $brushConverter.ConvertFromString("#E6F4EA")
    $copiedFg        = $brushConverter.ConvertFromString("#137333")
    $timeFg          = $brushConverter.ConvertFromString("#747775")
    $titleFg         = $brushConverter.ConvertFromString("#1F1F1F")
    $bodyFg          = $brushConverter.ConvertFromString("#444746")

    foreach ($it in $items) {
        $card = New-Object System.Windows.Controls.Border
        $card.Background = $cardBg
        $card.BorderBrush = $cardBorder
        $card.BorderThickness = New-Object System.Windows.Thickness(1)
        $card.CornerRadius = New-Object System.Windows.CornerRadius(18)
        $card.Padding = New-Object System.Windows.Thickness(14, 12, 14, 12)
        $card.Margin = New-Object System.Windows.Thickness(0, 0, 0, 9)
        $card.Add_MouseEnter({
            param($sender, $e)
            $sender.BorderBrush = $cardHoverBorder
        }.GetNewClosure())
        $card.Add_MouseLeave({
            param($sender, $e)
            $sender.BorderBrush = $cardBorder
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
        $dot.Margin = New-Object System.Windows.Thickness(0, 1, 12, 0)
        $path = New-Object System.Windows.Shapes.Path
        $path.Width = 15; $path.Height = 15
        $path.Stretch = [System.Windows.Media.Stretch]::Uniform
        $path.HorizontalAlignment = [System.Windows.HorizontalAlignment]::Center
        $path.VerticalAlignment = [System.Windows.VerticalAlignment]::Center
        if ($it.Kind -eq "notif") {
            $dot.Background = $NotifBg
            $path.Fill = $NotifFg
            $path.Data = [System.Windows.Media.Geometry]::Parse($BellIconData)
        } else {
            $dot.Background = $ClipBg
            $path.Fill = $ClipFg
            $path.Data = [System.Windows.Media.Geometry]::Parse($ClipIconData)
        }
        $dot.Child = $path
        [System.Windows.Controls.Grid]::SetColumn($dot, 0)
        [void]$grid.Children.Add($dot)

        $sp = New-Object System.Windows.Controls.StackPanel
        $head = New-Object System.Windows.Controls.DockPanel
        $timeBlock = New-Object System.Windows.Controls.TextBlock
        $timeBlock.Text = $it.Time
        $timeBlock.FontSize = 11
        $timeBlock.Foreground = $timeFg
        $timeBlock.Margin = New-Object System.Windows.Thickness(8, 2, 0, 0)
        [System.Windows.Controls.DockPanel]::SetDock($timeBlock, [System.Windows.Controls.Dock]::Right)
        [void]$head.Children.Add($timeBlock)

        $titleBlock = New-Object System.Windows.Controls.TextBlock
        $titleBlock.Text = $it.Title
        $titleBlock.FontSize = 13.5
        $titleBlock.FontWeight = [System.Windows.FontWeights]::SemiBold
        $titleBlock.Foreground = $titleFg
        $titleBlock.TextTrimming = [System.Windows.TextTrimming]::CharacterEllipsis
        [void]$head.Children.Add($titleBlock)
        [void]$sp.Children.Add($head)

        if ($it.Body) {
            $bodyBlock = New-Object System.Windows.Controls.TextBlock
            $bodyBlock.Text = $it.Body
            $bodyBlock.FontSize = 12.5
            $bodyBlock.Foreground = $bodyFg
            $bodyBlock.TextWrapping = [System.Windows.TextWrapping]::Wrap
            $bodyBlock.MaxHeight = 96
            $bodyBlock.TextTrimming = [System.Windows.TextTrimming]::CharacterEllipsis
            $bodyBlock.Margin = New-Object System.Windows.Thickness(0, 4, 0, 0)
            [void]$sp.Children.Add($bodyBlock)
        }
        [System.Windows.Controls.Grid]::SetColumn($sp, 1)
        [void]$grid.Children.Add($sp)

        $copyText = if ($it.Full) { $it.Full } else { $it.Title }
        $btnPanel = New-Object System.Windows.Controls.StackPanel
        $btnPanel.Orientation = [System.Windows.Controls.Orientation]::Horizontal
        $btnPanel.VerticalAlignment = [System.Windows.VerticalAlignment]::Center
        $btnPanel.Margin = New-Object System.Windows.Thickness(10, 0, 0, 0)

        $editBtn = New-Object System.Windows.Controls.Button
        $editBtn.Style = $actionStyle
        $editBtn.Content = "编辑"
        $editBtn.Tag = $copyText
        $editBtn.Margin = New-Object System.Windows.Thickness(0, 0, 6, 0)
        $editBtn.Background = $editBg
        $editBtn.Foreground = $editFg
        $editBtn.Add_Click({
            param($sender, $e)
            Show-ClipboardEditor -InitialText ([string]$sender.Tag)
        })
        [void]$btnPanel.Children.Add($editBtn)

        $copyBtn = New-Object System.Windows.Controls.Button
        $copyBtn.Style = $actionStyle
        $copyBtn.Content = "复制"
        $copyBtn.Tag = $copyText
        $copyBtn.VerticalAlignment = [System.Windows.VerticalAlignment]::Center
        $copyBtn.Background = $copyBg
        $copyBtn.Foreground = $copyFg
        $copyBtn.Add_Click({
            param($sender, $e)
            try {
                $val = [string]$sender.Tag
                $script:suppressNextClipToast = $true
                $script:lastText = $val
                [System.Windows.Forms.Clipboard]::SetText($val)
                $sender.Content = "已复制"
                $sender.Background = $copiedBg
                $sender.Foreground = $copiedFg
            } catch {}
        }.GetNewClosure())
        [void]$btnPanel.Children.Add($copyBtn)
        [System.Windows.Controls.Grid]::SetColumn($btnPanel, 2)
        [void]$grid.Children.Add($btnPanel)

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
    $savedHistorySize = Get-HistorySize
    $hwWidth = $savedHistorySize.Width
    $hwHeight = $savedHistorySize.Height
    [xml]$hx = @"
<Window xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
        xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
        Title="MD3 通知记录"
        Width="$hwWidth" Height="$hwHeight"
        MinWidth="380" MinHeight="420"
        Background="#F3F6FC"
        WindowStartupLocation="CenterScreen"
        FontFamily="Microsoft YaHei UI, Microsoft YaHei"
        TextOptions.TextFormattingMode="Ideal"
        TextOptions.TextRenderingMode="ClearType"
        UseLayoutRounding="True">
    <Window.Resources>
        <Style x:Key="Md3Chip" TargetType="Button">
            <Setter Property="FocusVisualStyle" Value="{x:Null}"/>
            <Setter Property="Cursor" Value="Hand"/>
            <Setter Property="FontSize" Value="12.5"/>
            <Setter Property="FontWeight" Value="SemiBold"/>
            <Setter Property="Padding" Value="15,7"/>
            <Setter Property="BorderThickness" Value="1"/>
            <Setter Property="Template">
                <Setter.Value>
                    <ControlTemplate TargetType="Button">
                        <Border x:Name="Bd"
                                Background="{TemplateBinding Background}"
                                BorderBrush="{TemplateBinding BorderBrush}"
                                BorderThickness="{TemplateBinding BorderThickness}"
                                CornerRadius="16"
                                Padding="{TemplateBinding Padding}">
                            <ContentPresenter HorizontalAlignment="Center" VerticalAlignment="Center"/>
                        </Border>
                        <ControlTemplate.Triggers>
                            <Trigger Property="IsMouseOver" Value="True">
                                <Setter TargetName="Bd" Property="Opacity" Value="0.88"/>
                            </Trigger>
                            <Trigger Property="IsPressed" Value="True">
                                <Setter TargetName="Bd" Property="Opacity" Value="0.76"/>
                            </Trigger>
                        </ControlTemplate.Triggers>
                    </ControlTemplate>
                </Setter.Value>
            </Setter>
        </Style>

        <Style x:Key="Md3ActionBtn" TargetType="Button">
            <Setter Property="FocusVisualStyle" Value="{x:Null}"/>
            <Setter Property="Cursor" Value="Hand"/>
            <Setter Property="FontSize" Value="11.5"/>
            <Setter Property="FontWeight" Value="SemiBold"/>
            <Setter Property="Padding" Value="11,5"/>
            <Setter Property="BorderThickness" Value="0"/>
            <Setter Property="Template">
                <Setter.Value>
                    <ControlTemplate TargetType="Button">
                        <Border x:Name="Bd"
                                Background="{TemplateBinding Background}"
                                CornerRadius="14"
                                Padding="{TemplateBinding Padding}">
                            <ContentPresenter HorizontalAlignment="Center" VerticalAlignment="Center"/>
                        </Border>
                        <ControlTemplate.Triggers>
                            <Trigger Property="IsMouseOver" Value="True">
                                <Setter TargetName="Bd" Property="Opacity" Value="0.85"/>
                            </Trigger>
                            <Trigger Property="IsPressed" Value="True">
                                <Setter TargetName="Bd" Property="Opacity" Value="0.72"/>
                            </Trigger>
                        </ControlTemplate.Triggers>
                    </ControlTemplate>
                </Setter.Value>
            </Setter>
        </Style>

        <Style TargetType="{x:Type ScrollBar}">
            <Setter Property="Width" Value="7"/>
            <Setter Property="MinWidth" Value="7"/>
            <Setter Property="Background" Value="Transparent"/>
            <Setter Property="Template">
                <Setter.Value>
                    <ControlTemplate TargetType="{x:Type ScrollBar}">
                        <Grid Background="Transparent" Margin="2,4,0,4">
                            <Track x:Name="PART_Track" IsDirectionReversed="True">
                                <Track.Thumb>
                                    <Thumb>
                                        <Thumb.Template>
                                            <ControlTemplate TargetType="Thumb">
                                                <Border x:Name="ThumbBd" Background="#CBD2DF" CornerRadius="3.5"/>
                                                <ControlTemplate.Triggers>
                                                    <Trigger Property="IsMouseOver" Value="True">
                                                        <Setter TargetName="ThumbBd" Property="Background" Value="#9AA3B2"/>
                                                    </Trigger>
                                                </ControlTemplate.Triggers>
                                            </ControlTemplate>
                                        </Thumb.Template>
                                    </Thumb>
                                </Track.Thumb>
                            </Track>
                        </Grid>
                    </ControlTemplate>
                </Setter.Value>
            </Setter>
        </Style>
    </Window.Resources>

    <Grid Margin="18,16,18,14">
        <Grid.RowDefinitions>
            <RowDefinition Height="Auto"/>
            <RowDefinition Height="*"/>
            <RowDefinition Height="Auto"/>
        </Grid.RowDefinitions>

        <StackPanel Grid.Row="0" Margin="0,0,0,12">
            <DockPanel LastChildFill="False">
                <StackPanel DockPanel.Dock="Left" Orientation="Horizontal" VerticalAlignment="Center">
                    <Border Width="32" Height="32" CornerRadius="16" Background="#D3E3FD" Margin="0,0,10,0">
                        <Path Width="16" Height="16" Stretch="Uniform" Fill="#0B57D0"
                              HorizontalAlignment="Center" VerticalAlignment="Center"
                              Data="M12,22 C13.1,22 14,21.1 14,20 L10,20 C10,21.1 10.9,22 12,22 Z M18,16 L18,11 C18,7.93 16.36,5.36 13.5,4.68 L13.5,4 C13.5,3.17 12.83,2.5 12,2.5 C11.17,2.5 10.5,3.17 10.5,4 L10.5,4.68 C7.63,5.36 6,7.92 6,11 L6,16 L4,18 L4,19 L20,19 L20,18 L18,16 Z"/>
                    </Border>
                    <StackPanel VerticalAlignment="Center">
                        <TextBlock Text="通知与剪贴板记录" FontSize="17" FontWeight="SemiBold" Foreground="#1F1F1F"/>
                    </StackPanel>
                </StackPanel>
                <Border DockPanel.Dock="Right" Background="#E8F0FE" CornerRadius="12" Padding="10,4" VerticalAlignment="Center">
                    <TextBlock Name="BadgeText" Text="0 条" FontSize="11.5" FontWeight="SemiBold" Foreground="#0B57D0"/>
                </Border>
            </DockPanel>

            <StackPanel Orientation="Horizontal" Margin="0,12,0,0">
                <Button Name="TabAll"   Style="{StaticResource Md3Chip}" Content="全部"     Margin="0,0,8,0"/>
                <Button Name="TabNotif" Style="{StaticResource Md3Chip}" Content="手机通知" Margin="0,0,8,0"/>
                <Button Name="TabClip"  Style="{StaticResource Md3Chip}" Content="剪贴板"   Margin="0,0,0,0"/>
            </StackPanel>
        </StackPanel>

        <ScrollViewer Grid.Row="1" VerticalScrollBarVisibility="Auto" Padding="0,0,4,0">
            <Grid>
                <StackPanel Name="ItemsPanel"/>
                <StackPanel Name="EmptyState"
                            HorizontalAlignment="Center"
                            VerticalAlignment="Center"
                            Margin="0,56,0,0"
                            Visibility="Collapsed">
                    <Border Width="52" Height="52" CornerRadius="26" Background="#E8ECF3" HorizontalAlignment="Center" Margin="0,0,0,10">
                        <Path Width="22" Height="22" Stretch="Uniform" Fill="#747775"
                              HorizontalAlignment="Center" VerticalAlignment="Center"
                              Data="M12,22 C13.1,22 14,21.1 14,20 L10,20 C10,21.1 10.9,22 12,22 Z M18,16 L18,11 C18,7.93 16.36,5.36 13.5,4.68 L13.5,4 C13.5,3.17 12.83,2.5 12,2.5 C11.17,2.5 10.5,3.17 10.5,4 L10.5,4.68 C7.63,5.36 6,7.92 6,11 L6,16 L4,18 L4,19 L20,19 L20,18 L18,16 Z"/>
                    </Border>
                    <TextBlock Text="暂无记录" FontSize="14" FontWeight="SemiBold" Foreground="#444746" HorizontalAlignment="Center"/>
                    <TextBlock Text="新通知或复制内容会自动保存在这里" FontSize="12" Foreground="#747775" HorizontalAlignment="Center" Margin="0,4,0,0"/>
                </StackPanel>
            </Grid>
        </ScrollViewer>

        <DockPanel Grid.Row="2" Margin="0,12,0,0">
            <Button Name="ClearBtn"
                    Style="{StaticResource Md3ActionBtn}"
                    Content="清空记录"
                    DockPanel.Dock="Right"
                    Padding="15,7"
                    FontSize="12"
                    Background="#FCE8E6"
                    Foreground="#B3261E"/>
            <TextBlock Name="CountText"
                       Text=""
                       FontSize="12"
                       Foreground="#5F6368"
                       VerticalAlignment="Center"
                       Margin="2,0,0,0"/>
        </DockPanel>
    </Grid>
</Window>
"@
    $hr = New-Object System.Xml.XmlNodeReader $hx
    $hw = [Windows.Markup.XamlReader]::Load($hr)
    $script:historyWindow = $hw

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

    if ($script:wpfIcon) { $hw.Icon = $script:wpfIcon }
    Refresh-HistoryView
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
