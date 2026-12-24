# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2026 Waseem Anjum
# Cold start and idle memory of the release program, with its own data folder. Installs nothing.
# -Keep leaves the last copy running with test port 9347 open, for tools/speed.mjs.
param([switch]$Keep, [string]$Data = 'release', [string]$Exe = '')
$root = Split-Path $PSScriptRoot
if (-not $Exe) { $Exe = "$root\src-tauri\target\release\filewren.exe" }
$env:FILEWREN_DATA_DIR = "$root\.fixtures\data\$Data"
$env:WEBVIEW2_USER_DATA_FOLDER = "$root\.fixtures\webview-release"
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--remote-debugging-port=9347'
New-Item -ItemType Directory -Force $env:FILEWREN_DATA_DIR | Out-Null
Get-CimInstance Win32_Process -Filter "Name='filewren.exe'" | Where-Object ExecutablePath -eq $Exe | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }; Start-Sleep 2
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Fw {
 public struct R { public int L, T, Rt, B; }
 delegate bool Each(IntPtr h, IntPtr l);
 [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r);
 [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr l);
 [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
 [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
 public static IntPtr Main(int pid) { IntPtr f = IntPtr.Zero; EnumWindows((h, l) => { uint p; R r; GetWindowThreadProcessId(h, out p);
  if (p == pid && IsWindowVisible(h) && GetWindowRect(h, out r) && r.Rt - r.L > 500) { f = h; return false; } return true; }, IntPtr.Zero); return f; } }
'@
function Get-Tree($id) { $all = Get-CimInstance Win32_Process; $ids = @($id); do { $n = $ids.Count; $ids += $all | Where-Object { $_.ParentProcessId -in $ids -and $_.ProcessId -notin $ids } | ForEach-Object ProcessId } while ($ids.Count -gt $n); $ids }
"processor load now: $((Get-CimInstance Win32_Processor | Measure-Object LoadPercentage -Average).Average) %"
foreach ($i in 1..5) {
  $t = [Diagnostics.Stopwatch]::StartNew(); $p = Start-Process $Exe -PassThru
  do { Start-Sleep -Milliseconds 10; $h = [Fw]::Main($p.Id) } until ($h -ne 0 -or $t.ElapsedMilliseconds -gt 20000)
  "start ${i}: window with its content after $($t.ElapsedMilliseconds) ms"
  if ($i -lt 5) { Start-Sleep 2; [void][Fw]::PostMessageW($h, 0x10, 0, 0); if (-not $p.WaitForExit(8000)) { "did not close"; Stop-Process -Id $p.Id -Force }; Start-Sleep 1 }
}
Start-Sleep 12
$ids = Get-Tree $p.Id
$w = (Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | Where-Object IDProcess -in $ids | Measure-Object WorkingSetPrivate -Sum).Sum / 1MB
"idle: $($ids.Count) processes, {0:n0} MB private memory, the program alone {1:n0} MB" -f $w, ((Get-Process -Id $p.Id).PrivateMemorySize64 / 1MB)
$c = (Get-Process -Id $ids | Measure-Object CPU -Sum).Sum; Start-Sleep 10
"idle: {0:n1} % of one processor core" -f (((Get-Process -Id $ids | Measure-Object CPU -Sum).Sum - $c) * 10)
if ($Keep) { "left running as $($p.Id)" } else { [void][Fw]::PostMessageW([Fw]::Main($p.Id), 0x10, 0, 0); "closed: $($p.WaitForExit(8000))" }
