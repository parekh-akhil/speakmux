# Tries install.ps1 on Windows with the files of the server $env:SPEAKMUX_DOWNLOAD
# names: installs without and with the Path, again, and refuses a changed file.
$ErrorActionPreference = "Stop"
$program = "$env:LOCALAPPDATA\Programs\speakmux\speakmux.exe"
# Without an answer the Path stays as it is.
$before = [Environment]::GetEnvironmentVariable("Path", "User")
$env:SPEAKMUX_ADD_TO_PATH = "0"
irm "$env:SPEAKMUX_DOWNLOAD/install.ps1" | iex
if ((& $program --version | Select-Object -First 1) -ne "speakmux $env:VERSION") { throw "another version" }
if ([Environment]::GetEnvironmentVariable("Path", "User") -ne $before) { throw "the Path was changed" }
$env:SPEAKMUX_ADD_TO_PATH = "1"
foreach ($time in "first", "second") {
  irm "$env:SPEAKMUX_DOWNLOAD/install.ps1" | iex
  if ((speakmux --version | Select-Object -First 1) -ne "speakmux $env:VERSION") { throw "another version" }
}
$path = [Environment]::GetEnvironmentVariable("Path", "User") -split ";"
if (@($path | Where-Object { $_ -like "*\Programs\speakmux" }).Count -ne 1) { throw "Path: $path" }
$env:SPEAKMUX_BIN = "$PWD\changed"
$env:SPEAKMUX_DOWNLOAD += "/changed"
$refused = $false
try { Get-Content release/install.ps1 -Raw | iex } catch { "$_"; $refused = "$_" -like "*checksum*" }
if (-not $refused -or (Test-Path $env:SPEAKMUX_BIN)) { throw "the changed file was not refused" }
