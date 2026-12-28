param(
    [string]$Dir = ""
)

# Installs the Inno Setup command-line compiler in portable mode (no registry
# entries, no uninstaller) for building the DopeHub EXE installer. Used by CI
# and available to developers; the version and SHA-256 are pinned.
$ErrorActionPreference = "Stop"
$version = "6.7.4"
$url = "https://github.com/jrsoftware/issrc/releases/download/is-6_7_4/innosetup-6.7.4.exe"
$expectedSha256 = "a549929319f9120716677c685535ca4671e4b937b5fdc87e2585f32d8eb30e8c"

if (-not $Dir) {
    $base = if ($env:RUNNER_TEMP) { $env:RUNNER_TEMP } else { [System.IO.Path]::GetTempPath() }
    $Dir = Join-Path $base "innosetup"
}
$Dir = [System.IO.Path]::GetFullPath($Dir)
$iscc = Join-Path $Dir "ISCC.exe"
if (Test-Path $iscc) {
    Write-Host "[inno] Using existing Inno Setup at $Dir"
    return
}

$installer = Join-Path ([System.IO.Path]::GetTempPath()) "innosetup-$version.exe"
$needsDownload = $true
if (Test-Path $installer) {
    $existing = (Get-FileHash $installer -Algorithm SHA256).Hash.ToLower()
    $needsDownload = $existing -ne $expectedSha256
}
if ($needsDownload) {
    Write-Host "[inno] Downloading Inno Setup $version ..."
    Invoke-WebRequest -Uri $url -OutFile $installer -UseBasicParsing
}
$hash = (Get-FileHash $installer -Algorithm SHA256).Hash.ToLower()
if ($hash -ne $expectedSha256) {
    throw "Unexpected Inno Setup checksum: $hash"
}

Write-Host "[inno] Installing portable compiler into $Dir ..."
$process = Start-Process -FilePath $installer -ArgumentList "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /PORTABLE=1 /DIR=`"$Dir`"" -Wait -PassThru
if ($process.ExitCode -ne 0) {
    throw "Inno Setup installer failed with exit code $($process.ExitCode)"
}
if (-not (Test-Path $iscc)) {
    throw "ISCC.exe was not found at $iscc"
}
Write-Host "[inno] Ready: $iscc"
