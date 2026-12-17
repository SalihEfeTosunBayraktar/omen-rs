# Launches a build of omen-rs, then reports flyout visibility, idle CPU and memory, and optionally
# captures the live flyout window (PrintWindow) to a PNG. Stops the process it started.
# Usage: pwsh tools/verify-flyout.ps1 -Exe target/release/omen-rs.exe -Arguments --minimized
#        pwsh tools/verify-flyout.ps1 -Arguments --show -DelayMs 2500 -Out tools/out/live.png
param(
    [string]$Exe = "target/release/omen-rs.exe",
    [string[]]$Arguments = @("--minimized"),
    [int]$DelayMs = 4000,
    [int]$IdleSeconds = 3,
    [string]$Out = ""
)
Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class FlyoutProbe {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint f);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  public static IntPtr Find(uint target, string cls) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); var sb = new StringBuilder(256);
      GetClassName(h, sb, 256); if (p == target && sb.ToString() == cls) found = h; return true; }, IntPtr.Zero);
    return found;
  }
}
'@
[void][FlyoutProbe]::SetProcessDPIAware()
$proc = Start-Process -FilePath (Resolve-Path $Exe) -ArgumentList $Arguments -PassThru
try {
    Start-Sleep -Milliseconds $DelayMs
    $hwnd = [FlyoutProbe]::Find([uint32]$proc.Id, "OmenRsFlyoutWindow")
    $proc.Refresh(); $cpu0 = $proc.TotalProcessorTime.TotalMilliseconds
    Start-Sleep -Seconds $IdleSeconds
    $proc.Refresh(); $cpu1 = $proc.TotalProcessorTime.TotalMilliseconds
    $pct = ($cpu1 - $cpu0) / ($IdleSeconds * 1000) / [Environment]::ProcessorCount * 100
    "hwnd=$hwnd visible=$([FlyoutProbe]::IsWindowVisible($hwnd)) cpu_pct=$([math]::Round($pct, 3)) " +
        "ws_mb=$([math]::Round($proc.WorkingSet64 / 1MB, 1)) private_mb=$([math]::Round($proc.PrivateMemorySize64 / 1MB, 1))"
    if ($Out -and [FlyoutProbe]::IsWindowVisible($hwnd)) {
        $r = New-Object FlyoutProbe+RECT; [void][FlyoutProbe]::GetWindowRect($hwnd, [ref]$r)
        $bmp = New-Object System.Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T)
        $g = [System.Drawing.Graphics]::FromImage($bmp); $hdc = $g.GetHdc()
        [void][FlyoutProbe]::PrintWindow($hwnd, $hdc, 2); $g.ReleaseHdc($hdc); $g.Dispose()
        $black = 0; $samples = 0
        for ($x = 0; $x -lt $bmp.Width; $x += 7) { for ($y = 0; $y -lt $bmp.Height; $y += 7) {
            $c = $bmp.GetPixel($x, $y); $samples++; if ($c.R + $c.G + $c.B -lt 6) { $black++ } } }
        $bmp.Save($Out)
        "captured=$Out size=$($bmp.Width)x$($bmp.Height) pure_black_samples=$black/$samples"
    }
} finally {
    Stop-Process -Id $proc.Id -ErrorAction SilentlyContinue
}
