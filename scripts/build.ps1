param(
    [switch]$SkipUi,
    [switch]$SkipInstaller,
    [switch]$DebugBuild
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
. (Join-Path $PSScriptRoot "env.ps1")

if (-not (Get-Command node -ErrorAction SilentlyContinue)) { throw "Node.js 20+ is required." }

if (-not $SkipUi) {
    if (-not (Test-Path "ui\node_modules")) {
        npm --prefix ui install --no-audit --no-fund
        if ($LASTEXITCODE -ne 0) { throw "npm install (ui) failed" }
    }
    npm --prefix ui run build
    if ($LASTEXITCODE -ne 0) { throw "UI build failed" }
}

if (-not (Test-Path "node_modules\fflate")) {
    npm install --no-audit --no-fund
    if ($LASTEXITCODE -ne 0) { throw "npm install (root) failed" }
}

node scripts/package-modules.mjs --bundled
if ($LASTEXITCODE -ne 0) { throw "Bundled module packaging failed" }

Initialize-DopeHubBuildEnvironment -Root $root

$cargoArgs = @("build", "-p", "dopehub")
if (-not $DebugBuild) { $cargoArgs += "--release" }
cargo @cargoArgs
if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }

$profileDir = if ($DebugBuild) { "debug" } else { "release" }
$exe = Join-Path $env:CARGO_TARGET_DIR "$profileDir\DopeHub.exe"
if (-not (Test-Path $exe)) { throw "Built executable not found: $exe" }

# GNU builds load WebView2Loader.dll dynamically. Keep it next to the binary and
# ship it in release archives when it is present.
$loader = Get-ChildItem (Join-Path $env:CARGO_TARGET_DIR "$profileDir\build\webview2-com-sys") -Recurse -Filter "WebView2Loader.dll" -ErrorAction SilentlyContinue |
    Where-Object { $_.Directory.Name -eq "x64" } |
    Sort-Object LastWriteTime -Descending |
    Select-Object -First 1
if ($loader) {
    Copy-Item $loader.FullName (Join-Path (Split-Path $exe -Parent) "WebView2Loader.dll") -Force -ErrorAction SilentlyContinue
}

if ($DebugBuild) {
    Write-Host "[build] Debug executable: $exe"
    return
}

New-Item -ItemType Directory -Force dist | Out-Null
Copy-Item $exe (Join-Path $root "dist\DopeHub.exe") -Force
if ($loader) { Copy-Item $loader.FullName (Join-Path $root "dist\WebView2Loader.dll") -Force }
node scripts/package-modules.mjs
if ($LASTEXITCODE -ne 0) { throw "Module release packaging failed" }
$packaging = @("scripts/package-release.mjs")
if (-not $SkipInstaller) { $packaging += "--require-installer" }
node @packaging
if ($LASTEXITCODE -ne 0) { throw "Release packaging failed" }
Write-Host "[build] Release artifacts are in dist\"
