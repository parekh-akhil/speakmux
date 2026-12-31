# Install speakmux

speakmux is one program. One line downloads it, checks it and puts it where your system finds commands.

On Linux and macOS:

```sh
curl -fsSL https://github.com/parekh-akhil/speakmux/releases/latest/download/install.sh | sh
```

On Windows, in PowerShell:

```powershell
irm https://github.com/parekh-akhil/speakmux/releases/latest/download/install.ps1 | iex
```

Then run `speakmux setup`: see [the first run](#the-first-run). The same line updates it later. If you work with an AI
agent, it can do all of this for you: see [agents.md](agents.md).

The program goes to `~/.local/bin`, or to `%LOCALAPPDATA%\Programs\speakmux` on Windows, for you alone and
without an administrator. On Windows the script asks before it adds that folder to your Path; on Linux and macOS it
shows the line to add when your terminal does not look there. Both check the file against the checksum of the release
before they install it, are short, and say at the top what they do and what you can set, such as the
smaller build: read [install.sh](../packaging/install.sh) or [install.ps1](../packaging/install.ps1) first
if you like. There is also [a Docker image](docker.md).

## By hand

| System | File |
| --- | --- |
| Windows 10 or newer, 64-bit | `speakmux-windows-x64.zip` |
| macOS 11 or newer, Apple silicon (M1 and later) | `speakmux-macos-arm64.tar.gz` |
| macOS 11 or newer, Intel | `speakmux-macos-x64.tar.gz` |
| Linux on x86-64 | `speakmux-linux-x64.tar.gz` |
| Linux on ARM64, such as a Raspberry Pi 4 or 5 with a 64-bit system | `speakmux-linux-arm64.tar.gz` |

They are on the [page of the latest release](https://github.com/parekh-akhil/speakmux/releases/latest).
The Linux files need glibc 2.35 or newer: Ubuntu 22.04, Debian 12, Fedora 36 or anything later. They do not run
on Alpine Linux. A very small system, such as a bare container, also needs its package `ca-certificates`.

**Which build?** Each file has a smaller twin, such as `speakmux-lite-linux-x64.tar.gz`. It leaves out the
[speech models on your own computer](providers/local.md) and has everything else. Take it when you only use
cloud providers or servers of your own.

### Windows

In PowerShell:

```powershell
$zip = "$env:TEMP\speakmux.zip"
Invoke-WebRequest https://github.com/parekh-akhil/speakmux/releases/latest/download/speakmux-windows-x64.zip -OutFile $zip
Expand-Archive $zip "$env:LOCALAPPDATA\Programs" -Force
```

Then add its folder to your `Path`, once:

```powershell
$folder = "$env:LOCALAPPDATA\Programs\speakmux-windows-x64"
$path = [Environment]::GetEnvironmentVariable("Path", "User")
[Environment]::SetEnvironmentVariable("Path", "$path;$folder", "User")
```

Open a new terminal and run `speakmux setup`.

Keep `speakmux.exe` and `speakmuxw.exe` in one folder: the second starts speakmux at sign-in without a window.
The programs are not signed. If you downloaded the file with a browser, Windows may say that it protected your
PC: choose **More info** and **Run anyway**, after you have [checked the file](#check-the-download).

### macOS

In a terminal, on a Mac with Apple silicon:

```sh
curl -fL https://github.com/parekh-akhil/speakmux/releases/latest/download/speakmux-macos-arm64.tar.gz | tar -xz
sudo mkdir -p /usr/local/bin
sudo cp speakmux-macos-arm64/speakmux /usr/local/bin/
speakmux setup
```

On an Intel Mac, write `x64` in place of `arm64`.

The program is not signed with an Apple certificate. When a browser downloaded the file, macOS stops the program
as soon as it starts: the terminal says `killed`, or nothing at all. [Check the file](#check-the-download), unpack
it, and then allow its folder, before you copy the program:

```sh
xattr -dr com.apple.quarantine speakmux-macos-arm64
```

A file from `curl`, as above, needs none of this.

### Linux

```sh
curl -fL https://github.com/parekh-akhil/speakmux/releases/latest/download/speakmux-linux-x64.tar.gz | tar -xz
sudo cp speakmux-linux-x64/speakmux /usr/local/bin/
speakmux setup
```

On an ARM64 system, write `arm64` in place of `x64`. Without `sudo`, copy it to `~/.local/bin`, which most
systems look in.

`speakmux start` runs the gateway as a service of your own user, with systemd where there is one. For a service
of the whole computer, or one that goes on after you sign out, see
[`speakmux start`](commands.md#speakmux-start).

## The first run

`speakmux setup` asks one question at a time. It adds a provider and tests its key, or downloads a model that
runs on your computer, makes the routes `default-stt` and `default-tts` and a key for your app, and starts the
gateway in the background. It ends with the address and a few lines of Python to try.

```sh
speakmux say "Hello from speakmux." --out hello.wav
speakmux transcribe hello.wav
speakmux web
```

The last one opens the web page. [commands.md](commands.md) describes every command, and
[dashboard.md](dashboard.md) the page.

To try speakmux without an account anywhere, with models on your own computer:

```sh
speakmux provider add local
speakmux model get whisper-turbo
speakmux model get supertonic-3
speakmux setup
```

[This computer](providers/local.md) says which model suits which language and computer.

Everything `speakmux setup` does can be done on the web page too: add a service on **Services**, then make a route
on **Routes**.

## Check the download

`SHA256SUMS` on the page of the release has the checksum of every file. With it in the same folder:

| System | Command |
| --- | --- |
| Linux | `sha256sum --check --ignore-missing SHA256SUMS` |
| macOS | `shasum -a 256 --check --ignore-missing SHA256SUMS` |
| Windows, PowerShell | `Get-FileHash speakmux-windows-x64.zip`, and compare it with the line in the file |

## Update

1. Read the [changelog](../CHANGELOG.md). While the version begins with 0, a new second number, such as 0.2.0,
   may change settings or the API.
2. Copy the folder `.speakmux` in your home folder. A new version may change the file `speakmux.db` in it so
   that an older one cannot read it any more.
3. On Linux and macOS, run the line that installs it again, then `speakmux restart`. On Windows, run
   `speakmux stop` first, then the line, then `speakmux start`. By hand it is the same with the new file.

## Remove it

```sh
speakmux stop
speakmux autostart off
```

In this order nothing is left with the system: on Linux with systemd, `autostart off` also deletes the service file
that `start` wrote, but not while the gateway runs. For a gateway with a settings file of its own, run both with its
`--config` too.

Then delete the program:

- Linux and macOS: `rm ~/.local/bin/speakmux`
- Windows: `Remove-Item -Recurse "$env:LOCALAPPDATA\Programs\speakmux"`

Version 0.1.0 does not delete the service file on Linux. After it,
`rm ~/.config/systemd/user/speakmux*.service` does.

The folder `.speakmux` in your home folder holds your settings, your keys, the usage log and the models you
downloaded. Delete it too if you will not come back.

## Build it from source

You need [Rust](https://rustup.rs) and [Node.js](https://nodejs.org) 22.22.2 or newer. On Linux you also need a C
compiler, such as the package `build-essential` of Debian and Ubuntu; on Windows the C++ build tools that
rustup offers; on macOS `xcode-select --install`.

```sh
git clone https://github.com/parekh-akhil/speakmux.git
cd speakmux
cargo xtask web
cargo xtask local-engine
cargo install --path crates/speakmux --locked --features local-speech
```

`cargo xtask web` builds the web page into the program, and `cargo xtask local-engine` fetches the library for
speech on this computer and checks it. Leave out that line and `--features local-speech` for a build without it.
