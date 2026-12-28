param([switch]$SkipUi)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
. (Join-Path $PSScriptRoot "env.ps1")

if (-not $SkipUi) {
    if (-not (Test-Path "ui\node_modules")) {
        npm --prefix ui install --no-audit --no-fund
        if ($LASTEXITCODE -ne 0) { throw "npm install (ui) failed" }
    }
    npm --prefix ui run build
    if ($LASTEXITCODE -ne 0) { throw "UI typecheck/build failed" }
    node scripts/package-modules.mjs --bundled
    if ($LASTEXITCODE -ne 0) { throw "Bundled module packaging failed" }
    if (-not (Test-Path "node_modules\jsdom")) {
        npm install --no-audit --no-fund
        if ($LASTEXITCODE -ne 0) { throw "npm install (root) failed" }
    }
    node tests/ui/dom-smoke.mjs
    if ($LASTEXITCODE -ne 0) { throw "UI DOM tests failed" }
}

Initialize-DopeHubBuildEnvironment -Root $root
cargo test -p dopehub
if ($LASTEXITCODE -ne 0) { throw "Rust tests failed" }
node scripts/smoke-modules.mjs
if ($LASTEXITCODE -ne 0) { throw "Module protocol smoke tests failed" }
