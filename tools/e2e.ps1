# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2026 Waseem Anjum
# End-to-end tests against the real program with an empty data folder. Needs `npm run dev`.
$root = Split-Path $PSScriptRoot
& (Join-Path $PSScriptRoot 'start.ps1') -Data 'e2e' -Fresh
if ($LASTEXITCODE) { exit 1 }
Push-Location $root
node node_modules/@playwright/test/cli.js test $args
$code = $LASTEXITCODE
Pop-Location
exit $code
