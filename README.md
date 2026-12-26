<div align="center">

<img src="assets/logo/logo.svg" width="112" alt="Logo of Touchstone CI">

<h1>Touchstone CI</h1>

Tests every new commit on your computer, in a Docker container without network and with tight limits.

[Website](https://touchstone-ci.nafru.com/en/) | [Download](https://github.com/0furkancolak/touchstone-ci/releases/latest) | [Sponsor](https://github.com/sponsors/nafrucom)

English | [Türkçe](README.tr.md) | [Deutsch](README.de.md)

[![Latest release](https://img.shields.io/github/v/release/0furkancolak/touchstone-ci?label=release)](https://github.com/0furkancolak/touchstone-ci/releases/latest)
[![State of the CI](https://github.com/0furkancolak/touchstone-ci/actions/workflows/ci.yml/badge.svg)](https://github.com/0furkancolak/touchstone-ci/actions/workflows/ci.yml)
[![Licence: Apache-2.0](https://img.shields.io/badge/licence-Apache--2.0-blue)](LICENSE)

</div>

![Terminal: touchstone-ci list shows three commits, one failed and two passed, log shows the failed step with its message, and stats shows how often each step passed](docs/ekran.png)

## It worked on my machine

When you run tests in your own folder, everything leaks into the result: a file you forgot to add, a package installed on your machine, a service left running. Whether the commit works on its own is usually something remote CI tells you, after the push.

Touchstone CI brings that check to your computer. It takes only what is in the commit, unpacks it in a container and runs your steps there. Your working directory, index and branches stay as they are. You keep working, and each commit gets a result and a log.

## Features

- **Watches your branches.** Commits made while it was closed are tested the next time it starts.
- **Tight limits from the start.** No network, no capabilities, 1024 MB of memory, one CPU, 256 processes and 600 seconds per step. The network and the limits can be changed.
- **Several versions, one file.** The same steps can run in `python:3.12` and `python:3.13`.
- **Conditions and artifacts.** Steps can run always, only after a failure or only when certain files changed. Reports and other files can be kept.
- **A commit cannot loosen its limits.** The step file is read from your working directory at the start. Settings that reach your machine are in a separate file that no commit can change.
- **Shows flaky steps.** `stats` lists durations and steps that both passed and failed on the same commit.
- **Cleans up after itself.** Containers are removed on success, failure, timeout and Ctrl-C, and only its own are touched.
- **Fits into scripts.** Clear exit codes, `list --json`, an HTML report and a notify command.

## Install

You need git 2.31 or later, the `docker` command and a running Docker. On Windows, Docker has to run Linux containers.

### macOS and Linux

With [Homebrew](https://brew.sh). The Mac package runs on Apple Silicon and Intel.

```sh
brew install 0furkancolak/tap/touchstone-ci
```

### Windows

With [Scoop](https://scoop.sh):

```powershell
scoop bucket add 0furkancolak https://github.com/0furkancolak/scoop-bucket
scoop install touchstone-ci
```

### Installers

[The page of the latest release](https://github.com/0furkancolak/touchstone-ci/releases/latest) has `-setup.exe` for Windows and `.deb` for Debian and Ubuntu, and a `.tar.gz` for other Linux systems. The Mac package is signed and approved by Apple. The Windows file is not signed, so Windows warns when it is opened.

### From source

With Rust 1.89 or later:

```sh
git clone https://github.com/0furkancolak/touchstone-ci
cd touchstone-ci
cargo install --locked --path .
```

## Quick start

`touchstone-ci init` writes a first `touchstone-ci.toml` that fits your project. It can look like this:

```toml
image = "alpine:3.20"

[[steps]]
name = "lint"
run = "sh -n test.sh"

[[steps]]
name = "test"
run = "sh ./test.sh"
```

Then, in the same directory:

```sh
touchstone-ci check          # checks the file without running anything
touchstone-ci run --follow   # tests HEAD now and shows the output
touchstone-ci watch --tui    # waits for commits, with a live screen
touchstone-ci list           # past results
touchstone-ci log HEAD~1     # the log of one commit
touchstone-ci rerun          # tests commits again that did not pass
```

`run` exits with 0 (passed), 1 (failed or timed out), 2 (could not test) or 130 (stopped).

## Limits

- **Docker isolates less than a virtual machine.** Do not rely on it alone for hostile code.
- The notify command in `.git/touchstone-ci/local.toml` runs on your own computer, outside of the container.
- **On Windows it was never tried with a real Docker**, and nobody has used it there by hand. The tests run there with a stand-in for `docker`.
- **On macOS it was only tried with OrbStack.** Docker Desktop, Colima and a real Intel Mac were not tried. On Linux it was run with Docker 29.
- Tests that download dependencies need an image that contains them, a read-only cache, or `network = "bridge"`.
- The use of the disk has no limit unless you set `disk_mb`. It is measured once a second, so a fast step can exceed it for a moment.
- One `watch`, `run` or `rerun` at a time per repository. `--jobs` runs several containers inside it.
- It does not run GitHub Actions files. Steps are plain shell commands.

[All limits](docs/usage.md#limits)

## Documentation

- [Detailed reference](docs/usage.md): every command and option, all settings, exit codes, how it works and all limits
- [Changelog](CHANGELOG.md)

## Contributing

Bugs and ideas are welcome in [the issues](https://github.com/0furkancolak/touchstone-ci/issues). `cargo test` runs the tests. A security problem does not belong in a public issue. [SECURITY.md](SECURITY.md) says how to report it privately.

## Support

If Touchstone CI is useful to you, you can support it on [GitHub Sponsors](https://github.com/sponsors/nafrucom). Every feature stays free either way. For anything else there is [the contact page of Nafru](https://nafru.com/en/contact).

## Licence

[Apache-2.0](LICENSE). The licences of the software inside are in [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt).
