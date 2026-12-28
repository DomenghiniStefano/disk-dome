# Builds DiskDome's installer (`docs/architecture.md` › Installer): the workspace's binaries in release, then
# installer/diskdome.iss through Inno Setup's compiler. Usage, from the repo root, in a normal PowerShell:
#   ./scripts/installer.ps1                 # writes target\installer\DiskDome-<version>-setup.exe
#   ./scripts/installer.ps1 -OutDir <dir>   # somewhere else
# Needs Inno Setup 7 (its compiler, ISCC.exe): winget install --id JRSoftware.InnoSetup.7 -e (JRSoftware.InnoSetup is version 6)
# Nothing is installed or run: the setup is only written.

param(
    [string]$OutDir
)

# Not 'Stop': Windows PowerShell 5.1 turns a native program's stderr output (cargo's progress) into a terminating
# error. Native exit codes are checked by hand.
$ErrorActionPreference = 'Continue'
$repo = Split-Path -Parent $PSScriptRoot
$bin = Join-Path $repo 'target\release'
if (-not $OutDir) { $OutDir = Join-Path $repo 'target\installer' }

# Code signing is the owner's (its own card): this hook signs the given files once that card fills it. Empty until
# then, so the binaries and the setup ship unsigned.
function Invoke-CodeSigning([string[]]$Files) {
}

# Inno Setup's compiler: on PATH, or where its own setup puts it.
function Find-Iscc {
    $onPath = Get-Command ISCC.exe -ErrorAction SilentlyContinue
    if ($onPath) { return $onPath.Source }
    foreach ($root in @($env:ProgramFiles, ${env:ProgramFiles(x86)}, (Join-Path $env:LOCALAPPDATA 'Programs'))) {
        if (-not $root) { continue }
        $found = Get-ChildItem -Path (Join-Path $root 'Inno Setup *\ISCC.exe') -ErrorAction SilentlyContinue |
            Sort-Object FullName -Descending | Select-Object -First 1
        if ($found) { return $found.FullName }
    }
    return $null
}

$iscc = Find-Iscc
if (-not $iscc) { throw 'Inno Setup''s ISCC.exe not found: install Inno Setup 7 (winget install --id JRSoftware.InnoSetup.7 -e; JRSoftware.InnoSetup is version 6)' }

# The version every crate shares (`[workspace.package]` in the root Cargo.toml).
$manifest = Get-Content -Path (Join-Path $repo 'Cargo.toml') -Encoding UTF8 -Raw
if ($manifest -notmatch '(?ms)^\[workspace\.package\].*?^version\s*=\s*"([^"]+)"') { throw 'workspace version not found' }
$version = $Matches[1]

Write-Host "==> Building the workspace's binaries (release), DiskDome $version" -ForegroundColor Cyan
cargo build --release --workspace --bins
if ($LASTEXITCODE -ne 0) { throw 'build failed' }

$binaries = @('diskdome.exe', 'diskdome-scanner.exe', 'diskdome-cli.exe') | ForEach-Object { Join-Path $bin $_ }
Invoke-CodeSigning $binaries

Write-Host "==> Compiling the installer with $iscc" -ForegroundColor Cyan
New-Item -ItemType Directory -Force $OutDir | Out-Null
& $iscc "/DAppVersion=$version" "/DBinDir=$bin" "/DOutDir=$OutDir" (Join-Path $repo 'installer\diskdome.iss')
if ($LASTEXITCODE -ne 0) { throw 'ISCC failed' }

$setup = Join-Path $OutDir "DiskDome-$version-setup.exe"
Invoke-CodeSigning @($setup)
Write-Host "Installer: $setup" -ForegroundColor Green
