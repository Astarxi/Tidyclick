# Moves or closes the app's window the way a person does (WM_CLOSE, not killing the process), for window-check.mjs.
#
#   ./scripts/window-check.ps1 -Id <process id> -Do rect | move | close | maximize
#
# Prints the window's left, top, width, height and whether it is maximized.
param([Parameter(Mandatory)] [int] $Id, [ValidateSet('rect', 'move', 'maximize', 'close')] [string] $Do = 'rect')
$ErrorActionPreference = 'Stop'

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public class Win {
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int L, T, R, B; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w, out Rect r);
    [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr w, int x, int y, int cx, int cy, bool paint);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr w, int how);
    [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr w);
}
'@

$p = Get-Process -Id $Id
for ($i = 0; $i -lt 50 -and $p.MainWindowHandle -eq 0; $i++) { Start-Sleep -Milliseconds 200; $p.Refresh() }
$w = $p.MainWindowHandle
if ($w -eq 0) { throw "Process $Id has no window" }
if ($Do -eq 'move') { [void][Win]::MoveWindow($w, 60, 40, 940, 640, $true) }
if ($Do -eq 'maximize') { [void][Win]::ShowWindow($w, 3) }
if ($Do -eq 'close') { [void]$p.CloseMainWindow() }
else {
    Start-Sleep -Milliseconds 500
    $r = New-Object Win+Rect
    [void][Win]::GetWindowRect($w, [ref]$r)
    "$($r.L) $($r.T) $($r.R - $r.L) $($r.B - $r.T) $([Win]::IsZoomed($w))"
}
