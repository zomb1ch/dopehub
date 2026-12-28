# DopeHub external module template: a standalone WinForms window.
# Launched as a separate process. ASCII-only source for Windows PowerShell 5.1.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
[System.Windows.Forms.Application]::EnableVisualStyles()

$form = New-Object System.Windows.Forms.Form
$form.Text = 'My DopeHub Module'
$form.ClientSize = New-Object System.Drawing.Size(430, 220)
$form.StartPosition = 'CenterScreen'
$form.FormBorderStyle = 'FixedSingle'
$form.MaximizeBox = $false
$form.BackColor = [System.Drawing.Color]::FromArgb(14, 17, 24)
$form.ForeColor = [System.Drawing.Color]::FromArgb(243, 245, 250)
$form.Font = New-Object System.Drawing.Font('Segoe UI', 10)

$title = New-Object System.Windows.Forms.Label
$title.Text = 'MY DOPE HUB MODULE'
$title.ForeColor = [System.Drawing.Color]::FromArgb(125, 211, 252)
$title.Font = New-Object System.Drawing.Font('Segoe UI', 9, [System.Drawing.FontStyle]::Bold)
$title.Location = New-Object System.Drawing.Point(24, 22)
$title.AutoSize = $true
$form.Controls.Add($title)

$heading = New-Object System.Windows.Forms.Label
$heading.Text = 'This is a separate program.'
$heading.Font = New-Object System.Drawing.Font('Segoe UI', 17, [System.Drawing.FontStyle]::Bold)
$heading.Location = New-Object System.Drawing.Point(22, 56)
$heading.AutoSize = $true
$form.Controls.Add($heading)

$body = New-Object System.Windows.Forms.Label
$body.Text = "Replace scripts/app.ps1 with your own program, or point`nrun.command at an EXE inside the module package.`nDopeHub installs, updates, launches and stops it."
$body.ForeColor = [System.Drawing.Color]::FromArgb(160, 170, 188)
$body.Font = New-Object System.Drawing.Font('Segoe UI', 9.5)
$body.Location = New-Object System.Drawing.Point(24, 102)
$body.AutoSize = $true
$form.Controls.Add($body)

$close = New-Object System.Windows.Forms.Button
$close.Text = 'Close demo'
$close.BackColor = [System.Drawing.Color]::FromArgb(125, 211, 252)
$close.ForeColor = [System.Drawing.Color]::FromArgb(10, 14, 20)
$close.FlatStyle = 'Flat'
$close.Location = New-Object System.Drawing.Point(24, 168)
$close.Size = New-Object System.Drawing.Size(120, 32)
$close.Add_Click({ $form.Close() })
$form.Controls.Add($close)

[void]$form.ShowDialog()
