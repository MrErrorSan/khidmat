# Builds build\Khidmat-Setup-<version>.exe: builds the app with cargo (target\release\khidmat.exe), generates
# THIRD-PARTY-NOTICES.txt, then compiles the Inno Setup script. Needs Rust (rustup.rs), Inno Setup 6.5+
# (winget install JRSoftware.InnoSetup) and cargo-about (cargo install cargo-about --locked --features cli; without it a
# local build leaves the notices out, CI fails instead).
#
# -SkipBuild packages the khidmat.exe already in target\release.
param([switch]$SkipBuild)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$cargoToml = Get-Content -Raw "$root\Cargo.toml"
if ($cargoToml -notmatch '(?ms)^\[workspace\.package\][^\[]*?^version\s*=\s*"([^"]+)"') { throw 'No version under [workspace.package] in Cargo.toml' }
$version = $Matches[1]

$iscc = @("$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 6\ISCC.exe") |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 not found. Install it with: winget install JRSoftware.InnoSetup' }

$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
$notices = "$root\build\THIRD-PARTY-NOTICES.txt"
# From the repo root, so cargo picks up .cargo\config.toml (static C runtime) and rust-toolchain.toml.
Push-Location $root
try {
    if (-not $SkipBuild) {
        cargo build --release --locked -p khidmat-app
        if ($LASTEXITCODE) { throw 'cargo build failed' }
    }
    New-Item -ItemType Directory -Force "$root\build" | Out-Null
    Remove-Item -ErrorAction Ignore $notices
    if (Get-Command cargo-about -ErrorAction Ignore) {
        cargo about generate --fail -o $notices about.hbs
        if ($LASTEXITCODE) { throw 'cargo about failed' }
    } elseif ($env:CI) {
        throw 'cargo-about not found'
    } else {
        Write-Warning 'cargo-about not found; the setup has no THIRD-PARTY-NOTICES.txt'
    }
} finally { Pop-Location }

$app = "$root\target\release\khidmat.exe"
$bytes = [IO.File]::ReadAllBytes($app)
if ([Text.Encoding]::ASCII.GetString($bytes) -match 'VCRUNTIME140') { throw "$app needs VCRUNTIME140.dll; the static C runtime setting did not apply" }
# A1 / D13: the exe stays at or under 12 MB (also checked in CI).
if ((Get-Item $app).Length -gt 12MB) { throw 'khidmat.exe is over 12 MB (D13)' }

& $iscc /Q "/DAppVersion=$version" "$root\packaging\windows\Khidmat.iss"
if ($LASTEXITCODE) { throw 'Inno Setup failed' }
Get-Item $app, "$root\build\Khidmat-Setup-$version.exe" |
    Select-Object Name, @{ n = 'MB'; e = { [math]::Round($_.Length / 1MB, 2) } }
