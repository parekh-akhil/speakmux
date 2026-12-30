speakmux: every speech engine, one API.

Start here:

    speakmux setup

It asks for a provider or a model for this computer, makes a key for your app
and starts the gateway. `speakmux help` lists every command.

On a Mac, when a browser downloaded the file: macOS stops the program as soon
as it starts, because it is not signed with an Apple certificate. Allow this
folder first, in a terminal that is in it:

    xattr -dr com.apple.quarantine .

On Windows, when it says that it protected your PC: More info, Run anyway.

How to install, update and remove it:
https://github.com/parekh-akhil/speakmux/blob/main/docs/install.md

speakmux is under the Apache License 2.0, in the file LICENSE. The software it
is made with is in THIRD-PARTY-LICENCES.txt, each part with its licence.
