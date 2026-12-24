# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2026 Waseem Anjum
# Every static check and unit test. The page checks run beside the Rust ones.
$root = Split-Path $PSScriptRoot
$web = Start-Job { Set-Location $using:root; npx tsc --noEmit 2>&1; "tsc $LASTEXITCODE"; npx biome check . 2>&1 | Select-Object -Last 25; "biome $LASTEXITCODE"; npx vitest run 2>&1 | Select-Object -Last 12; "vitest $LASTEXITCODE" }
Push-Location (Join-Path $root 'src-tauri')
cargo clippy --all-targets -- -D warnings 2>&1 | Select-Object -Last 40 | Out-String -Width 200; "clippy $LASTEXITCODE"
cargo test 2>&1 | Select-String 'test result|FAILED|panicked|error' | Out-String -Width 200; "cargo test $LASTEXITCODE"
Pop-Location
Receive-Job $web -Wait -AutoRemoveJob
Set-Location $root; node tools/headers.mjs; "headers $LASTEXITCODE"
