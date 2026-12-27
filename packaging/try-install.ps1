# Tries install.ps1 on Windows with the files of the server $env:SPEAKMUX_DOWNLOAD
# names: installs twice, then checks that a changed file is refused.
$ErrorActionPreference = "Stop"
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
