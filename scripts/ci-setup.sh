#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2026 Waseem Anjum
# What a build server needs before building: checked downloads, and invented papers for the tests.
set -euo pipefail
node tools/fetch.mjs
if [ "${GITHUB_WORKFLOW:-}" = CI ]; then
  python -m pip install --quiet -r tools/requirements.txt
  PYTHONUTF8=1 python tools/papers.py --tests
fi
