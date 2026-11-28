# Install adv (CLI + terminal UI) and advent (desktop app) on Windows.
#
# From the web (latest release):
#   irm https://github.com/carsonmyers/advent/releases/latest/download/install.ps1 | iex
# From an unzipped release folder (this script sits next to adv.exe):
#   powershell -ExecutionPolicy Bypass -File .\install.ps1
#
# Options (environment variables): ADV_VERSION=v0.2.0 (default: latest), ADV_INSTALL_DIR
# (default: %LOCALAPPDATA%\Programs\adv), ADV_ARCHIVE=path\to\adv-x86_64-pc-windows-msvc.zip
# (install a downloaded archive instead of fetching one).

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'   # Invoke-WebRequest is much faster without the bar

$repo = if ($env:ADV_REPO) { $env:ADV_REPO } else { 'carsonmyers/advent' }
$target = 'x86_64-pc-windows-msvc'
$dest = if ($env:ADV_INSTALL_DIR) { $env:ADV_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA 'Programs\adv' }

$tmp = $null
$here = if ($PSCommandPath) { Split-Path -Parent $PSCommandPath } else { $null }
if ($here -and (Test-Path (Join-Path $here 'adv.exe')) -and (Test-Path (Join-Path $here 'share'))) {
    $src = $here
} else {
    $tmp = Join-Path ([IO.Path]::GetTempPath()) ("adv-install-" + [guid]::NewGuid())
    New-Item -ItemType Directory -Path $tmp | Out-Null
    $zip = $env:ADV_ARCHIVE
    if (-not $zip) {
        $rel = if ($env:ADV_VERSION) { "download/$($env:ADV_VERSION)" } else { 'latest/download' }
        $url = "https://github.com/$repo/releases/$rel/adv-$target.zip"
        Write-Host "Downloading $url"
        $zip = Join-Path $tmp "adv-$target.zip"
        try {
            Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $zip
        } catch {
            throw "Download failed ($($_.Exception.Message)). If the repository is private, download adv-$target.zip from the Releases page (or: gh release download --repo $repo -p adv-$target.zip), then run: `$env:ADV_ARCHIVE='<path to zip>'; .\install.ps1"
        }
    }
    Expand-Archive -Path $zip -DestinationPath $tmp -Force
    $src = Join-Path $tmp "adv-$target"
}

if (Get-Process -Name advent -ErrorAction SilentlyContinue) {
    throw 'advent (the desktop app) is running: close it and run the installer again.'
}
if (Test-Path $dest) { Remove-Item -Recurse -Force $dest }
New-Item -ItemType Directory -Path $dest | Out-Null
Copy-Item -Recurse -Path (Join-Path $src '*') -Destination $dest
if ($tmp) { Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue }
Write-Host "Installed adv.exe and advent.exe in $dest"

# Put the folder on the user's PATH (new terminals) and on this session's.
$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
$parts = if ($userPath) { $userPath -split ';' } else { @() }
if (-not ($parts | Where-Object { $_.TrimEnd('\') -ieq $dest.TrimEnd('\') })) {
    $new = (@($parts | Where-Object { $_ }) + $dest) -join ';'
    [Environment]::SetEnvironmentVariable('Path', $new, 'User')
    Write-Host "Added $dest to your PATH (open a new terminal to use it)"
}
if (-not (($env:Path -split ';') -contains $dest)) { $env:Path = "$env:Path;$dest" }

# The language SDKs and templates, and the Start-menu entry.
& (Join-Path $dest 'adv.exe') setup
if ($LASTEXITCODE -ne 0) { throw "adv setup failed ($LASTEXITCODE)" }
Write-Host ''
Write-Host 'Done. Start "Advent" from the Start menu, or run `adv` in a new terminal.'
