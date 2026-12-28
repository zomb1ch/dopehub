$ErrorActionPreference = "Stop"

$sourceDir = $PSScriptRoot
$sourceExe = Join-Path $sourceDir "DopeHub.exe"
if (-not (Test-Path $sourceExe)) {
    Write-Host "DopeHub.exe was not found next to install.ps1." -ForegroundColor Red
    exit 1
}

$installDir = Join-Path $env:LOCALAPPDATA "Programs\DopeHub"
$versionFile = Join-Path $sourceDir "version.txt"
$version = "0.1.0"
if (Test-Path $versionFile) {
    $version = (Get-Content $versionFile -Raw).Trim()
}

Write-Host "Installing DopeHub $version to $installDir ..."

# Stop an existing instance so files can be replaced.
Get-Process -Name "DopeHub" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 400

New-Item -ItemType Directory -Force -Path $installDir | Out-Null
foreach ($name in @("DopeHub.exe", "WebView2Loader.dll", "install.ps1", "uninstall.ps1", "Install.cmd", "Uninstall.cmd", "version.txt")) {
    $from = Join-Path $sourceDir $name
    if (Test-Path $from) {
        Copy-Item $from (Join-Path $installDir $name) -Force
    }
}

$targetExe = Join-Path $installDir "DopeHub.exe"
$workspace = New-Object -ComObject WScript.Shell

$desktop = [Environment]::GetFolderPath("Desktop")
$programs = [Environment]::GetFolderPath("Programs")
$shortcuts = @(
    (Join-Path $desktop "DopeHub.lnk"),
    (Join-Path $programs "DopeHub.lnk")
)
foreach ($shortcutPath in $shortcuts) {
    try {
        $shortcut = $workspace.CreateShortcut($shortcutPath)
        $shortcut.TargetPath = $targetExe
        $shortcut.WorkingDirectory = $installDir
        $shortcut.IconLocation = "$targetExe,0"
        $shortcut.Description = "DopeHub - modular hub"
        $shortcut.Save()
    }
    catch {
        Write-Host "Warning: could not create shortcut $shortcutPath ($($_.Exception.Message))" -ForegroundColor Yellow
    }
}

$uninstallKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\DopeHub"
New-Item -Path $uninstallKey -Force | Out-Null
$uninstallArgs = "-NoProfile -ExecutionPolicy Bypass -File `"$(Join-Path $installDir 'uninstall.ps1')`""
Set-ItemProperty -Path $uninstallKey -Name "DisplayName" -Value "DopeHub"
Set-ItemProperty -Path $uninstallKey -Name "DisplayVersion" -Value $version
Set-ItemProperty -Path $uninstallKey -Name "Publisher" -Value "DopeHub"
Set-ItemProperty -Path $uninstallKey -Name "InstallLocation" -Value $installDir
Set-ItemProperty -Path $uninstallKey -Name "DisplayIcon" -Value $targetExe
Set-ItemProperty -Path $uninstallKey -Name "UninstallString" -Value "powershell.exe $uninstallArgs"
Set-ItemProperty -Path $uninstallKey -Name "NoModify" -Value 1 -PropertyType DWord
Set-ItemProperty -Path $uninstallKey -Name "NoRepair" -Value 1 -PropertyType DWord

Start-Process -FilePath $targetExe -WorkingDirectory $installDir
Write-Host "DopeHub $version installed. Shortcuts: Desktop and Start Menu." -ForegroundColor Green
Write-Host "User data stays in $env:LOCALAPPDATA\DopeHub and is kept after uninstall."
exit 0
