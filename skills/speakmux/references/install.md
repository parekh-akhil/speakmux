# Install and set up speakmux

For an AI agent that sets speakmux up with its user. Go in this order. Everything here is for one user account: it
needs no administrator, and nothing leaves `127.0.0.1`.

## 1. Look, and change nothing yet

- System and processor: `uname -sm`, or `$env:PROCESSOR_ARCHITECTURE` in PowerShell. There are builds for Linux and
  macOS on x64 and ARM64, and for Windows on x64. Linux needs glibc 2.35 or newer (`ldd --version`), so not Alpine.
- Free disk space, and whether `speakmux --version` or `~/.local/bin/speakmux --version` already answers. If it
  does, skip step 3.

## 2. Ask once, with the whole plan

First learn how the user wants to use it, in one question: **on this computer**, free and private, or **with a cloud
provider** they have a key for. Suggest this computer if they have no preference. Ask which languages they speak or
record.

For this computer, take one model for each side:

| Model | For | Download | Memory | Licence |
| --- | --- | --- | --- | --- |
| `whisper-turbo` | Speech to text, about 100 languages. The usual choice | 564 MB | 1.8 GB | [MIT](https://github.com/openai/whisper/blob/main/LICENSE) |
| `parakeet-v3` | Quick speech to text, English and 24 other languages of Europe. **No Hindi or other language of India** | 488 MB | 0.9 GB | [CC-BY-4.0](https://creativecommons.org/licenses/by/4.0/legalcode) |
| `whisper-base` | Speech to text, **English only**, for a slow or small computer | 208 MB | less | [MIT](https://github.com/openai/whisper/blob/main/LICENSE) |
| `omnilingual-1b` | Speech to text for languages Whisper is weak in. No punctuation | 788 MB | 1.4 GB | [Apache-2.0](https://github.com/facebookresearch/omnilingual-asr/blob/main/LICENSE) |
| `supertonic-3` | Text to speech, 31 languages, ten voices | 129 MB | 0.3 GB | [OpenRAIL-M](https://huggingface.co/Supertone/supertonic-3/blob/main/LICENSE): some uses are banned, such as medical advice or passing as a real person, and listeners must be told that a machine speaks |
| `paradee-1.3` | Text to speech for a small or slow computer: English, and Hindi, French or Spanish. Each voice has one language; `speakmux voices` lists them | 11 MB | 0.25 GB | [Apache-2.0](https://github.com/sahilmahendrakar/paradee/blob/main/LICENSE) |

Then show the plan and wait for a yes:

> To set up speakmux I would:
> 1. install one program in `<folder>` with `<the command of step 3>`. It checks the download's checksum itself. I can
>    show you the script first.
> 2. download `<models>`, `<size>` in all, under these licences: `<each name with its link>`.
> 3. start it in the background, reachable only from this computer, on port 8080 or the next free one.
>
> Should I go ahead, and do you accept those licences?

A yes covers what the plan says and no more. Ask again when something changes, such as another model.

## 3. Install the program

**Linux and macOS**, into `~/.local/bin`:

```sh
curl -fsSL https://github.com/parekh-akhil/speakmux/releases/latest/download/install.sh | sh
```

**Windows**, in PowerShell, into `%LOCALAPPDATA%\Programs\speakmux`:

```powershell
irm https://github.com/parekh-akhil/speakmux/releases/latest/download/install.ps1 | iex
```

If the user wants to see it first, save the script, read it with them, and run **that file**, not the line above:

```sh
curl -fsSL https://github.com/parekh-akhil/speakmux/releases/latest/download/install.sh -o /tmp/speakmux-install.sh
less /tmp/speakmux-install.sh
sh /tmp/speakmux-install.sh
```

- The script compares the SHA-256 checksum with the one of the release and stops when they differ. If it stops for
  that, stop too and tell the user. Never go around it.
- When it prints a line for the shell's `PATH`, show it and offer to add it. Until then use the full path,
  `~/.local/bin/speakmux`. On Windows, `$env:SPEAKMUX_ADD_TO_PATH = "1"` before the command adds the folder to the
  user's Path; set it only if they agreed.
- If there is no build for the system, or in a container, use
  [Docker](https://github.com/parekh-akhil/speakmux/blob/main/docs/docker.md) and keep `127.0.0.1` in `--publish`.

Check it: `speakmux --version`.

## 4. Choose how it speaks and listens

### On this computer

```sh
speakmux provider add local
speakmux model get MODEL_FOR_SPEECH_TO_TEXT --yes
speakmux model get supertonic-3 --yes
speakmux setup --yes
```

- The first line makes the settings, and takes the next free port when another program uses 8080.
- `--yes` on `model get` accepts the licence, so run it only for a model whose licence the user accepted in step 2.
- A download can take minutes: allow a long time limit. One that breaks off goes on where it stopped when you run it again.
- The last line makes the routes from the models that are there, and starts the gateway. If it fails, solve what it names
  and run it again: it keeps what is done.

### With a cloud provider

The key is the user's to type. Ask them to run this in their own terminal, not through you:

```sh
speakmux setup
```

It asks for the provider, reads the key without showing it, tests it at no cost, makes the routes and starts the
gateway. Wait until they say that it is done, then check with `speakmux status`. `speakmux setup --yes` does not help
here: without a provider it only stops. Later keys can also be added on the web page, under **Services**.

Do not use `--key-env` or `--key-stdin` on your own: they would take the key through your hands.

## 5. Try it

```sh
speakmux say "The weather is nice today." --out speakmux-test.wav
speakmux transcribe speakmux-test.wav
speakmux status
```

The text should come back, or very nearly. With a cloud provider these two are paid calls of a fraction of a cent:
say so first. Delete `speakmux-test.wav` afterwards.

## 6. Tell the user

- It runs in the background, and `speakmux stop` ends it. It does not start by itself at sign-in; offer
  `speakmux autostart on`.
- `speakmux web` opens its page. The first time it gives a link to choose the admin password. `setup` prints such a
  link too. It is the user's: do not open it, and do not repeat it in a file or a log.
- Offer to install this skill for later, if you only read it from the web. See
  [the guide for agents](https://github.com/parekh-akhil/speakmux/blob/main/docs/agents.md#install-the-skill).

## Update

Read the [changelog](https://github.com/parekh-akhil/speakmux/blob/main/CHANGELOG.md) for changes to the settings,
offer to copy the folder `~/.speakmux` first, and ask. Then:

- Linux and macOS: the line of step 3, then `speakmux restart`.
- Windows: `speakmux stop`, the line of step 3, then `speakmux start`.

## Remove

Ask first, and ask separately about `~/.speakmux`: it holds the settings, the keys, the usage log and the models.

```sh
speakmux stop
speakmux autostart off
rm ~/.local/bin/speakmux
```

On Windows, delete the folder `%LOCALAPPDATA%\Programs\speakmux` in place of the last line.

Keep the order: on Linux, `autostart off` also deletes the systemd service file, but not while the gateway runs.
Version 0.1.0 leaves that file: `rm ~/.config/systemd/user/speakmux*.service`.
