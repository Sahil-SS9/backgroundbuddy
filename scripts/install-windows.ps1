#requires -Version 5.1
<#
.SYNOPSIS
  Installs BackgroundBuddy for the current user on Windows.
.DESCRIPTION
  Downloads the latest release (or uses -ZipPath), copies it to %LOCALAPPDATA%\Programs\BackgroundBuddy,
  optionally sets up an OpenAI-compatible model in config.json, adds a Start Menu shortcut and runs
  `backgroundbuddy.exe --self-check`.
.EXAMPLE
  irm https://raw.githubusercontent.com/Sahil-SS9/backgroundbuddy/main/scripts/install-windows.ps1 | iex
.EXAMPLE
  .\install-windows.ps1 -ZipPath .\backgroundbuddy-windows-x64.zip -BrainUrl https://api.openai.com/v1 -BrainKey $env:OPENAI_API_KEY -BrainModel gpt-4o-mini -SttModel whisper-1
#>
param(
  [string]$Repo = 'Sahil-SS9/backgroundbuddy',
  [string]$Version = 'latest',
  [string]$ZipPath = '',
  [string]$InstallDir = (Join-Path $env:LOCALAPPDATA 'Programs\BackgroundBuddy'),
  [string]$BrainUrl = '',
  [string]$BrainKey = '',
  [string]$BrainModel = '',
  [string]$SttModel = '',
  [switch]$NoPrompt,
  [switch]$NoShortcut,
  [switch]$Start,
  [switch]$StartWithWindows,
  [switch]$NoSelfCheck
)

$ErrorActionPreference = 'Stop'
function Say([string]$m) { Write-Host $m }
function Fail([string]$m) { Write-Host "FAIL  $m" -ForegroundColor Red; exit 1 }

Say 'BackgroundBuddy installer'
$tmp = Join-Path ([IO.Path]::GetTempPath()) ('backgroundbuddy-install-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $tmp | Out-Null
try {
  # ---- 1. get the package
  $zip = $ZipPath
  if (-not $zip) {
    $base = if ($Version -eq 'latest') { "https://github.com/$Repo/releases/latest/download" }
            else { "https://github.com/$Repo/releases/download/v$Version" }
    $zip = Join-Path $tmp 'backgroundbuddy-windows-x64.zip'
    Say "Downloading $base/backgroundbuddy-windows-x64.zip"
    Invoke-WebRequest -UseBasicParsing -Uri "$base/backgroundbuddy-windows-x64.zip" -OutFile $zip
    $shaFile = Join-Path $tmp 'backgroundbuddy-windows-x64.zip.sha256'
    try { Invoke-WebRequest -UseBasicParsing -Uri "$base/backgroundbuddy-windows-x64.zip.sha256" -OutFile $shaFile -ErrorAction Stop }
    catch { Fail 'the release checksum could not be downloaded; nothing was installed. Try again, or use -ZipPath with a copy you trust.' }
    $want = ((Get-Content $shaFile -Raw).Trim() -split '\s+')[0].ToLowerInvariant()
    $got = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($want -ne $got) { Fail 'the download does not match its published checksum; nothing was installed' }
    Say 'Checksum OK'
  }
  if (-not (Test-Path -LiteralPath $zip)) { Fail "package not found: $zip" }

  $out = Join-Path $tmp 'out'
  Expand-Archive -LiteralPath $zip -DestinationPath $out -Force
  $found = Get-ChildItem -Path $out -Recurse -Filter 'backgroundbuddy.exe' | Select-Object -First 1
  if (-not $found) { Fail 'backgroundbuddy.exe is not in the package' }
  $src = $found.Directory.FullName
  $ver = (Get-Item $found.FullName).VersionInfo.ProductVersion
  Say "Package: $ver"

  # ---- 2. close a running copy
  Get-Process backgroundbuddy, 'cua-driver', 'cua-driver-uia' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Milliseconds 600

  # ---- 3. copy the program, keeping the user's own files
  New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
  $keep = @('config.json', 'pairing.json', 'backgroundbuddy.log', 'previous.log', 'self-check.txt', 'error.log', 'today.json', 'sessions.json', 'shortcuts.json', 'known.json')
  Get-ChildItem -LiteralPath $src -Force | Where-Object { $_.Name -notin $keep } | ForEach-Object {
    Copy-Item -LiteralPath $_.FullName -Destination $InstallDir -Recurse -Force
  }
  Say "Installed to $InstallDir"

  # Cua, if its zip came with the package: extract it once
  $cuaDir = Join-Path $InstallDir 'cua'
  if (-not (Test-Path (Join-Path $cuaDir 'cua-driver.exe'))) {
    $cuaZip = Get-ChildItem -LiteralPath $cuaDir -Filter '*.zip' -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($cuaZip) {
      $cuaOut = Join-Path $tmp 'cua'
      Expand-Archive -LiteralPath $cuaZip.FullName -DestinationPath $cuaOut -Force
      $cuaExe = Get-ChildItem -Path $cuaOut -Recurse -Filter 'cua-driver.exe' | Select-Object -First 1
      if ($cuaExe) {
        Copy-Item -Path (Join-Path $cuaExe.Directory.FullName '*') -Destination $cuaDir -Recurse -Force
        Remove-Item -LiteralPath $cuaZip.FullName -Force -ErrorAction SilentlyContinue
        Say 'Cua installed (clicking and typing in apps)'
      }
    }
  }

  # ---- 4. the brain: OpenAI-compatible model, or pair Hermes later
  $cfgPath = Join-Path $InstallDir 'config.json'
  if (-not $BrainUrl -and -not $BrainModel -and -not $NoPrompt) {
    $answer = Read-Host 'OpenAI-compatible address (leave empty to pair Hermes later, for example https://api.openai.com/v1)'
    if ($answer) {
      $BrainUrl = $answer
      $sec = Read-Host 'API key (leave empty for a local server that needs none)' -AsSecureString
      $bstr = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($sec)
      try { $BrainKey = [Runtime.InteropServices.Marshal]::PtrToStringBSTR($bstr) } finally { [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($bstr) }
      $BrainModel = Read-Host 'Model (for example gpt-4o-mini, or qwen3.5:4b for Ollama)'
      $SttModel = Read-Host 'Speech-to-text model (leave empty for none, or whisper-1)'
    }
  }
  if ($BrainUrl -and $BrainModel) {
    $obj = $null
    if (Test-Path -LiteralPath $cfgPath) {
      try { $obj = Get-Content -LiteralPath $cfgPath -Raw | ConvertFrom-Json } catch { $obj = $null }
    }
    if (-not $obj) { $obj = New-Object psobject }
    $oldBrain = $null
    if ($obj.PSObject.Properties.Name -contains 'brain') { $oldBrain = $obj.brain }
    $oldSttModel = if ($oldBrain -and $oldBrain.PSObject.Properties.Name -contains 'stt_model') { $oldBrain.stt_model } else { '' }
    $oldSttUrl = if ($oldBrain -and $oldBrain.PSObject.Properties.Name -contains 'stt_url') { $oldBrain.stt_url } else { '' }
    $oldSttKey = if ($oldBrain -and $oldBrain.PSObject.Properties.Name -contains 'stt_key') { $oldBrain.stt_key } else { '' }
    $keepSttModel = if ($SttModel) { $SttModel } else { $oldSttModel }
    $brain = [pscustomobject]@{
      kind = 'openai'; url = $BrainUrl; key = $BrainKey; model = $BrainModel
      stt_model = $keepSttModel; stt_url = $oldSttUrl; stt_key = $oldSttKey
    }
    $obj | Add-Member -NotePropertyName brain -NotePropertyValue $brain -Force
    $json = $obj | ConvertTo-Json -Depth 20
    [IO.File]::WriteAllText($cfgPath, $json, (New-Object System.Text.UTF8Encoding($false)))
    Say "Brain set to $BrainModel at $BrainUrl"
  } elseif (Test-Path -LiteralPath (Join-Path $InstallDir 'pairing.json')) {
    Say 'Using the existing Hermes pairing'
  } else {
    Say 'No brain configured yet: pair Hermes (put pairing.json here) or set "brain" in config.json'
  }

  # ---- 5. shortcuts and starting with Windows
  if (-not $NoShortcut) {
    $ws = New-Object -ComObject WScript.Shell
    $link = Join-Path $ws.SpecialFolders.Item('Programs') 'BackgroundBuddy.lnk'
    $sc = $ws.CreateShortcut($link)
    $sc.TargetPath = Join-Path $InstallDir 'backgroundbuddy.exe'
    $sc.WorkingDirectory = $InstallDir
    $sc.Description = 'BackgroundBuddy'
    $sc.Save()
    Say "Start Menu shortcut: $link"
  }
  if ($StartWithWindows) {
    $run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
    Set-ItemProperty -Path $run -Name 'BackgroundBuddy' -Value ('"' + (Join-Path $InstallDir 'backgroundbuddy.exe') + '" --hidden')
    Say 'Starts with Windows: on'
  }

  # ---- 6. tell them what works
  if (-not $NoSelfCheck) {
    $exe = Join-Path $InstallDir 'backgroundbuddy.exe'
    $p = Start-Process -FilePath $exe -ArgumentList '--self-check' -WorkingDirectory $InstallDir -Wait -PassThru
    $report = Join-Path $InstallDir 'self-check.txt'
    if (Test-Path -LiteralPath $report) { Get-Content -LiteralPath $report | ForEach-Object { Write-Host $_ } }
    if ($p.ExitCode -ne 0) { Say 'Some checks need attention (see above).' } else { Say 'Self-check passed.' }
  }

  if ($Start) {
    Start-Process -FilePath (Join-Path $InstallDir 'backgroundbuddy.exe') -WorkingDirectory $InstallDir
    Say 'Started BackgroundBuddy'
  }

  Say ''
  Say 'Done. Start BackgroundBuddy from the Start Menu, or run:'
  Say "  $InstallDir\backgroundbuddy.exe"
} finally {
  Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
}
