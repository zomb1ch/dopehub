param([switch]$SkipUi)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

& (Join-Path $PSScriptRoot "build.ps1") -DebugBuild -SkipUi:$SkipUi
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

. (Join-Path $PSScriptRoot "env.ps1")
Initialize-DopeHubBuildEnvironment -Root $root | Out-Null
$exe = Join-Path $env:CARGO_TARGET_DIR "debug\DopeHub.exe"
if (-not $env:DOPE_HUB_DATA_DIR) {
    $env:DOPE_HUB_DATA_DIR = Join-Path $root ".dev-data"
}
Write-Host "[dev] Launching $exe with DOPE_HUB_DATA_DIR=$env:DOPE_HUB_DATA_DIR"
& $exe
