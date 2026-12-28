; DopeHub installer script for Inno Setup 6.7+ (https://jrsoftware.org/isinfo.php).
; Built by scripts/package-release.mjs:
;   ISCC.exe /DAppVersion=0.2.1 [/DIncludeWebView2Loader=1] scripts\installer\DopeHub.iss
; The script is deliberately ASCII-only: user-visible Russian strings come from
; Inno Setup's bundled Russian.isl via {cm:...} messages.

#ifndef AppVersion
  #error AppVersion must be passed with /DAppVersion=<version>
#endif

#define AppName "DopeHub"
#define AppPublisher "DopeHub"
#define AppUrl "https://github.com/zomb1ch/dopehub"
#define SourceDir "..\..\dist"

[Setup]
; A stable AppId keeps upgrades and the uninstaller entry consistent between versions.
AppId={{B6C4A7D1-2E5F-4A8B-9C3D-7E1F5A2B6C8D}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#AppPublisher}
AppPublisherURL={#AppUrl}
AppSupportURL={#AppUrl}/issues
AppUpdatesURL={#AppUrl}/releases
VersionInfoVersion={#AppVersion}
VersionInfoCompany={#AppPublisher}
VersionInfoDescription={#AppName} {#AppVersion} Setup
VersionInfoProductName={#AppName}
VersionInfoProductVersion={#AppVersion}
VersionInfoCopyright=MIT License
DefaultDirName={localappdata}\Programs\DopeHub
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir={#SourceDir}
OutputBaseFilename=DopeHub-{#AppVersion}-setup
SetupIconFile=..\..\hub\assets\dopehub.ico
UninstallDisplayIcon={app}\DopeHub.exe
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
; Close a running DopeHub through the Windows Restart Manager. The hub hides
; its window instead of exiting when closed, so ask it to close and force it
; closed if it is still running; never restart it automatically.
CloseApplications=force
RestartApplications=no
AllowNoIcons=yes

[Languages]
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: checkedonce

[InstallDelete]
; Clean up files left by the old Install.cmd-based packages.
Type: files; Name: "{app}\Install.cmd"
Type: files; Name: "{app}\install.ps1"
Type: files; Name: "{app}\Uninstall.cmd"
Type: files; Name: "{app}\uninstall.ps1"
Type: files; Name: "{app}\DopeHub.exe.old"

[Registry]
; Remove the uninstall entry written by the legacy install.ps1 (if present).
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Uninstall\DopeHub"; Flags: deletekey

[Files]
Source: "{#SourceDir}\DopeHub.exe"; DestDir: "{app}"; Flags: ignoreversion
#ifdef IncludeWebView2Loader
Source: "{#SourceDir}\WebView2Loader.dll"; DestDir: "{app}"; Flags: ignoreversion
#endif
Source: "{#SourceDir}\README.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\version.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\docs\*.md"; DestDir: "{app}\docs"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\DopeHub.exe"; WorkingDir: "{app}"; Comment: "DopeHub"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\DopeHub.exe"; WorkingDir: "{app}"; Comment: "DopeHub"; Tasks: desktopicon

[Run]
Filename: "{app}\DopeHub.exe"; Description: "{cm:LaunchProgram,DopeHub}"; Flags: nowait postinstall skipifsilent

[Code]
{ Inno Setup's uninstaller does not close applications using files that are
  about to be removed. Ask the running hub (including a window hidden in the
  tray) to shut down through its own named quit event, then wait for its
  single-instance mutex to disappear. }
function InitializeUninstall(): Boolean;
var
  I, ResultCode: Integer;
begin
  Result := True;
  if CheckForMutexes('Local\DopeHub.Single') and FileExists(ExpandConstant('{app}\DopeHub.exe')) then
  begin
    Exec(ExpandConstant('{app}\DopeHub.exe'), '--quit', ExpandConstant('{app}'), SW_HIDE, ewNoWait, ResultCode);
    for I := 1 to 20 do
    begin
      Sleep(250);
      if not CheckForMutexes('Local\DopeHub.Single') then
        Break;
    end;
  end;
end;
