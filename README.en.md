<p align="center"><img src="assets/logo/logo.svg" width="128" alt="touchstone-ci logo"></p>

# touchstone-ci

Watches local git branches, tests every new commit in a Docker container without network, and keeps a log and a result per commit.

It never touches your working tree, your index or your branches. [Türkçe ve ayrıntılı belge](README.md)

## Install

You need git 2.31 or newer, the `docker` command and a running Docker. The program only talks to Docker through that command, so it uses the same address (`DOCKER_HOST` or the selected `docker context`). OrbStack on macOS needs no extra setting.

**From a package:** Packages for macOS (Apple Silicon) and Linux (x86-64) are on the [Releases](https://github.com/0furkancolak/touchstone-ci/releases) page, once a version is published. Unpack one and copy the program to a directory in your `PATH`:

```sh
tar -xzf touchstone-ci-0.1.0-x86_64-unknown-linux-gnu.tar.gz
sudo install touchstone-ci-0.1.0-x86_64-unknown-linux-gnu/touchstone-ci /usr/local/bin/
```

**From source,** with Rust 1.89 or newer:

```sh
git clone https://github.com/0furkancolak/touchstone-ci
cd touchstone-ci
cargo install --locked --path .
```

## Use

`touchstone-ci init` writes a first `touchstone-ci.toml`. It can look like this:

```toml
images = ["python:3.12", "python:3.13"]

[[steps]]
name = "test"
run = "python -m unittest"
artifacts = ["build/report"]

[[steps]]
name = "cleanup"
run = "sh cleanup.sh"
when = "always"
```

```sh
touchstone-ci watch --tui             # wait for commits, with a live screen
touchstone-ci run --follow            # test HEAD now and show the output
touchstone-ci list                    # past results
touchstone-ci log HEAD~1              # the log of one commit
touchstone-ci rerun                   # test failed commits again
touchstone-ci stats                   # durations and flaky steps
touchstone-ci report --output ci.html # one static HTML file
```

`run` exits with 0 (passed), 1 (failed or timed out), 2 (could not test) or 130 (stopped). `touchstone-ci --help` lists every command.

By default a container has no network, no capabilities, 1024 MB of memory, one CPU, 256 processes and 600 seconds per step. Settings that reach your machine, such as a notify command or a read-only cache, are only read from `.git/touchstone-ci/local.toml`, which no commit can change.

## Limits

- On macOS it was only tried with OrbStack (macOS 27.3, Apple M4, Docker engine 29.8.2, image `alpine:3.20`): passing, failing and timed out commits, the missing network, read-only caches from `/private/tmp` and `/Volumes`, Ctrl-C and SIGTERM, retries after an unreachable Docker, and `--tui`. **Docker Desktop was not tried**, nor were Colima, Intel Macs and a signed package. On Linux it was run with Docker 29.
- Short docker commands get 60 seconds and creating a container gets 5 minutes. On an overloaded machine Docker can be slower, and the commit then ends as `error`. The next `watch`, `run` or `clean` removes a container that was created too late.
- Docker isolates less than a virtual machine. Do not rely on it alone for hostile code.
- Tests that download dependencies need an image that contains them, a cache, or `network = "bridge"`.
- Disk use is only limited with `limits.disk_mb`. It is measured once a second, so a fast step can exceed it for a moment.
- One `watch`, `run` or `rerun` at a time per repository. `--jobs` runs several containers inside it.

The [Turkish README](README.md) has all settings and the complete list of limits.

## License

[MIT](LICENSE). The licenses of the dependencies are in [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt).
