#requires -Version 5.1
<#
.SYNOPSIS
  Removes BackgroundBuddy from this Windows account.
.EXAMPLE
  .\uninstall-windows.ps1
.EXAMPLE
  .\uninstall-windows.ps1 -Yes -KeepSettings
#>
param(
  [string]$InstallDir = (Join-Path $env:LOCALAPPDATA 'Programs\BackgroundBuddy'),
  [switch]$Yes,
  [switch]$KeepSettings
)

$ErrorActionPreference = 'Stop'
if (-not $Yes) {
  $ans = Read-Host 'Remove BackgroundBuddy and its settings from this account? [y/N]'
  if ($ans -notmatch '^(y|yes)$') { Write-Host 'Nothing was removed.'; exit 0 }
}

Get-Process backgroundbuddy, 'cua-driver', 'cua-driver-uia' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 600

# start with Windows, if it was set
try {
  Remove-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'BackgroundBuddy' -ErrorAction Stop
} catch { }

$ws = New-Object -ComObject WScript.Shell
foreach ($link in @(
  (Join-Path $ws.SpecialFolders.Item('Programs') 'BackgroundBuddy.lnk'),
  (Join-Path $ws.SpecialFolders.Item('Desktop') 'BackgroundBuddy.lnk')
)) {
  if (Test-Path -LiteralPath $link) { Remove-Item -LiteralPath $link -Force -ErrorAction SilentlyContinue }
}

$kept = $null
if ($KeepSettings -and (Test-Path -LiteralPath $InstallDir)) {
  $kept = Join-Path ([IO.Path]::GetTempPath()) ('bb-keep-' + [Guid]::NewGuid().ToString('N'))
  New-Item -ItemType Directory -Path $kept | Out-Null
  foreach ($f in 'config.json', 'pairing.json') {
    $p = Join-Path $InstallDir $f
    if (Test-Path -LiteralPath $p) { Copy-Item -LiteralPath $p -Destination $kept }
  }
}

if (Test-Path -LiteralPath $InstallDir) {
  Remove-Item -LiteralPath $InstallDir -Recurse -Force -ErrorAction SilentlyContinue
}
if (Test-Path -LiteralPath $InstallDir) {
  Write-Host "FAIL  $InstallDir is still there: quit BackgroundBuddy and run this again." -ForegroundColor Red
  exit 1
}

# web view cache and other per-user data the app made
$web = Join-Path $env:LOCALAPPDATA 'BackgroundBuddy'
if (Test-Path -LiteralPath $web) { Remove-Item -LiteralPath $web -Recurse -Force -ErrorAction SilentlyContinue }

if ($kept) {
  New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
  Get-ChildItem -LiteralPath $kept | Copy-Item -Destination $InstallDir
  Remove-Item -LiteralPath $kept -Recurse -Force -ErrorAction SilentlyContinue
  Write-Host 'BackgroundBuddy is removed. Settings were kept in the install folder.'
} else {
  Write-Host 'BackgroundBuddy is removed.'
}
