$ErrorActionPreference = "Continue"

$installDir = $PSScriptRoot
$expected = Join-Path $env:LOCALAPPDATA "Programs\DopeHub"

Write-Host "Uninstalling DopeHub ..."
Get-Process -Name "DopeHub" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 500

$desktop = [Environment]::GetFolderPath("Desktop")
$programs = [Environment]::GetFolderPath("Programs")
foreach ($shortcutPath in @((Join-Path $desktop "DopeHub.lnk"), (Join-Path $programs "DopeHub.lnk"))) {
    if (Test-Path $shortcutPath) { Remove-Item $shortcutPath -Force -ErrorAction SilentlyContinue }
}

$uninstallKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\DopeHub"
if (Test-Path $uninstallKey) { Remove-Item $uninstallKey -Recurse -Force -ErrorAction SilentlyContinue }

# Remove installed files. User data in %LOCALAPPDATA%\DopeHub is intentionally kept.
foreach ($pattern in @("DopeHub.exe", "DopeHub.exe.old", "WebView2Loader.dll", "install.ps1", "Install.cmd", "version.txt", "uninstall.ps1", "Uninstall.cmd")) {
    Remove-Item (Join-Path $installDir $pattern) -Force -ErrorAction SilentlyContinue
}

if ((Resolve-Path $installDir -ErrorAction SilentlyContinue) -and ((Resolve-Path $installDir).Path -ieq (Join-Path $expected "").TrimEnd("\"))) {
    Start-Process -FilePath "cmd.exe" -WindowStyle Hidden -ArgumentList "/c timeout /t 2 /nobreak >nul & rmdir /s /q `"$installDir`""
}

Write-Host "DopeHub uninstalled. Your modules and settings are kept in $env:LOCALAPPDATA\DopeHub" -ForegroundColor Green
Write-Host "Delete that folder manually if you also want to remove user data."
exit 0
