# Runs "tidyclick.exe --scan-to=<file>" and checks that nobody at the screen would notice: the window in
# front stays in front, and no window appears. Changes nothing.
#
#   ./scripts/quiet-check.ps1 -Exe <path to tidyclick.exe> -Out <file.json> [-SelfTest]
#
# -SelfTest (for CI): puts a window in front first, and afterwards opens the app the normal way to prove
# that this check does notice windows.
param([Parameter(Mandatory)] [string] $Exe, [Parameter(Mandatory)] [string] $Out, [switch] $SelfTest)
$ErrorActionPreference = 'Stop'

Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Threading;

public class ScreenWatch {
    delegate bool Each(IntPtr window, IntPtr state);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool EnumWindows(Each each, IntPtr state);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);

    readonly HashSet<IntPtr> known = new HashSet<IntPtr>();
    readonly Thread thread;
    volatile bool stop;
    IntPtr front;
    public readonly List<string> Fronts = new List<string>();
    public readonly List<string> Windows = new List<string>();
    public int Looks;

    public ScreenWatch() {
        Look(true);
        thread = new Thread(() => { while (!stop) { Look(false); Thread.Sleep(5); } });
        thread.IsBackground = true;
        thread.Start();
    }

    public void Stop() { stop = true; thread.Join(); }

    static string Owner(IntPtr window) {
        uint id;
        GetWindowThreadProcessId(window, out id);
        try { return Process.GetProcessById((int)id).ProcessName; } catch { return "process " + id; }
    }

    void Look(bool first) {
        Looks++;
        IntPtr now = GetForegroundWindow();
        // No window is in front for a moment while the person switches between two
        if (now != IntPtr.Zero && now != front) {
            if (!first) Fronts.Add(Owner(now));
            front = now;
        }
        EnumWindows((window, state) => {
            if (IsWindowVisible(window) && known.Add(window) && !first) Windows.Add(Owner(window));
            return true;
        }, IntPtr.Zero);
    }

    public static string Front() { IntPtr w = GetForegroundWindow(); return w == IntPtr.Zero ? "nothing" : Owner(w); }
}
'@

$name = [IO.Path]::GetFileNameWithoutExtension($Exe)
if ($SelfTest) {
    $front = Start-Process notepad -PassThru
    Start-Sleep 4
}
Write-Host "In front: $([ScreenWatch]::Front())"

$watch = [ScreenWatch]::new()
$clock = [Diagnostics.Stopwatch]::StartNew()
$run = Start-Process -FilePath $Exe -ArgumentList "--scan-to=`"$Out`"" -PassThru -Wait
$seconds = [math]::Round($clock.Elapsed.TotalSeconds, 1)
$watch.Stop()
Write-Host "Scan: exit code $($run.ExitCode), $seconds s, looked at the screen $($watch.Looks) times"
Write-Host "Came to the front: $(if ($watch.Fronts.Count) { $watch.Fronts -join ', ' } else { 'nothing' })"
Write-Host "New windows: $(if ($watch.Windows.Count) { $watch.Windows -join ', ' } else { 'none' })"

if ($run.ExitCode -eq 0) {
    $items = (Get-Content $Out -Raw | ConvertFrom-Json).items
    $slow = $items | Where-Object costMs -ne $null | Sort-Object costMs -Descending | Select-Object -First 8
    Write-Host "Slowest extensions: $(($slow | ForEach-Object { "$($_.name) $($_.costMs) ms" }) -join ', ')"
    # Commands whose menu text comes from a component, not from the registry: it was asked for it
    $asked = @($items | Where-Object { $_.kind -eq 'staticVerb' -and $_.menuRows })
    Write-Host "Named by their component: $(if ($asked) { $asked.name -join ', ' } else { 'none' })"
}

$bad = @()
if ($run.ExitCode -ne 0) { $bad += 'The scan failed' }
else {
    # A place whose menu does not come in time is asked for once more, so all of them have to be there
    $menus = (Get-Content $Out -Raw | ConvertFrom-Json).classicRows
    $missing = 'file', 'image', 'folder', 'background', 'drive' | Where-Object { -not $menus.$_ }
    if ($missing) { $bad += "The scan has no menu for: $($missing -join ', ')" }
}
# CI installs Notepad++, which registers one of these
if ($SelfTest -and -not $asked) { $bad += 'No component was asked for its menu text' }
if ($watch.Fronts -contains $name) { $bad += 'Tidyclick came to the front' }
if ($watch.Windows -contains $name) { $bad += 'Tidyclick opened a window' }

if ($SelfTest) {
    if ($watch.Fronts.Count -or $watch.Windows.Count) { $bad += 'Something moved on the screen' }
    $watch = [ScreenWatch]::new()
    $app = Start-Process -FilePath $Exe -PassThru
    Start-Sleep 12
    $watch.Stop()
    Write-Host "Opened the normal way: new windows $($watch.Windows -join ', '); came to the front: $($watch.Fronts -join ', ')"
    if ($watch.Windows -notcontains $name) { $bad += 'This check does not notice windows' }
    Stop-Process -Id $app.Id, $front.Id -Force -ErrorAction SilentlyContinue
}

if ($bad) { throw ($bad -join '; ') }
Write-Host 'Nobody would notice.'
