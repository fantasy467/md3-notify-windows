# MD3 Unified Theme, Token, DPI, Multi-Monitor, State-Layer & Motion Library
# Shared by clip_notify.ps1 and send_to_phone.ps1 (PowerShell 5.1 + WPF)

Add-Type -AssemblyName PresentationFramework
Add-Type -AssemblyName PresentationCore
Add-Type -AssemblyName WindowsBase
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing

if (-not ("Md3Native.DpiHelper" -as [type])) {
    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;

namespace Md3Native {
    public static class DpiHelper {
        [DllImport("user32.dll", SetLastError = true)]
        public static extern bool SetProcessDpiAwarenessContext(IntPtr dpiContext);

        [DllImport("shcore.dll")]
        public static extern int SetProcessDpiAwareness(int value);

        [DllImport("user32.dll")]
        public static extern bool SetProcessDPIAware();

        [DllImport("user32.dll")]
        public static extern IntPtr MonitorFromPoint(POINT pt, uint dwFlags);

        [DllImport("shcore.dll")]
        public static extern int GetDpiForMonitor(IntPtr hmonitor, int dpiType, out uint dpiX, out uint dpiY);

        [StructLayout(LayoutKind.Sequential)]
        public struct POINT {
            public int X;
            public int Y;
        }

        public static void EnablePerMonitorV2() {
            // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 = -4
            try {
                if (SetProcessDpiAwarenessContext(new IntPtr(-4))) return;
            } catch {}
            try {
                // PROCESS_PER_MONITOR_DPI_AWARE = 2
                if (SetProcessDpiAwareness(2) == 0) return;
            } catch {}
            try {
                SetProcessDPIAware();
            } catch {}
        }

        public static double GetScaleForPoint(int x, int y) {
            try {
                POINT pt = new POINT { X = x, Y = y };
                IntPtr hMon = MonitorFromPoint(pt, 2); // MONITOR_DEFAULTTONEAREST
                uint dpiX, dpiY;
                if (GetDpiForMonitor(hMon, 0, out dpiX, out dpiY) == 0 && dpiX > 0) {
                    return dpiX / 96.0;
                }
            } catch {}
            return 1.0;
        }
    }
}
"@
}

function Enable-Md3PerMonitorDpi {
    [Md3Native.DpiHelper]::EnablePerMonitorV2()
}

function Get-Md3ActiveWorkArea {
    try {
        $cursor = [System.Windows.Forms.Cursor]::Position
        $scr = [System.Windows.Forms.Screen]::FromPoint($cursor)
        $wa = $scr.WorkingArea
        $cx = $wa.Left + [int]($wa.Width / 2)
        $cy = $wa.Top + [int]($wa.Height / 2)
        $scale = [Md3Native.DpiHelper]::GetScaleForPoint($cx, $cy)
        if ($scale -le 0.1) { $scale = 1.0 }
        return [pscustomobject]@{
            Left   = [double]$wa.Left / $scale
            Top    = [double]$wa.Top / $scale
            Right  = [double]$wa.Right / $scale
            Bottom = [double]$wa.Bottom / $scale
            Width  = [double]$wa.Width / $scale
            Height = [double]$wa.Height / $scale
            Scale  = $scale
        }
    } catch {
        $wpfWa = [System.Windows.SystemParameters]::WorkArea
        return [pscustomobject]@{
            Left   = $wpfWa.Left
            Top    = $wpfWa.Top
            Right  = $wpfWa.Right
            Bottom = $wpfWa.Bottom
            Width  = $wpfWa.Width
            Height = $wpfWa.Height
            Scale  = 1.0
        }
    }
}

# Shape Tokens (strict M3 scale)
$script:Md3Shape = [ordered]@{
    Chip   = 8
    Card   = 20
    Dialog = 28
    Full   = 999
}

# Type Scale Tokens (strict integer M3 scale, zero arbitrary decimals)
$script:Md3Type = [ordered]@{
    TitleLarge  = 20
    TitleMedium = 16
    TitleSmall  = 14
    BodyLarge   = 16
    BodyMedium  = 14
    BodySmall   = 12
    LabelLarge  = 14
    LabelMedium = 12
    LabelSmall  = 11
}

# Motion Tokens (consistent across clip_notify & send_to_phone)
$script:Md3Motion = [ordered]@{
    EnterMs = 260
    ExitMs  = 200
    MoveMs  = 240
    OffsetY = 18.0
}

function Test-Md3SystemDarkMode {
    try {
        $val = Get-ItemPropertyValue -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize" -Name "AppsUseLightTheme" -ErrorAction Stop
        return ([int]$val -eq 0)
    } catch {
        return $false
    }
}

function Get-Md3Palette {
    param([switch]$ForceDark, [switch]$ForceLight)
    $isDark = if ($ForceDark) { $true } elseif ($ForceLight) { $false } else { Test-Md3SystemDarkMode }

    if ($isDark) {
        return [ordered]@{
            IsDark                  = $true
            primary                 = "#A8C7FA"
            onPrimary               = "#062E6F"
            primaryContainer        = "#0842A0"
            onPrimaryContainer      = "#D3E3FD"
            secondaryContainer      = "#004A77"
            onSecondaryContainer    = "#C2E7FF"
            tertiary                = "#D0BCFF"
            tertiaryContainer       = "#4F378B"
            onTertiaryContainer     = "#EADDFF"
            success                 = "#6DD58C"
            successContainer        = "#0F5223"
            onSuccessContainer      = "#C4EED0"
            error                   = "#F2B8B5"
            errorContainer          = "#8C1D18"
            onErrorContainer        = "#F9DEDC"
            surfaceContainerLowest  = "#0E0F12"
            surfaceContainerLow     = "#16181D"
            surfaceContainer        = "#1B1E24"
            surfaceContainerHigh    = "#242830"
            surfaceContainerHighest = "#2E333D"
            onSurface               = "#E3E3E3"
            onSurfaceVariant        = "#C4C7C5"
            outline                 = "#8E918F"
            outlineVariant          = "#3E424B"
            shadowColor             = "#000000"
            shadowOpacity           = 0.34
        }
    }

    return [ordered]@{
        IsDark                  = $false
        primary                 = "#0B57D0"
        onPrimary               = "#FFFFFF"
        primaryContainer        = "#D3E3FD"
        onPrimaryContainer      = "#041E49"
        secondaryContainer      = "#C2E7FF"
        onSecondaryContainer    = "#001D35"
        tertiary                = "#6750A4"
        tertiaryContainer       = "#E8DEF8"
        onTertiaryContainer     = "#21005D"
        success                 = "#137333"
        successContainer        = "#E6F4EA"
        onSuccessContainer      = "#072711"
        error                   = "#B3261E"
        errorContainer          = "#F9DEDC"
        onErrorContainer        = "#410E0B"
        surfaceContainerLowest  = "#FFFFFF"
        surfaceContainerLow     = "#F8FAFD"
        surfaceContainer        = "#F3F6FC"
        surfaceContainerHigh    = "#ECF0F7"
        surfaceContainerHighest = "#E1E6EF"
        onSurface               = "#1F1F1F"
        onSurfaceVariant        = "#444746"
        outline                 = "#747775"
        outlineVariant          = "#DCE1EA"
        shadowColor             = "#1A1C1E"
        shadowOpacity           = 0.10
    }
}

$script:Md3BrushConverter = New-Object System.Windows.Media.BrushConverter
$script:Md3Theme = Get-Md3Palette
$script:Md3FontsDir = Join-Path $PSScriptRoot "fonts"

function Update-Md3Theme {
    $script:Md3Theme = Get-Md3Palette
    return $script:Md3Theme
}

$script:Md3BrushCache = @{}
function Get-Md3Brush {
    param([string]$Role)
    $key = "$($script:Md3Theme.IsDark)|$Role"
    if ($script:Md3BrushCache.ContainsKey($key)) { return $script:Md3BrushCache[$key] }
    if (-not $script:Md3BrushConverter) {
        $script:Md3BrushConverter = New-Object System.Windows.Media.BrushConverter
    }
    $hex = $script:Md3Theme[$Role]
    if (-not $hex) { $hex = $Role }
    $b = $script:Md3BrushConverter.ConvertFromString($hex)
    if ($b -and $b.CanFreeze) { $b.Freeze() }
    $script:Md3BrushCache[$key] = $b
    return $b
}

function Get-Md3FontFamilyString {
    try {
        $sysFont = [System.Windows.SystemFonts]::MessageFontFamily.Source
        if (-not [string]::IsNullOrWhiteSpace($sysFont)) {
            if ($sysFont -match "Segoe UI Emoji") { return $sysFont }
            return "$sysFont, Segoe UI Emoji"
        }
    } catch {}
    return "Segoe UI, Segoe UI Emoji"
}

function Get-Md3MenuFont {
    try {
        if ([System.Drawing.SystemFonts]::MenuFont) {
            return [System.Drawing.SystemFonts]::MenuFont
        }
        return [System.Drawing.SystemFonts]::MessageBoxFont
    } catch {
        return $null
    }
}

$script:Md3IconFontCache = $null
function Get-Md3IconFontInfo {
    if ($null -ne $script:Md3IconFontCache) { return $script:Md3IconFontCache }
    $candidates = @(
        "MaterialSymbolsRounded.ttf",
        "MaterialSymbolsRounded-Regular.ttf",
        "MaterialSymbolsOutlined.ttf"
    )
    foreach ($name in $candidates) {
        $p = Join-Path $script:Md3FontsDir $name
        if (Test-Path -LiteralPath $p) {
            $uriDir = ([System.Uri]$script:Md3FontsDir).AbsoluteUri.TrimEnd('/') + '/'
            $famName = if ($name -like "*Outlined*") { "Material Symbols Outlined" } else { "Material Symbols Rounded" }
            $script:Md3IconFontCache = [pscustomobject]@{
                Available  = $true
                FontFamily = New-Object System.Windows.Media.FontFamily("$uriDir#$famName")
                FontFamilyStr = "$uriDir#$famName"
                Path       = $p
            }
            return $script:Md3IconFontCache
        }
    }
    $script:Md3IconFontCache = [pscustomobject]@{ Available = $false; FontFamily = $null; FontFamilyStr = ""; Path = "" }
    return $script:Md3IconFontCache
}

# Official Material Symbols codepoints + clean fallback geometry
$script:Md3Icons = @{
    notifications = [pscustomobject]@{
        Glyph = [char]0xE7F4
        Path  = "M12,22 C13.1,22 14,21.1 14,20 L10,20 C10,21.1 10.9,22 12,22 Z M18,16 L18,11 C18,7.93 16.36,5.36 13.5,4.68 L13.5,4 C13.5,3.17 12.83,2.5 12,2.5 C11.17,2.5 10.5,3.17 10.5,4 L10.5,4.68 C7.63,5.36 6,7.92 6,11 L6,16 L4,18 L4,19 L20,19 L20,18 L18,16 Z"
    }
    content_paste = [pscustomobject]@{
        Glyph = [char]0xE14F
        Path  = "M19,3 L14.82,3 C14.4,1.84 13.3,1 12,1 C10.7,1 9.6,1.84 9.18,3 L5,3 C3.9,3 3,3.9 3,5 L3,19 C3,20.1 3.9,21 5,21 L19,21 C20.1,21 21,20.1 21,19 L21,5 C21,3.9 20.1,3 19,3 Z M12,3 C12.55,3 13,3.45 13,4 C13,4.55 12.55,5 12,5 C11.45,5 11,4.55 11,4 C11,3.45 11.45,3 12,3 Z M19,19 L5,19 L5,5 L7,5 L7,8 L17,8 L17,5 L19,5 L19,19 Z"
    }
    smartphone = [pscustomobject]@{
        Glyph = [char]0xE32C
        Path  = "M17,1 L7,1 C5.9,1 5,1.9 5,3 L5,21 C5,22.1 5.9,23 7,23 L17,23 C18.1,23 19,22.1 19,21 L19,3 C19,1.9 18.1,1 17,1 Z M17,19 L7,19 L7,5 L17,5 L17,19 Z"
    }
    check_circle = [pscustomobject]@{
        Glyph = [char]0xE86C
        Path  = "M12,2 C6.48,2 2,6.48 2,12 C2,17.52 6.48,22 12,22 C17.52,22 22,17.52 22,12 C22,6.48 17.52,2 12,2 Z M10,17 L5,12 L6.41,10.59 L10,14.17 L17.59,6.58 L19,8 L10,17 Z"
    }
    error = [pscustomobject]@{
        Glyph = [char]0xE000
        Path  = "M12,2 C6.48,2 2,6.48 2,12 C2,17.52 6.48,22 12,22 C17.52,22 22,17.52 22,12 C22,6.48 17.52,2 12,2 Z M13,17 L11,17 L11,15 L13,15 L13,17 Z M13,13 L11,13 L11,7 L13,7 L13,13 Z"
    }
    upload = [pscustomobject]@{
        Glyph = [char]0xF09B
        Path  = "M9,16 L15,16 L15,10 L19,10 L12,3 L5,10 L9,10 L9,16 Z M5,18 L19,18 L19,20 L5,20 L5,18 Z"
    }
    edit = [pscustomobject]@{
        Glyph = [char]0xE3C9
        Path  = "M3,17.25 L3,21 L6.75,21 L17.81,9.94 L14.06,6.19 L3,17.25 Z M20.71,7.04 C21.1,6.65 21.1,6.02 20.71,5.63 L18.37,3.29 C17.98,2.9 17.35,2.9 16.96,3.29 L15.13,5.12 L18.88,8.87 L20.71,7.04 Z"
    }
    content_copy = [pscustomobject]@{
        Glyph = [char]0xE14D
        Path  = "M16,1 L4,1 C2.9,1 2,1.9 2,3 L2,17 L4,17 L4,3 L16,3 L16,1 Z M19,5 L8,5 C6.9,5 6,5.9 6,7 L6,21 C6,22.1 6.9,23 8,23 L19,23 C20.1,23 21,22.1 21,21 L21,7 C21,5.9 20.1,5 19,5 Z M19,21 L8,21 L8,7 L19,7 L19,21 Z"
    }
    check = [pscustomobject]@{
        Glyph = [char]0xE5CA
        Path  = "M9,16.17 L4.83,12 L3.41,13.41 L9,19 L21,7 L19.59,5.59 L9,16.17 Z"
    }
    sync = [pscustomobject]@{
        Glyph = [char]0xE627
        Path  = "M12,4 L12,1 L8,5 L12,9 L12,6 C15.31,6 18,8.69 18,12 C18,13.01 17.75,13.97 17.3,14.8 L18.76,16.26 C19.54,15.03 20,13.57 20,12 C20,7.58 16.42,4 12,4 Z M12,18 C8.69,18 6,15.31 6,12 C6,10.99 6.25,10.03 6.7,9.2 L5.24,7.74 C4.46,8.97 4,10.43 4,12 C4,16.42 7.58,20 12,20 L12,23 L16,19 L12,15 L12,18 Z"
    }
    send = [pscustomobject]@{
        Glyph = [char]0xE163
        Path  = "M2.01,21 L23,12 L2.01,3 L2,10 L17,12 L2,14 L2.01,21 Z"
    }
    save = [pscustomobject]@{
        Glyph = [char]0xE161
        Path  = "M17,3 L5,3 C3.89,3 3,3.9 3,5 L3,19 C3,20.1 3.89,21 5,21 L19,21 C20.1,21 21,20.1 21,19 L21,7 L17,3 Z M12,19 C10.34,19 9,17.66 9,16 C9,14.34 10.34,13 12,13 C13.66,13 15,14.34 15,16 C15,17.66 13.66,19 12,19 Z M15,9 L5,9 L5,5 L15,5 L15,9 Z"
    }
}

function New-Md3IconElement {
    param(
        [string]$Name,
        [double]$Size = 18,
        [string]$ColorRole = "primary"
    )
    $def = $script:Md3Icons[$Name]
    if (-not $def) { $def = $script:Md3Icons["notifications"] }
    $info = Get-Md3IconFontInfo
    $brush = Get-Md3Brush $ColorRole

    if ($info.Available) {
        $tb = New-Object System.Windows.Controls.TextBlock
        $tb.Text = [string]$def.Glyph
        $tb.FontFamily = $info.FontFamily
        $tb.FontSize = $Size
        $tb.Foreground = $brush
        $tb.HorizontalAlignment = [System.Windows.HorizontalAlignment]::Center
        $tb.VerticalAlignment = [System.Windows.VerticalAlignment]::Center
        return $tb
    }

    $path = New-Object System.Windows.Shapes.Path
    $path.Width = $Size
    $path.Height = $Size
    $path.Stretch = [System.Windows.Media.Stretch]::Uniform
    $path.Fill = $brush
    $path.HorizontalAlignment = [System.Windows.HorizontalAlignment]::Center
    $path.VerticalAlignment = [System.Windows.VerticalAlignment]::Center
    $path.Data = [System.Windows.Media.Geometry]::Parse($def.Path)
    return $path
}

function Get-Md3ResourcesXml {
    $t = $script:Md3Theme
    $chipR = $script:Md3Shape.Chip
    $cardR = $script:Md3Shape.Card
    $dialogR = $script:Md3Shape.Dialog
    $fullR = $script:Md3Shape.Full
    $focusHex = $t.primary
    $thumbIdle = $t.outlineVariant
    $thumbHover = $t.outline
    $labelLarge = $script:Md3Type.LabelLarge
    $labelMedium = $script:Md3Type.LabelMedium

    return @"
        <Style x:Key="Md3Chip" TargetType="Button">
            <Setter Property="FocusVisualStyle" Value="{x:Null}"/>
            <Setter Property="Cursor" Value="Hand"/>
            <Setter Property="FontSize" Value="$labelMedium"/>
            <Setter Property="FontWeight" Value="Medium"/>
            <Setter Property="Padding" Value="14,7"/>
            <Setter Property="BorderThickness" Value="1"/>
            <Setter Property="Template">
                <Setter.Value>
                    <ControlTemplate TargetType="Button">
                        <Grid>
                            <Border x:Name="FocusRing" CornerRadius="10" Margin="-2"
                                    BorderBrush="$focusHex" BorderThickness="2" Opacity="0" IsHitTestVisible="False"/>
                            <Border x:Name="Bd"
                                    Background="{TemplateBinding Background}"
                                    BorderBrush="{TemplateBinding BorderBrush}"
                                    BorderThickness="{TemplateBinding BorderThickness}"
                                    CornerRadius="$chipR"
                                    ClipToBounds="True">
                                <Grid>
                                    <Border x:Name="StateLayer"
                                            Background="{TemplateBinding Foreground}"
                                            CornerRadius="$chipR"
                                            Opacity="0"
                                            IsHitTestVisible="False"/>
                                    <ContentPresenter Margin="{TemplateBinding Padding}"
                                                      HorizontalAlignment="Center"
                                                      VerticalAlignment="Center"/>
                                </Grid>
                            </Border>
                        </Grid>
                        <ControlTemplate.Triggers>
                            <Trigger Property="IsMouseOver" Value="True">
                                <Setter TargetName="StateLayer" Property="Opacity" Value="0.08"/>
                            </Trigger>
                            <Trigger Property="IsPressed" Value="True">
                                <Setter TargetName="StateLayer" Property="Opacity" Value="0.12"/>
                            </Trigger>
                            <Trigger Property="IsKeyboardFocused" Value="True">
                                <Setter TargetName="FocusRing" Property="Opacity" Value="1"/>
                            </Trigger>
                        </ControlTemplate.Triggers>
                    </ControlTemplate>
                </Setter.Value>
            </Setter>
        </Style>

        <Style x:Key="Md3PillBtn" TargetType="Button">
            <Setter Property="FocusVisualStyle" Value="{x:Null}"/>
            <Setter Property="Cursor" Value="Hand"/>
            <Setter Property="FontSize" Value="$labelLarge"/>
            <Setter Property="FontWeight" Value="Medium"/>
            <Setter Property="Padding" Value="20,9"/>
            <Setter Property="BorderThickness" Value="0"/>
            <Setter Property="Template">
                <Setter.Value>
                    <ControlTemplate TargetType="Button">
                        <Grid>
                            <Border x:Name="FocusRing" CornerRadius="20" Margin="-3"
                                    BorderBrush="$focusHex" BorderThickness="2" Opacity="0" IsHitTestVisible="False"/>
                            <Border x:Name="Bd"
                                    Background="{TemplateBinding Background}"
                                    BorderBrush="{TemplateBinding BorderBrush}"
                                    BorderThickness="{TemplateBinding BorderThickness}"
                                    CornerRadius="18"
                                    ClipToBounds="True">
                                <Grid>
                                    <Border x:Name="StateLayer"
                                            Background="{TemplateBinding Foreground}"
                                            CornerRadius="18"
                                            Opacity="0"
                                            IsHitTestVisible="False"/>
                                    <ContentPresenter Margin="{TemplateBinding Padding}"
                                                      HorizontalAlignment="Center"
                                                      VerticalAlignment="Center"/>
                                </Grid>
                            </Border>
                        </Grid>
                        <ControlTemplate.Triggers>
                            <Trigger Property="IsMouseOver" Value="True">
                                <Setter TargetName="StateLayer" Property="Opacity" Value="0.08"/>
                            </Trigger>
                            <Trigger Property="IsPressed" Value="True">
                                <Setter TargetName="StateLayer" Property="Opacity" Value="0.12"/>
                            </Trigger>
                            <Trigger Property="IsKeyboardFocused" Value="True">
                                <Setter TargetName="FocusRing" Property="Opacity" Value="1"/>
                            </Trigger>
                        </ControlTemplate.Triggers>
                    </ControlTemplate>
                </Setter.Value>
            </Setter>
        </Style>

        <Style x:Key="Md3ActionBtn" TargetType="Button">
            <Setter Property="FocusVisualStyle" Value="{x:Null}"/>
            <Setter Property="Cursor" Value="Hand"/>
            <Setter Property="FontSize" Value="$labelMedium"/>
            <Setter Property="FontWeight" Value="Medium"/>
            <Setter Property="Padding" Value="12,5"/>
            <Setter Property="BorderThickness" Value="0"/>
            <Setter Property="Template">
                <Setter.Value>
                    <ControlTemplate TargetType="Button">
                        <Grid>
                            <Border x:Name="FocusRing" CornerRadius="16" Margin="-2"
                                    BorderBrush="$focusHex" BorderThickness="2" Opacity="0" IsHitTestVisible="False"/>
                            <Border x:Name="Bd"
                                    Background="{TemplateBinding Background}"
                                    CornerRadius="14"
                                    ClipToBounds="True">
                                <Grid>
                                    <Border x:Name="StateLayer"
                                            Background="{TemplateBinding Foreground}"
                                            CornerRadius="14"
                                            Opacity="0"
                                            IsHitTestVisible="False"/>
                                    <ContentPresenter Margin="{TemplateBinding Padding}"
                                                      HorizontalAlignment="Center"
                                                      VerticalAlignment="Center"/>
                                </Grid>
                            </Border>
                        </Grid>
                        <ControlTemplate.Triggers>
                            <Trigger Property="IsMouseOver" Value="True">
                                <Setter TargetName="StateLayer" Property="Opacity" Value="0.08"/>
                            </Trigger>
                            <Trigger Property="IsPressed" Value="True">
                                <Setter TargetName="StateLayer" Property="Opacity" Value="0.12"/>
                            </Trigger>
                            <Trigger Property="IsKeyboardFocused" Value="True">
                                <Setter TargetName="FocusRing" Property="Opacity" Value="1"/>
                            </Trigger>
                        </ControlTemplate.Triggers>
                    </ControlTemplate>
                </Setter.Value>
            </Setter>
        </Style>

        <Style x:Key="Md3TrackTab" TargetType="Button">
            <Setter Property="FocusVisualStyle" Value="{x:Null}"/>
            <Setter Property="Cursor" Value="Hand"/>
            <Setter Property="FontSize" Value="$labelMedium"/>
            <Setter Property="FontWeight" Value="Medium"/>
            <Setter Property="Padding" Value="12,8"/>
            <Setter Property="Background" Value="Transparent"/>
            <Setter Property="BorderThickness" Value="0"/>
            <Setter Property="Template">
                <Setter.Value>
                    <ControlTemplate TargetType="Button">
                        <Border Background="Transparent"
                                BorderBrush="{TemplateBinding BorderBrush}"
                                BorderThickness="{TemplateBinding BorderThickness}"
                                CornerRadius="16"
                                ClipToBounds="True">
                            <Grid>
                                <Border x:Name="StateLayer"
                                        Background="{TemplateBinding Foreground}"
                                        CornerRadius="16"
                                        Opacity="0"
                                        IsHitTestVisible="False"/>
                                <ContentPresenter Margin="{TemplateBinding Padding}"
                                                  HorizontalAlignment="Center"
                                                  VerticalAlignment="Center"/>
                            </Grid>
                        </Border>
                        <ControlTemplate.Triggers>
                            <Trigger Property="IsMouseOver" Value="True">
                                <Setter TargetName="StateLayer" Property="Opacity" Value="0.06"/>
                            </Trigger>
                            <Trigger Property="IsPressed" Value="True">
                                <Setter TargetName="StateLayer" Property="Opacity" Value="0.10"/>
                            </Trigger>
                        </ControlTemplate.Triggers>
                    </ControlTemplate>
                </Setter.Value>
            </Setter>
        </Style>

        <Style x:Key="Md3IconBtn" TargetType="Button">
            <Setter Property="FocusVisualStyle" Value="{x:Null}"/>
            <Setter Property="Cursor" Value="Hand"/>
            <Setter Property="Width" Value="32"/>
            <Setter Property="Height" Value="32"/>
            <Setter Property="Background" Value="Transparent"/>
            <Setter Property="BorderThickness" Value="0"/>
            <Setter Property="Template">
                <Setter.Value>
                    <ControlTemplate TargetType="Button">
                        <Grid>
                            <Border x:Name="FocusRing" CornerRadius="18" Margin="-2"
                                    BorderBrush="$focusHex" BorderThickness="2" Opacity="0" IsHitTestVisible="False"/>
                            <Border x:Name="StateLayer"
                                    Background="{TemplateBinding Foreground}"
                                    CornerRadius="16"
                                    Opacity="0"
                                    IsHitTestVisible="False"/>
                            <ContentPresenter HorizontalAlignment="Center" VerticalAlignment="Center"/>
                        </Grid>
                        <ControlTemplate.Triggers>
                            <Trigger Property="IsMouseOver" Value="True">
                                <Setter TargetName="StateLayer" Property="Opacity" Value="0.08"/>
                            </Trigger>
                            <Trigger Property="IsPressed" Value="True">
                                <Setter TargetName="StateLayer" Property="Opacity" Value="0.12"/>
                            </Trigger>
                            <Trigger Property="IsKeyboardFocused" Value="True">
                                <Setter TargetName="FocusRing" Property="Opacity" Value="1"/>
                            </Trigger>
                        </ControlTemplate.Triggers>
                    </ControlTemplate>
                </Setter.Value>
            </Setter>
        </Style>

        <Style x:Key="Md3TextBtn" TargetType="Button">
            <Setter Property="FocusVisualStyle" Value="{x:Null}"/>
            <Setter Property="Cursor" Value="Hand"/>
            <Setter Property="FontSize" Value="$labelMedium"/>
            <Setter Property="FontWeight" Value="Medium"/>
            <Setter Property="Padding" Value="12,6"/>
            <Setter Property="Background" Value="Transparent"/>
            <Setter Property="BorderThickness" Value="0"/>
            <Setter Property="Template">
                <Setter.Value>
                    <ControlTemplate TargetType="Button">
                        <Grid>
                            <Border x:Name="FocusRing" CornerRadius="18" Margin="-2"
                                    BorderBrush="$focusHex" BorderThickness="2" Opacity="0" IsHitTestVisible="False"/>
                            <Border x:Name="StateLayer"
                                    Background="{TemplateBinding Foreground}"
                                    CornerRadius="16"
                                    Opacity="0"
                                    IsHitTestVisible="False"/>
                            <ContentPresenter Margin="{TemplateBinding Padding}"
                                              HorizontalAlignment="Center"
                                              VerticalAlignment="Center"/>
                        </Grid>
                        <ControlTemplate.Triggers>
                            <Trigger Property="IsMouseOver" Value="True">
                                <Setter TargetName="StateLayer" Property="Opacity" Value="0.08"/>
                            </Trigger>
                            <Trigger Property="IsPressed" Value="True">
                                <Setter TargetName="StateLayer" Property="Opacity" Value="0.12"/>
                            </Trigger>
                            <Trigger Property="IsKeyboardFocused" Value="True">
                                <Setter TargetName="FocusRing" Property="Opacity" Value="1"/>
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
                                                <Border x:Name="ThumbBd" Background="$thumbIdle" CornerRadius="3.5"/>
                                                <ControlTemplate.Triggers>
                                                    <Trigger Property="IsMouseOver" Value="True">
                                                        <Setter TargetName="ThumbBd" Property="Background" Value="$thumbHover"/>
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
"@
}

function Invoke-Md3CardEnter {
    param($Window, $SlideTransform, [double]$StartOffsetY = 18.0)
    $ease = New-Object System.Windows.Media.Animation.CubicEase
    $ease.EasingMode = [System.Windows.Media.Animation.EasingMode]::EaseOut
    $dur = [System.Windows.Duration]::new([TimeSpan]::FromMilliseconds($script:Md3Motion.EnterMs))

    $slideAnim = New-Object System.Windows.Media.Animation.DoubleAnimation
    $slideAnim.From = $StartOffsetY
    $slideAnim.To = 0.0
    $slideAnim.Duration = $dur
    $slideAnim.EasingFunction = $ease

    $fadeAnim = New-Object System.Windows.Media.Animation.DoubleAnimation
    $fadeAnim.From = 0.0
    $fadeAnim.To = 1.0
    $fadeAnim.Duration = [System.Windows.Duration]::new([TimeSpan]::FromMilliseconds(200))
    $fadeAnim.EasingFunction = $ease

    $SlideTransform.BeginAnimation([System.Windows.Media.TranslateTransform]::YProperty, $slideAnim)
    $Window.BeginAnimation([System.Windows.Window]::OpacityProperty, $fadeAnim)
}

function Invoke-Md3CardExit {
    param($Window, $SlideTransform, [double]$EndOffsetY = 14.0, [scriptblock]$OnCompleted)
    $ease = New-Object System.Windows.Media.Animation.CubicEase
    $ease.EasingMode = [System.Windows.Media.Animation.EasingMode]::EaseOut
    $dur = [System.Windows.Duration]::new([TimeSpan]::FromMilliseconds($script:Md3Motion.ExitMs))

    $slideAnim = New-Object System.Windows.Media.Animation.DoubleAnimation
    $slideAnim.To = $EndOffsetY
    $slideAnim.Duration = $dur
    $slideAnim.EasingFunction = $ease

    $fadeAnim = New-Object System.Windows.Media.Animation.DoubleAnimation
    $fadeAnim.To = 0.0
    $fadeAnim.Duration = $dur
    $fadeAnim.EasingFunction = $ease

    if ($OnCompleted) {
        $fadeAnim.Add_Completed($OnCompleted)
    }

    $SlideTransform.BeginAnimation([System.Windows.Media.TranslateTransform]::YProperty, $slideAnim)
    $Window.BeginAnimation([System.Windows.Window]::OpacityProperty, $fadeAnim)
}
