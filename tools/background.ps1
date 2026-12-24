# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2026 Waseem Anjum
# Checks background mode in the release program: hidden start, coming back, closing to the tray, quitting.
# Uses its own data folder, sends window messages only to its own process, and never touches Windows' start-up list.
$root = Split-Path $PSScriptRoot
$exe = "$root\src-tauri\target\release\filewren.exe"
$data = "$root\.fixtures\data\background"
$env:FILEWREN_DATA_DIR = $data
$env:WEBVIEW2_USER_DATA_FOLDER = "$root\.fixtures\webview-release"
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = ''
New-Item -ItemType Directory -Force $data | Out-Null
Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class Bg {
  delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  public static IntPtr Main(uint pid) {
    IntPtr f = IntPtr.Zero;
    EnumWindows((h, l) => {
      uint p; GetWindowThreadProcessId(h, out p);
      var t = new StringBuilder(99); GetWindowText(h, t, 99);
      var c = new StringBuilder(99); GetClassName(h, c, 99);
      if (p == pid && t.ToString() == "Filewren" && c.ToString() == "Tauri Window") { f = h; return false; }
      return true;
    }, IntPtr.Zero);
    return f;
  }
  public static bool Seen(uint pid) { var h = Main(pid); return h != IntPtr.Zero && IsWindowVisible(h); }
  public static void Close(uint pid) { PostMessage(Main(pid), 0x10, IntPtr.Zero, IntPtr.Zero); }
}
'@
$script:bad = 0
function Assert-That($name, [scriptblock]$is, $seconds = 15) {
  $end = (Get-Date).AddSeconds($seconds)
  while (-not (& $is) -and (Get-Date) -lt $end) { Start-Sleep -Milliseconds 200 }
  if (& $is) { "ok    $name" } else { "FAIL  $name"; $script:bad++ }
}
function Set-Background([bool]$on) { @{ theme = ''; archive = $null; notify = $false; background = $on } | ConvertTo-Json | Set-Content "$data\settings.json" }

Set-Background $true
$p = Start-Process $exe -ArgumentList '--in-background' -PassThru
Assert-That 'the program has made its window' { [Bg]::Main($p.Id) -ne [IntPtr]::Zero }
Start-Sleep 7
Assert-That 'started with Windows, it stays out of sight' { -not $p.HasExited -and -not [Bg]::Seen($p.Id) } 1
$q = Start-Process $exe -PassThru
Assert-That 'opening it again brings the window back' { [Bg]::Seen($p.Id) }
Assert-That 'and no second copy stays' { $q.HasExited }
[Bg]::Close($p.Id)
Assert-That 'closing hides the window' { -not [Bg]::Seen($p.Id) }
Assert-That 'and the program goes on' { -not $p.HasExited } 1
Stop-Process -Id $p.Id -Force; Start-Sleep 2

Set-Background $false
$p = Start-Process $exe -PassThru
Assert-That 'without background mode the window opens' { [Bg]::Seen($p.Id) } 25
Start-Sleep 2
[Bg]::Close($p.Id)
Assert-That 'and closing it ends the program' { $p.HasExited }
if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force }
exit $script:bad
