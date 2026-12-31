# Installs or updates Khidmat: downloads the latest release's setup, checks it, installs it and opens Khidmat.
#
#   irm https://raw.githubusercontent.com/MrErrorSan/khidmat/main/install.ps1 | iex

# In a script block, so nothing leaks into the session that runs this, and a cut-off download runs nothing.
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'   # Windows PowerShell downloads far slower with its progress bar
    $repo = 'MrErrorSan/khidmat'

    # MinVersion in packaging/windows/Khidmat.iss: a silent setup would only end with a code.
    if ([Environment]::OSVersion.Version.Build -lt 17763) { throw 'Khidmat needs Windows 10 version 1809 or later.' }
    $version = (Invoke-RestMethod "https://api.github.com/repos/$repo/releases/latest").tag_name -replace '^v', ''
    if (-not $version) { throw "Couldn't find the latest release. See https://github.com/$repo/releases" }

    $name = "Khidmat-Setup-$version.exe"
    $folder = Join-Path ([IO.Path]::GetTempPath()) "khidmat-$([guid]::NewGuid())"
    New-Item -ItemType Directory $folder | Out-Null
    try {
        Write-Host "Downloading Khidmat $version"
        foreach ($file in $name, 'SHA256SUMS.txt') {
            try {
                Invoke-WebRequest -UseBasicParsing "https://github.com/$repo/releases/download/v$version/$file" -OutFile "$folder\$file"
            } catch {
                # Not its own text, which can be GitHub's whole error page.
                throw "Couldn't download $file for version $version. Nothing was installed."
            }
        }

        $line = Get-Content "$folder\SHA256SUMS.txt" | Where-Object { $_ -match "^[0-9a-f]{64} [ *]$([regex]::Escape($name))$" }
        if (-not $line) { throw "The release has no checksum for $name. Nothing was installed." }
        if ((Get-FileHash -Algorithm SHA256 "$folder\$name").Hash -ne $line.Substring(0, 64)) {
            throw "The download doesn't match its checksum. Nothing was installed; try again."
        }

        # For this user only, without administrator rights. A running Khidmat is closed first; its services keep running.
        Write-Host 'Installing'
        # Not -Wait: that would also wait for the app the setup starts.
        $setup = Start-Process "$folder\$name" '/SILENT' -PassThru
        $setup.WaitForExit()
        if ($setup.ExitCode) { throw "The setup didn't finish (code $($setup.ExitCode))." }

        # A silent setup opens Khidmat only when it was running. If it is open already, this shows its window.
        # The key is the setup's AppId, in packaging/windows/Khidmat.iss.
        $key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{AA036356-0914-4F7A-8632-AD80231A3559}_is1'
        Start-Process (Join-Path (Get-ItemProperty $key).InstallLocation 'khidmat.exe')
        Write-Host "Khidmat $version is installed."
    } finally {
        Remove-Item -Recurse -Force $folder -ErrorAction Ignore
    }
}
