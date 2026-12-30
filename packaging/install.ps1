# Installs speakmux on Windows, or puts a new version in place of an old one:
#
#   irm https://github.com/parekh-akhil/speakmux/releases/latest/download/install.ps1 | iex
#
# It takes the file for Windows from the page of the release, compares its
# checksum and copies the programs to %LOCALAPPDATA%\Programs\speakmux. Then it
# asks whether it may add that folder to your own Path. It needs no administrator
# and changes nothing else: your settings in the folder .speakmux stay as they are.
#
# What can be set before it, such as $env:SPEAKMUX_LITE = "1":
#
#   SPEAKMUX_VERSION    a version, such as 0.1.0, in place of the latest one
#   SPEAKMUX_LITE       1 for the smaller build, without speech models of its own
#   SPEAKMUX_BIN        the folder for the programs
#   SPEAKMUX_DOWNLOAD   the address of a folder with the files of a release
#   SPEAKMUX_ADD_TO_PATH   1 to add the folder to your Path without a question, 0 not to
#
# To remove it: speakmux autostart off; speakmux stop; then delete the folder.

function Install-Speakmux {
    $ErrorActionPreference = "Stop"
    # The progress bar of Windows PowerShell makes a download many times slower.
    $ProgressPreference = "SilentlyContinue"
    [Net.ServicePointManager]::SecurityProtocol =
        [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    $releases = "https://github.com/parekh-akhil/speakmux/releases"
    if (-not [Environment]::Is64BitOperatingSystem) {
        throw "speakmux was not installed: it needs a 64-bit Windows"
    }
    $name = "speakmux-windows-x64"
    if ($env:SPEAKMUX_LITE -eq "1") { $name = "speakmux-lite-windows-x64" }
    if ($env:SPEAKMUX_DOWNLOAD) {
        $from = $env:SPEAKMUX_DOWNLOAD
    } elseif ($env:SPEAKMUX_VERSION) {
        $from = "$releases/download/v" + $env:SPEAKMUX_VERSION.TrimStart("v")
    } else {
        $from = "$releases/latest/download"
    }
    $folder = "$env:LOCALAPPDATA\Programs\speakmux"
    if ($env:SPEAKMUX_BIN) { $folder = $env:SPEAKMUX_BIN }

    $work = Join-Path ([IO.Path]::GetTempPath()) ("speakmux-" + [Guid]::NewGuid().ToString("N"))
    New-Item -ItemType Directory $work | Out-Null
    try {
        Write-Host "Downloading $name.zip"
        Invoke-WebRequest -UseBasicParsing "$from/SHA256SUMS" -OutFile "$work\SHA256SUMS"
        Invoke-WebRequest -UseBasicParsing "$from/$name.zip" -OutFile "$work\$name.zip"
        $expected = ""
        foreach ($line in Get-Content "$work\SHA256SUMS") {
            $words = $line -split "\s+"
            if ($words[1] -eq "$name.zip") { $expected = $words[0] }
        }
        if (-not $expected) {
            throw "speakmux was not installed: the release has no checksum for $name.zip"
        }
        if ((Get-FileHash "$work\$name.zip" -Algorithm SHA256).Hash -ne $expected) {
            throw "speakmux was not installed: the download is not the file of the release, its checksum is another one"
        }

        Expand-Archive "$work\$name.zip" $work
        # All it says, and then its first line: stopping it early would lose its exit code.
        $said = @(& "$work\$name\speakmux.exe" --version)
        if ($LASTEXITCODE -ne 0) { throw "speakmux was not installed: the program does not run here" }
        New-Item -ItemType Directory -Force $folder | Out-Null
        try {
            Copy-Item "$work\$name\*" $folder -Force
        } catch {
            throw "speakmux was not installed: $folder cannot be written to. If speakmux runs, stop it with: speakmux stop"
        }
        Write-Host "$($said[0]) is in $folder"
    } finally {
        # A virus scanner may still read the program that just ran, and Windows does not delete it
        # then. What stays after five seconds is left in the folder for temporary files.
        for ($try = 0; $try -lt 20 -and (Test-Path $work); $try++) {
            if ($try) { Start-Sleep -Milliseconds 250 }
            Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
        }
    }

    # The Path as it is written, with names such as %USERPROFILE% left in it.
    $key = Get-Item "HKCU:\Environment"
    $path = [string]$key.GetValue("Path", "", "DoNotExpandEnvironmentNames")
    $known = ($path -split ";") -contains $folder
    $add = $env:SPEAKMUX_ADD_TO_PATH -eq "1"
    if (-not $known -and -not $env:SPEAKMUX_ADD_TO_PATH -and -not [Console]::IsInputRedirected) {
        $answer = Read-Host "Add it to your Path, so that you can type just speakmux? [Y/n]"
        $add = $answer -notmatch "^\s*n"
    }
    if (-not $known -and $add) {
        $path = (@($path.TrimEnd(";"), $folder) | Where-Object { $_ }) -join ";"
        Set-ItemProperty "HKCU:\Environment" -Name Path -Value $path -Type ExpandString
        # Setting any variable this way tells the programs that run about the change.
        [Environment]::SetEnvironmentVariable("SPEAKMUX_INSTALL", "1", "User")
        [Environment]::SetEnvironmentVariable("SPEAKMUX_INSTALL", $null, "User")
        Write-Host "Your Path has the folder now, in every terminal you open from here on."
        $known = $true
    }
    $program = "& `"$folder\speakmux.exe`""
    if ($known) {
        $program = "speakmux"
        if (($env:Path -split ";") -notcontains $folder) { $env:Path = "$env:Path;$folder" }
    }
    Write-Host ""
    Write-Host "To set it up:"
    Write-Host ""
    Write-Host "    $program setup"
}

Install-Speakmux
