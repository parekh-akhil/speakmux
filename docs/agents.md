# Use speakmux with your AI agent

An AI agent that can run commands on your computer, such as Claude Code, Codex, Cursor, Gemini CLI, GitHub Copilot or
OpenCode, can install speakmux for you and then use it: to write down a recording, to read a text aloud, or to connect
the app you are building.

It learns how from the speakmux **skill**, a folder of instructions in the open
[Agent Skills](https://agentskills.io) format. It is in this repository, in
[skills/speakmux](../skills/speakmux/SKILL.md), and you can read all of it.

## Let your agent install speakmux

Give it this:

```text
Set up speakmux on this computer, so that you can turn text into speech and recordings into text for me.

First read https://raw.githubusercontent.com/parekh-akhil/speakmux/v0.1.0/skills/speakmux/SKILL.md and, in the same folder, references/install.md. Follow them.

Show me your plan and wait for my yes before you install, download or change anything. Never ask me for a provider key in this chat.
```

The address names a release, so the instructions are the ones that were reviewed with it and do not change later.

It asks whether speech should be made on your own computer, which is free and private, or by a cloud provider you have a
key for. Then it shows what it would install, how large it is and under which licences, and waits.

## Install the skill

With the skill installed, you can just ask: "write down this meeting", "read this page to me", "add voice to my
app". It does nothing until speakmux itself is there, and offers to install it.

With [Node.js](https://nodejs.org), for most agents at once:

```sh
npx skills add parekh-akhil/speakmux --global
```

`skills` is an open-source tool of Vercel, not part of speakmux. It asks which agents to install for, and it counts
its use without your name; `DISABLE_TELEMETRY=1` before the command turns that off.

Without it, on Linux and macOS, for Claude Code:

```sh
mkdir -p ~/.claude/skills
curl -fsSL https://github.com/parekh-akhil/speakmux/archive/refs/tags/v0.1.0.tar.gz |
  tar -xz -C ~/.claude/skills --strip-components=2 speakmux-0.1.0/skills/speakmux
```

and for the other agents of the table:

```sh
mkdir -p ~/.agents/skills
curl -fsSL https://github.com/parekh-akhil/speakmux/archive/refs/tags/v0.1.0.tar.gz |
  tar -xz -C ~/.agents/skills --strip-components=2 speakmux-0.1.0/skills/speakmux
```

| Agent | Folder for your own skills | Tried |
| --- | --- | --- |
| Claude Code | `~/.claude/skills`, not `~/.agents/skills` | Finds the skill |
| Codex | `~/.agents/skills` | Finds the skill |
| Gemini CLI | `~/.agents/skills` | Finds the skill |
| OpenCode | `~/.agents/skills` | Finds the skill |
| Cursor, GitHub Copilot, OpenClaw | `~/.agents/skills` | Not yet: from their documentation |

In a project, `.agents/skills` or `.claude/skills` does the same for everyone who works on it. Any other agent that
reads the format should work too; its documentation names the folder. If you try one, tell us in an issue.

An agent without a terminal on your computer, such as a chat in a browser, cannot use speakmux.

## What the skill holds an agent to

- It asks before it installs, downloads, removes or changes anything.
- It never asks for a provider's key. You type that yourself, in `speakmux setup` or on the web page.
- You accept the licence of a model, not the agent.
- The gateway stays reachable from your computer only, unless you ask for more.
- It says so before a call that costs money or sends your audio or text to a provider.

These are instructions, and an agent can get them wrong. Leave its own permission prompts on, and read what it is about
to run.
