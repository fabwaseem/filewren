# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2026 Waseem Anjum
# Start the development app with its own data folder and test port (needs `npm run dev`).
# Stops only the copy built in this folder. -Fresh starts from an empty data folder.
param([string]$Data = 'app', [switch]$Fresh, [switch]$Build, [string]$Scale = '')
$root = Split-Path $PSScriptRoot
# A copy runs, so the next build is never blocked by the running program.
$built = Join-Path $root 'src-tauri\target\debug\filewren.exe'
$exe = Join-Path $root '.fixtures\run\filewren.exe'
New-Item -ItemType Directory -Force (Split-Path $exe) | Out-Null
$own = Get-CimInstance Win32_Process -Filter "Name='filewren.exe'" | Where-Object ExecutablePath -eq $exe
foreach ($p in $own) { Stop-Process -Id $p.ProcessId -Force }
if ($own) { Start-Sleep -Milliseconds 1500 }
if ($Build) {
  Push-Location (Join-Path $root 'src-tauri'); cargo build 2>&1 | Select-Object -Last 30 | Out-String -Width 200; $ok = $LASTEXITCODE -eq 0; Pop-Location
  if (-not $ok) { exit 1 }
}
if (Test-Path $built) { Copy-Item $built $exe -Force }
$dir = Join-Path $root ".fixtures\data\$Data"
if ($Fresh) { foreach ($d in $dir, "$dir.documents") { if (Test-Path $d) { Remove-Item -Recurse -Force $d } } }
New-Item -ItemType Directory -Force $dir | Out-Null
$env:FILEWREN_DATA_DIR = $dir
$env:FILEWREN_QUIET = '1'
$env:FILEWREN_PRETEND_SCANNER = Join-Path $root '.fixtures\scanner'
$env:WEBVIEW2_USER_DATA_FOLDER = Join-Path $root '.fixtures\webview'
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9347 --disable-features=CalculateNativeWinOcclusion $Scale"
Start-Process $exe
for ($i = 0; $i -lt 60; $i++) { try { Invoke-RestMethod http://127.0.0.1:9347/json/version | Out-Null; 'ready'; exit 0 } catch { Start-Sleep -Milliseconds 250 } }
'no answer on 9347'; exit 1
