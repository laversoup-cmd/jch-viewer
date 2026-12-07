param(
  [string]$Out = "C:/Users/wil/WorkBuddy/2026-12-02-22-13-23/probe.png",
  [string]$Act = "shot",
  [string]$Proc = "ex9000",
  [int]$X = 0,
  [int]$Y = 0,
  [int]$X2 = 0,
  [int]$Y2 = 0
)

Add-Type -AssemblyName System.Drawing

if (-not ("W32" -as [type])) {
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class W32 {
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, int d, IntPtr e);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint f, IntPtr e);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
}
"@
}

$p = Get-Process $Proc -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
if (-not $p) { "NO_WINDOW"; exit 1 }
$h = $p.MainWindowHandle

function Shot([string]$path) {
  $r = New-Object W32+RECT
  [void][W32]::GetWindowRect($h, [ref]$r)
  $w = $r.R - $r.L; $ht = $r.B - $r.T
  $bmp = New-Object System.Drawing.Bitmap $w, $ht
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $hdc = $g.GetHdc()
  [void][W32]::PrintWindow($h, $hdc, 2)
  $g.ReleaseHdc($hdc)
  $g.Dispose()
  $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
  $bmp.Dispose()
}

[void][W32]::ShowWindow($h, 9)          # SW_RESTORE
[void][W32]::SetWindowPos($h, [IntPtr](-1), 0, 0, 0, 0, 0x0001 -bor 0x0002)  # HWND_TOPMOST, 不移动不改尺寸
[void][W32]::SetForegroundWindow($h)
Start-Sleep -Milliseconds 350
# 置顶只用于保证点击落在本窗口；测完还原，避免影响用户其它操作
$script:restoreTop = $true

switch ($Act) {
  "shot" { Shot $Out }
  "click" {
    [void][W32]::SetCursorPos($X, $Y); Start-Sleep -Milliseconds 120
    [W32]::mouse_event(0x0002, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 80
    [W32]::mouse_event(0x0004, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 250
    Shot $Out
  }
  "click2" {
    [void][W32]::SetCursorPos($X, $Y); Start-Sleep -Milliseconds 150
    [W32]::mouse_event(0x0002, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 90
    [W32]::mouse_event(0x0004, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 400
    [void][W32]::SetCursorPos($X2, $Y2); Start-Sleep -Milliseconds 150
    [W32]::mouse_event(0x0002, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 90
    [W32]::mouse_event(0x0004, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 600
    Shot $Out
  }
  "drag" {
    [void][W32]::SetCursorPos($X, $Y); Start-Sleep -Milliseconds 120
    [W32]::mouse_event(0x0002, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 60
    for ($i = 1; $i -le 12; $i++) {
      $nx = $X + [int](($X2 - $X) * $i / 12)
      $ny = $Y + [int](($Y2 - $Y) * $i / 12)
      [void][W32]::SetCursorPos($nx, $ny); Start-Sleep -Milliseconds 20
    }
    Start-Sleep -Milliseconds 100
    [W32]::mouse_event(0x0004, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 250
    Shot $Out
  }
  "undo" {
    [W32]::keybd_event(0x11, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 40
    [W32]::keybd_event(0x5A, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 60
    [W32]::keybd_event(0x5A, 0, 2, [IntPtr]::Zero); Start-Sleep -Milliseconds 40
    [W32]::keybd_event(0x11, 0, 2, [IntPtr]::Zero); Start-Sleep -Milliseconds 300
    Shot $Out
  }
  "key" {
    [W32]::keybd_event([byte]$X, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 60
    [W32]::keybd_event([byte]$X, 0, 2, [IntPtr]::Zero); Start-Sleep -Milliseconds 300
    Shot $Out
  }
  "ctrl" {
    [W32]::keybd_event(0x11, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 60
    [W32]::keybd_event([byte]$X, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 80
    [W32]::keybd_event([byte]$X, 0, 2, [IntPtr]::Zero); Start-Sleep -Milliseconds 60
    [W32]::keybd_event(0x11, 0, 2, [IntPtr]::Zero); Start-Sleep -Milliseconds 500
    Shot $Out
  }
  "geom" {
    $r = New-Object W32+RECT
    [void][W32]::GetWindowRect($h, [ref]$r)
    "RECT $($r.L) $($r.T) $($r.R) $($r.B)"
  }
}

if ($script:restoreTop) {
  [void][W32]::SetWindowPos($h, [IntPtr](-2), 0, 0, 0, 0, 0x0001 -bor 0x0002)  # HWND_NOTOPMOST
}
