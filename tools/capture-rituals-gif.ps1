param(
    [string]$Out = "",
    [int]$IntervalMs = 100,
    [int]$HoldMs = 3600,
    [int]$Width = 1024,
    [int]$Fps = 10,
    [string]$Python = "python"
)

$ErrorActionPreference = "Stop"
$repo = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
if (-not $Out) { $Out = Join-Path $repo "docs\rituals-avatar-progression.gif" }
elseif (-not [System.IO.Path]::IsPathRooted($Out)) { $Out = Join-Path $repo $Out }
$app = Join-Path $repo "build\lilith.exe"
if (-not (Test-Path -LiteralPath $app -PathType Leaf)) {
    throw "lilith.exe not found at '$app'. Run tools/build.ps1 first."
}

Add-Type -AssemblyName System.Drawing
if (-not ([System.Management.Automation.PSTypeName]'Win32GifCapture').Type) {
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class Win32GifCapture {
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int n);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
    [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint idAttach, uint idAttachTo, bool fAttach);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT r);
    [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr hWnd, int attr, out RECT r, int size);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, UIntPtr e);
    public struct RECT { public int Left, Top, Right, Bottom; }
}
'@
}
[Win32GifCapture]::SetProcessDPIAware() | Out-Null

# Reference geometry measured on the 1280x760 logical (1942x1196 physical @150%) window.
$RefW = 1942.0
$RefH = 1196.0
$SleepBtnX = 497.0
$AwakenBtnX = 663.0
$SimBtnY = 837.0

function Get-WindowRect([IntPtr]$hwnd) {
    $r = New-Object Win32GifCapture+RECT
    [Win32GifCapture]::GetWindowRect($hwnd, [ref]$r) | Out-Null
    return @{ Left = $r.Left; Top = $r.Top; Width = ($r.Right - $r.Left); Height = ($r.Bottom - $r.Top) }
}

function Get-CaptureRect([IntPtr]$hwnd) {
    $r = New-Object Win32GifCapture+RECT
    $hr = [Win32GifCapture]::DwmGetWindowAttribute($hwnd, 9, [ref]$r, 16)
    if ($hr -eq 0 -and $r.Right -gt $r.Left -and $r.Bottom -gt $r.Top) {
        return @{ Left = $r.Left; Top = $r.Top; Width = ($r.Right - $r.Left); Height = ($r.Bottom - $r.Top) }
    }
    return Get-WindowRect $hwnd
}

function Set-LiveForeground([IntPtr]$hwnd) {
    [uint32]$pidDummy = 0
    $targetTid = [Win32GifCapture]::GetWindowThreadProcessId($hwnd, [ref]$pidDummy)
    $curTid = [Win32GifCapture]::GetCurrentThreadId()
    [Win32GifCapture]::ShowWindow($hwnd, 9) | Out-Null
    [Win32GifCapture]::AttachThreadInput($curTid, $targetTid, $true) | Out-Null
    [Win32GifCapture]::SetForegroundWindow($hwnd) | Out-Null
    [Win32GifCapture]::BringWindowToTop($hwnd) | Out-Null
    [Win32GifCapture]::AttachThreadInput($curTid, $targetTid, $false) | Out-Null
    Start-Sleep -Milliseconds 180
}

function Invoke-WindowClick([IntPtr]$hwnd, [double]$refX, [double]$refY) {
    Set-LiveForeground $hwnd
    $r = Get-WindowRect $hwnd
    $sx = $r.Width / $RefW
    $sy = $r.Height / $RefH
    $x = [int]($r.Left + [Math]::Round($refX * $sx))
    $y = [int]($r.Top + [Math]::Round($refY * $sy))
    [Win32GifCapture]::SetCursorPos($x, $y) | Out-Null
    Start-Sleep -Milliseconds 80
    [Win32GifCapture]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 90
    [Win32GifCapture]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 60
}

function Save-WindowFrame([IntPtr]$hwnd, [string]$path) {
    $r = Get-CaptureRect $hwnd
    $bmp = New-Object System.Drawing.Bitmap $r.Width, $r.Height
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($r.Left, $r.Top, 0, 0, (New-Object System.Drawing.Size $r.Width, $r.Height))
    $g.Dispose()
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
}

$temp = Join-Path $repo "build\gif-capture"
if (Test-Path -LiteralPath $temp) { Remove-Item -LiteralPath $temp -Recurse -Force }
$framesDir = Join-Path $temp "frames"
New-Item -ItemType Directory -Force -Path $framesDir | Out-Null
$log = Join-Path $temp "app.log"
$errLog = Join-Path $temp "app.err.log"

Write-Host "Launching Lilith in The Rituals..."
$proc = Start-Process -FilePath $app -ArgumentList @("--workspace", "rituals") -WorkingDirectory $repo -PassThru -RedirectStandardOutput $log -RedirectStandardError $errLog
try {
    $deadline = (Get-Date).AddSeconds(25)
    $ready = $false
    while ((Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 250
        $proc.Refresh()
        if ($proc.HasExited) { throw "Lilith exited early (code $($proc.ExitCode))." }
        $txt = ""
        if (Test-Path -LiteralPath $log) {
            try { $txt = Get-Content -LiteralPath $log -Raw -ErrorAction Stop } catch { $txt = "" }
        }
        if ($proc.MainWindowHandle -ne 0 -and $txt -match "Rust HTTP engine active") { $ready = $true; break }
    }
    if (-not $ready) { throw "Timed out waiting for Lilith window and engines to load." }
    Start-Sleep -Milliseconds 1100
    $hwnd = $proc.MainWindowHandle
    Set-LiveForeground $hwnd

    Write-Host "Settling vampire to Sleep..."
    Invoke-WindowClick $hwnd $SleepBtnX $SimBtnY
    Invoke-WindowClick $hwnd $SleepBtnX $SimBtnY
    Start-Sleep -Milliseconds 3800

    $index = 0
    Save-WindowFrame $hwnd (Join-Path $framesDir ("frame-{0:D4}.png" -f $index))
    $index++

    $fromSleepToAwake = $true
    while ($true) {
        $label = if ($fromSleepToAwake) { "Awaken" } else { "Sleep" }
        $btnX = if ($fromSleepToAwake) { $AwakenBtnX } else { $SleepBtnX }
        Write-Host "Capturing $label progression..."
        Invoke-WindowClick $hwnd $btnX $SimBtnY
        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        $next = 0
        while ($sw.ElapsedMilliseconds -lt $HoldMs) {
            $due = $next * $IntervalMs
            if ($sw.ElapsedMilliseconds -ge $due) {
                Save-WindowFrame $hwnd (Join-Path $framesDir ("frame-{0:D4}.png" -f $index))
                $index++
                $next++
            } else {
                Start-Sleep -Milliseconds 8
            }
        }
        if (-not $fromSleepToAwake) { break }
        $fromSleepToAwake = $false
    }
}
finally {
    if ($proc) {
        if (-not $proc.HasExited) { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue }
        try { $proc.WaitForExit(3000) | Out-Null } catch { }
        try { $proc.Dispose() } catch { }
    }
}

$pyScript = @'
import glob, os, sys
from PIL import Image

frames_dir, out_path, width, fps = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
files = sorted(glob.glob(os.path.join(frames_dir, "frame-*.png")))
frames = []
last = None
for f in files:
    im = Image.open(f).convert("RGB")
    key = im.tobytes()
    if key == last:
        continue
    frames.append(im)
    last = key
if not frames:
    raise SystemExit("no frames captured")
height = max(1, int(round(frames[0].height * width / frames[0].width)))
resized = [im.resize((width, height), Image.Resampling.LANCZOS) for im in frames]
quantized = [im.quantize(colors=256, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.FLOYDSTEINBERG) for im in resized]
os.makedirs(os.path.dirname(os.path.abspath(out_path)), exist_ok=True)
duration = max(20, int(round(1000.0 / max(1, fps))))
quantized[0].save(out_path, save_all=True, append_images=quantized[1:], loop=0, duration=duration, optimize=True, disposal=2)
print(f"Wrote {out_path} ({len(frames)} frames, {width}x{height} at {1000.0/duration:.1f} fps)")
'@
$pyPath = Join-Path $temp "make_gif.py"
Set-Content -LiteralPath $pyPath -Value $pyScript -Encoding UTF8
& $Python -I $pyPath $framesDir $Out $Width $Fps
if ($LASTEXITCODE -ne 0) { throw "GIF assembly failed with exit code $LASTEXITCODE." }
if (Test-Path -LiteralPath $temp) {
    Start-Sleep -Milliseconds 200
    Remove-Item -LiteralPath $temp -Recurse -Force -ErrorAction SilentlyContinue
}
Write-Host "Saved $Out"
