# Making a release

A release is made by the workflow [Release](../../.github/workflows/release.yml), from a tag. It builds the program for
five systems, with and without local speech, tries every download on a clean system and in Docker, and makes a
draft with them, their checksums and the two scripts that install it. Nothing is public until a maintainer publishes that draft.

## Before

1. The checks of `main` are green, and so is the last run of the workflow `Local models`.
2. The runs against the providers pass with a maintainer's own keys: the live tests of each provider
   ([its page](../providers/) has the command) and the [end-to-end runs](../../scripts/e2e/README.md). What passed is
   recorded in the manifests.
3. Look for new advisories with `cargo deny check advisories` and `npm audit --omit dev` in `web/`.

## Prepare it, in a pull request

1. Set `version` under `[workspace.package]` in `Cargo.toml` and run `cargo check`, which writes it to `Cargo.lock`.
   Set it in `web/package.json` too, with `npm version --no-git-tag-version 0.2.0` in `web/`, and run
   `cargo xtask gen-api`. Do the same with `npm version` in `packaging/npm/`.
2. In `CHANGELOG.md`, rename `[Unreleased]` to the version with the date, put an empty `[Unreleased]` above it, and
   renew the links at the end. The page of the release shows this section.
3. When a command, a message or a line that installs speakmux changed, change the [skill](../../skills/speakmux/SKILL.md)
   for AI agents too. Set the new version in the addresses of [agents.md](../agents.md), three in all. The website takes
   its prompt and its version from there.
4. Start the workflow `Release` by hand on the branch, with **Run workflow**. Its artifact `release` has the files to
   try. A pull request that changes `packaging/` runs it on its own.

## Publish it

1. After the merge, tag the commit on `main` and push the tag:

   ```sh
   git switch main && git pull
   git tag --annotate v0.2.0 --message "speakmux 0.2.0"
   git push origin v0.2.0
   ```

2. Wait for the workflow `Release`. Open the draft on the
   [releases page](https://github.com/parekh-akhil/speakmux/releases), read it, and download and start one file.
3. Choose **Publish release**. The workflow `Publish the image` then pushes the Docker image from the files of the
   release, and `Publish to PyPI` puts the same programs on PyPI.
4. Follow [install.md](../install.md) and [docker.md](../docker.md) once, as a new user would.

5. Publish the npm package, once the release is public. It downloads the program from that release, and
   `npm publish` first takes the checksums of the release into it, or stops when there is none:

   ```sh
   cd packaging/npm
   npm test
   npm publish
   ```

   Then try it with `npx speakmux@0.2.0 --version`.

The first time only: GitHub keeps a new image private. Open the package `speakmux` on the maintainer's profile, and
under **Package settings** change its visibility to public.

A version with a `-`, such as `0.2.0-rc.1`, becomes a pre-release: `latest` and the links of `install.md` stay on the
release before it.

## PyPI

The package `speakmux` on PyPI has the program of the release in it, one file for each system, made by
`packaging/pypi/build.py`. The workflow `Publish to PyPI` runs when a release is published. For a release that is out
already, start it by hand with the tag. A pre-release does not go to PyPI.

There is no token to keep. PyPI trusts the workflow, which is set once, on
[pypi.org](https://pypi.org/manage/account/publishing/): owner `parekh-akhil`, repository `speakmux`, workflow
`publish-pypi.yml`, environment `pypi`.

## crates.io

The crate `speakmux` on crates.io is a page that leads to the website, from `packaging/crate`. It is not the program:
`cargo install` would build it without the web page, which is made outside of the crates, and without local speech,
whose library is fetched first. All six crates of the workspace would also have to be published. A release changes
nothing there. When the page itself changes, raise the version in its `Cargo.toml` and run `cargo publish` in that
folder.

## When something is wrong

A draft can be deleted and its tag too; fix it, and tag again. A published version is never changed: fix it in the
next one, and say so on the page of the broken one. The same holds for npm, PyPI and crates.io, which take each
version once.
