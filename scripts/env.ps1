# Shared local build environment helper for Windows.
# Dot-source from build.ps1 / test.ps1 / dev.ps1.

function Initialize-DopeHubBuildEnvironment {
    param([Parameter(Mandatory = $true)][string]$Root)

    $cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
    if (Test-Path $cargoBin) {
        $env:PATH = "$cargoBin;$env:PATH"
    }
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        throw "Rust toolchain was not found. Install Rust from https://rustup.rs and reopen the terminal."
    }

    $cache = Join-Path $Root ".cache"
    $dkRoot = Join-Path $cache "tools\w64devkit21\w64devkit"
    $shim = Join-Path $cache "tools\mingw-shim"
    $tc = Join-Path $env:USERPROFILE ".rustup\toolchains\stable-x86_64-pc-windows-gnu"
    $selfContained = Join-Path $tc "lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained"

    # Local offline-friendly GNU setup (used on machines without MSVC Build Tools).
    if ((Test-Path (Join-Path $dkRoot "bin\gcc.exe")) -and (Test-Path (Join-Path $shim "dlltool.exe")) -and (Test-Path $tc)) {
        $gccDir = Join-Path $dkRoot "lib\gcc\x86_64-w64-mingw32\14.2.0"
        $eh = Join-Path $gccDir "libgcc_eh.a"
        if (-not (Test-Path $eh)) {
            Copy-Item (Join-Path $selfContained "libgcc_eh.a") $eh -Force
        }
        # GNU ld in this portable toolchain struggles with -L paths containing
        # spaces. Make the generated windows-* import libraries visible via
        # GCC's own default library directory.
        $registrySrc = Join-Path $cache "cargo-home\registry\src"
        if (Test-Path $registrySrc) {
            Get-ChildItem $registrySrc -Recurse -File -Filter "libwindows*.a" -ErrorAction SilentlyContinue |
                ForEach-Object { Copy-Item $_.FullName $gccDir -Force -ErrorAction SilentlyContinue }
        }
        $env:PATH = "$(Join-Path $dkRoot 'bin');$shim;$selfContained;$tc\bin;$env:PATH"
        $env:CC = Join-Path $dkRoot "bin\gcc.exe"
        $env:CXX = Join-Path $dkRoot "bin\g++.exe"
        $env:AR = Join-Path $dkRoot "bin\ar.exe"
        # windres derives its preprocessor path from its own location, so expose
        # the local tools through a short junction without spaces.
        $shortTools = Join-Path $env:TEMP "dh-tools"
        if (-not (Test-Path (Join-Path $shortTools "mingw-shim\windres.exe"))) {
            if (Test-Path $shortTools) {
                Remove-Item $shortTools -Force -Recurse -ErrorAction SilentlyContinue
            }
            New-Item -ItemType Junction -Path $shortTools -Target (Join-Path $cache "tools") | Out-Null
        }
        $env:WINDRES = Join-Path $shortTools "mingw-shim\windres.exe"
        $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = $env:CC
        $cargoHome = Join-Path $cache "cargo-home"
        if (Test-Path (Join-Path $cargoHome "config.toml")) {
            # The workspace path contains an apostrophe, which breaks GNU ld
            # response-file parsing when it appears in linker arguments. Expose
            # the same Cargo home through a short junction path instead.
            $shortCargoHome = Join-Path $env:TEMP "dh-cargo-home"
            if (-not (Test-Path (Join-Path $shortCargoHome "config.toml"))) {
                if (Test-Path $shortCargoHome) {
                    Remove-Item $shortCargoHome -Force -Recurse -ErrorAction SilentlyContinue
                }
                New-Item -ItemType Junction -Path $shortCargoHome -Target $cargoHome | Out-Null
            }
            $env:CARGO_HOME = $shortCargoHome
            # The local Cargo home uses a localhost crates.io mirror because
            # this workspace's sandbox cannot open TLS from cargo directly.
            # Make local rebuilds self-contained by starting the mirror on demand.
            $mirrorPort = "18765"
            $mirrorReady = $false
            try {
                $health = Invoke-WebRequest "http://127.0.0.1:$mirrorPort/health" -UseBasicParsing -TimeoutSec 2
                $mirrorReady = $health.StatusCode -eq 200
            }
            catch {
                $mirrorReady = $false
            }
            if (-not $mirrorReady) {
                $previousPort = $env:MIRROR_PORT
                $env:MIRROR_PORT = $mirrorPort
                Start-Process -FilePath (Get-Command node).Source -ArgumentList @("tools/dev/crates-mirror.mjs") -WorkingDirectory $Root -WindowStyle Hidden | Out-Null
                if ($null -eq $previousPort) { Remove-Item Env:MIRROR_PORT -ErrorAction SilentlyContinue } else { $env:MIRROR_PORT = $previousPort }
                Start-Sleep -Milliseconds 700
                Write-Host "[env] Started local crates.io mirror on port $mirrorPort"
            }
        }
        # A short target path avoids GNU linker response-file problems with spaces.
        $env:CARGO_TARGET_DIR = Join-Path $env:TEMP "dh-target-dopehub"
        Write-Host "[env] Using local MinGW 14.2 toolchain and target $env:CARGO_TARGET_DIR"
    }
    else {
        $targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $Root "target" }
        $env:CARGO_TARGET_DIR = $targetDir
        Write-Host "[env] Using system Rust toolchain and target $targetDir"
    }

    # Inno Setup compiler for the EXE installer. A portable copy can live in the
    # ignored dev cache; CI installs its own and points INNO_SETUP_ISCC at it.
    if (-not $env:INNO_SETUP_ISCC) {
        foreach ($candidate in @(
            (Join-Path $cache "tools\innosetup-portable\ISCC.exe"),
            (Join-Path $cache "tools\innosetup6\ISCC.exe")
        )) {
            if (Test-Path $candidate) {
                $env:INNO_SETUP_ISCC = $candidate
                Write-Host "[env] Inno Setup compiler: $candidate"
                break
            }
        }
    }
}
