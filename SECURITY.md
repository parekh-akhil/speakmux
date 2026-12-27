# Security policy

## Supported versions

Fixes are made for the latest release and on the `main` branch. Before you report
a problem, see whether it is still there in the
[latest release](https://github.com/parekh-akhil/speakmux/releases/latest).

## Reporting a vulnerability

Please report a security problem privately. Do not open a public issue, pull
request or discussion for it.

Use GitHub's private vulnerability reporting:
<https://github.com/parekh-akhil/speakmux/security/advisories/new>

Say what you found, which version or commit it affects, and how to reproduce it.
A short proof of concept helps. If you are not sure whether something is a
security problem, report it privately anyway.

## Never post secrets

Do not put any of these in an issue, pull request, discussion, log excerpt or
test recording, even to show a bug:

- provider API keys or tokens, including partly hidden ones;
- gateway API keys or admin passwords;
- audio that contains personal data, such as a real person's voice or private
  speech.

If a key was posted by mistake, treat it as exposed. Revoke it with the provider
and create a new one, then tell the maintainer so the post can be removed.

## What to expect

The maintainer reads every report and replies in the private report. You will
be told whether the problem is accepted as a vulnerability, and you will be kept
informed while a fix is prepared. When a fix is released, the problem is
described in a published advisory, and you can ask to be credited in it.

speakmux is run by one maintainer in their own time, so we do not promise a
response time.
