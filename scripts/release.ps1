# Tries a draft release of Khidmat on this PC before it is published: installs its setup the way the updater does.
#   scripts\release.ps1 0.0.2
# Optional. GitHub builds, signs and publishes (.github/workflows/release.yml). Needs gh, signed in.
param(
    [Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$repo = 'MrErrorSan/khidmat'
$tag = "v$Version"
$name = "Khidmat-Setup-$Version.exe"
$work = "$root\build\release-$Version"
$setup = "$work\$name"
$keys = @(Get-Content "$root\crates\khidmat-app\update-keys.txt" | ForEach-Object Trim | Where-Object { $_ -and -not $_.StartsWith('#') })
if (-not $keys) { throw 'No keys in crates\khidmat-app\update-keys.txt: apps would accept nothing.' }

$release = gh release view $tag --repo $repo --json isDraft | ConvertFrom-Json
if ($LASTEXITCODE) { throw "No release $tag. Push the tag first." }
if (-not $release.isDraft) { throw "$tag is already published. Use a new version number." }
New-Item -ItemType Directory -Force $work | Out-Null
gh release download $tag --repo $repo --pattern $name --dir $work --clobber
if ($LASTEXITCODE) { throw "Couldn't download $name" }

# Not -Wait: that would also wait for Khidmat, which the setup starts.
$run = Start-Process $setup '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /UPDATE=1' -PassThru
$null = $run.Handle
$run.WaitForExit()
if ($run.ExitCode) { throw "The setup ended with $($run.ExitCode): it failed, or $Version did not start and the old version was put back." }
$exe = "$env:LOCALAPPDATA\Programs\Khidmat\khidmat.exe"
$installed = (Get-Item $exe).VersionInfo.ProductVersion
if ($installed -notlike "$Version*") { throw "Khidmat is $installed after the setup: $Version didn't start and the old version was put back." }
# A test build has other keys and another address in it, and could never update again.
$text = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($exe))
foreach ($k in $keys) { if (-not $text.Contains($k)) { throw 'This build does not have the keys from update-keys.txt.' } }
if ($text.Contains('http://127.0.0.1')) { throw 'This is a test build.' }
"Khidmat $Version is installed. Test it. To publish it, approve the waiting run: https://github.com/$repo/actions"
