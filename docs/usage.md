# Touchstone CI: detailed reference

[Türkçe](usage.tr.md) | [Main page](../README.md)

This page has every option, all settings, the exit codes, how the program works and the full list of limits. The short introduction and the installation are on [the main page](../README.md).

## Installation details

You need git 2.31 or later, the `docker` command and a running Docker.

touchstone-ci reaches Docker only through the `docker` command. It does not look for the socket, and uses whatever address `docker` uses (`DOCKER_HOST` or the selected `docker context`). OrbStack on macOS needs no extra setting. On Windows, Docker has to run Linux containers. Windows containers are not supported.

**From a package:** on macOS (Apple Silicon and Intel), `brew install 0furkancolak/tap/touchstone-ci` installs the program. On Windows (x86-64), the `-setup.exe` or Scoop does. For Linux (x86-64), the [Releases](https://github.com/0furkancolak/touchstone-ci/releases) page has a `.deb` and a `.tar.gz`, with `SHA256SUMS` beside them. After unpacking the `.tar.gz`, copy the program to a directory in your `PATH`:

```sh
tar -xzf touchstone-ci-*-x86_64-unknown-linux-gnu.tar.gz
sudo install touchstone-ci-*-x86_64-unknown-linux-gnu/touchstone-ci /usr/local/bin/
```

The macOS package is signed and approved by Apple. The Windows package is not signed, so Windows warns when a copy downloaded by hand is opened.

**From source,** with Rust 1.89 or later:

```sh
git clone https://github.com/0furkancolak/touchstone-ci
cd touchstone-ci
cargo install --locked --path .
```

## Running it

The repository to be tested gets a `touchstone-ci.toml`. `touchstone-ci init` writes a first one that fits your project, and `touchstone-ci check` checks it without running anything.

```toml
image = "alpine:3.20"

[[steps]]
name = "lint"
run = "sh -n test.sh"

[[steps]]
name = "test"
run = "sh ./test.sh"
```

Then start watching in that directory:

```console
$ touchstone-ci watch
watching branch main, Ctrl-C stops
db45b5e530 failing
  lint: running
  lint: passed in 0.0s
  test: running
  test: failed in 0.0s (exit code 3)
result: failed in 0.5s

$ touchstone-ci list
COMMIT      RESULT           TIME       AGE  SUBJECT
db45b5e530  failed           0.5s       28s  failing [step: test]
705e176188  passed           0.9s       32s  good

$ touchstone-ci log db45b5e530
[touchstone-ci] step: lint
[touchstone-ci] lint: passed in 0.0s
[touchstone-ci] step: test
bad
[touchstone-ci] test: failed in 0.0s (exit code 3)
[touchstone-ci] result: failed in 0.5s
```

| Command | What it does |
| --- | --- |
| `touchstone-ci watch [--branch BRANCH]...` | Waits for new commits and tests them. `--branch` can be repeated. Without it, the branch that is checked out is watched. |
| `touchstone-ci run [COMMIT] [--follow]` | Tests one commit now, `HEAD` by default. `--follow` shows the output of the steps live. |
| `touchstone-ci rerun [--limit NUMBER]` | Tests the newest commits again whose result is `failed`, `timed-out`, `error` or `interrupted`, at most 10 by default. |
| `touchstone-ci init` | Looks at the project (Rust, Go, Node, Python or general) and writes a sample `touchstone-ci.toml`. An existing file is not changed. |
| `touchstone-ci check` | Checks the step file and the local settings, and sums up the values in use. |
| `touchstone-ci list [--limit NUMBER] [--json]` | Lists past results, newest first. |
| `touchstone-ci status [COMMIT]` | Prints the result of a commit and reports it with the exit code. |
| `touchstone-ci log [COMMIT] [--color]` | Prints the log of a commit. `--color` keeps the colours of the tests and colours the result lines. A short id, a branch name or `HEAD~1` can be given. |
| `touchstone-ci stats` | Shows for each step the number of runs, the share that passed, the median duration, its trend, and flaky steps (passed and failed on the same commit). |
| `touchstone-ci report --output FILE [--limit NUMBER]` | Writes the latest results, the last 64 KB of the logs and the statistics into one HTML file. It only replaces an older report. |
| `touchstone-ci prune --keep NUMBER [--dry-run]` | Deletes all but the newest NUMBER results with their logs. `--dry-run` only shows what would be deleted. |
| `touchstone-ci clean` | Removes containers left behind by a touchstone-ci that was killed. |

Every command accepts `--repo PATH`, and `watch`, `run`, `rerun` and `check` also accept `--config FILE`. `watch`, `run` and `rerun` take the number of containers that may run at the same time with `--jobs NUMBER`, 1 by default.

Exit codes of `run` and `rerun`: `0` passed, `1` a test failed or timed out, `2` the tests could not run, `130` stopped. `watch` exits with `0` when it is stopped, and the results of the tests do not affect that. If it cannot start, the code is `2`.

Exit codes of `status`: `0` passed, `1` a test failed or timed out, `2` the tests could not run, `3` no result yet (not tested, still running or interrupted).

More options for `watch`:

- `--tui`: shows a live screen instead of lines: branches with the number of waiting commits, running steps, results, warnings. `q` or Ctrl-C stops it.
- `--latest-only`: when several commits arrive together, only the newest is tested.
- `--retries NUMBER` and `--retry-wait SECONDS`: a commit that ended as `error` because of Docker is tried again. By default there are 3 attempts and the first pause is 10 seconds, and the pause doubles each time (up to 5 minutes). Failed tests are not tried again.
- `--interval SECONDS`: how often the branches are looked at, 2 by default.

Ctrl-C is enough to stop. Ctrl-\, `kill` (SIGTERM) and closing the terminal (SIGHUP) clean up in the same way and give the same exit codes. On Windows so does Ctrl+Break.

### Settings

These values are the defaults and apply even when you leave them out:

```toml
network = "none"      # "bridge" if the network is needed

[limits]
memory_mb = 1024      # swap is off
cpus = 1.0
processes = 256
step_seconds = 600    # for each step separately
log_mb = 10           # the rest is not logged, the step goes on
artifacts_mb = 50     # for all kept files of one image
```

There is one more setting under `limits`, without a default: `disk_mb` limits the space that a container may write. If it is exceeded, the step counts as failed.

Steps can run in several images and depend on a condition:

```toml
images = ["python:3.12", "python:3.13"]   # instead of `image`, at most 16

[[steps]]
name = "test"
run = "python -m unittest"
artifacts = ["build/report"]    # files or directories to keep after the step

[[steps]]
name = "docs"
run = "sh docs/check.sh"
changed = ["docs", "README.md"] # only if the commit changed one of these

[[steps]]
name = "cleanup"
run = "sh cleanup.sh"
when = "always"                 # or "failure", "success" by default
```

- Each image runs in its own container and gets its own log. At the end there is one result line per image. A commit counts as passed only if it passes in every image.
- An `always` step also runs after an earlier step failed, a `failure` step only then. Neither improves the result of the commit. They do not run after Ctrl-C or a Docker error.
- A step whose `changed` condition is not met appears as `skipped` and does not harm the result.
- Kept files are copied to `.git/touchstone-ci/runs/<commit>/artifacts/`, for further images to `artifacts-2`, `artifacts-3` and so on. A file that is missing or too large gives a warning and does not fail the test.

Unknown fields and values out of range are errors.

### Local settings

Settings that reach your computer are in a separate, optional file, `.git/touchstone-ci/local.toml`:

```toml
jobs = 2      # how many containers may run at once, 1 by default
keep = 200    # keep only the newest 200 results after each result, all by default

[notify]
run = 'echo "$TOUCHSTONE_CI_COMMIT $TOUCHSTONE_CI_RESULT $TOUCHSTONE_CI_SECONDS" >> results.txt'
timeout_seconds = 10

[[cache]]
source = "/home/user/packages"    # on macOS for example "/Users/user/packages"
target = "/cache/packages"
```

- `jobs` applies when `--jobs` is not given. The limits for memory and CPU are per container, so the total use is multiplied by this number.
- `keep` does not touch the result of a run in progress.
- `notify` runs **on your own computer** after each result, with `sh -c`, on Windows with `cmd /c`. It gets the commit id, the result (`passed`, `failed`, `timed-out`, `error`, spelled as in `list --json`) and the duration as environment variables. It starts in the `.git/touchstone-ci` directory. It is stopped when its time is up, and an error in it is only a warning that does not change the CI result. It does not run for tests stopped with Ctrl-C.
- `cache` attaches a directory to the container, read-only. It is meant for dependencies that were downloaded earlier, because the network is off. Sources such as `/`, your whole home directory, `~/.ssh`, the macOS keychain and directories that contain the Docker socket are refused.

On Windows the same file looks like this. Single quotes around a path allow backslashes:

```toml
[notify]
run = '(echo %TOUCHSTONE_CI_COMMIT% %TOUCHSTONE_CI_RESULT% %TOUCHSTONE_CI_SECONDS%)>> results.txt'

[[cache]]
source = 'C:\packages'
target = "/cache/packages"
```

- The `notify` command must be a single line, because `cmd` does not run further lines.
- The source of a `cache` must be on a drive with a letter, and network paths (`\\server\share`) are refused. So are the Docker, Microsoft and GnuPG directories in `AppData`, `C:\ProgramData\Docker` and `C:\Windows\System32\config`.

These settings cannot be written in `touchstone-ci.toml`. That file is part of the repository and a `git pull` can change it, while no commit can change a file under `.git`. The commit title is left out of the notify command on purpose, because whoever writes the commit decides what it says.

## How it works

1. `watch` looks at the tips of the branches every 2 seconds. The first time, it only records where they are and does not test old commits. Later it continues where it left off, so commits that arrived while it was closed are tested too.
2. The commit is checked out with a temporary index into a new directory under `.git/touchstone-ci/work`.
3. If the image is not there, `docker pull` downloads it. The container is created without network, without privileges (`--cap-drop ALL`, `no-new-privileges`) and with limits for memory, CPU and processes. The files are copied to `/workspace` with root as their owner, and no directory of your computer is attached. The only exception is the read-only caches that you wrote in the local settings.
4. The steps run one after another in the same container with `sh -c`. After the first failed step, only steps that ask for it with `when` still run.
5. If `jobs` is larger than 1, branches, commits and images are tested at the same time within this limit. A commit that arrives on two branches is still tested once.
6. The container and the temporary directory are removed in every case: success, failure, timeout, Ctrl-C and other stop signals.

Containers get the label `touchstone-ci.owner` with the path of the repository, and only containers with this label are removed. In parallel runs each job has a second label and removes only its own container. If touchstone-ci is killed (`kill -9`), the next `watch`, `run` or `clean` removes the container that stayed. On Windows the running `docker` commands also end together with touchstone-ci. If none of these is run, a started container stops and is removed by itself after the total time of its steps plus 5 minutes.

Results are kept under `.git/touchstone-ci/runs/<commit>/` as `result.toml` and `log.txt` (`log-2.txt` and so on for further images). When a commit is tested again, the new result replaces the old one. For `stats`, the durations of the steps are also added to `history.jsonl`, which grows to at most 4 MB.

`touchstone-ci.toml` is not read from the tested commit but from your working directory, and only at the start. So a commit cannot loosen its own limits. After a change to the file, `watch` has to be started again.

### Code layout

| Module | Subject |
| --- | --- |
| `commands` | Carrying out the commands |
| `watch` | Finds new commits and queues them |
| `parallel` | Number of jobs at the same time |
| `tester` | Trying again after a Docker problem, notifying after a result |
| `pipeline` | The whole test of one commit in all images |
| `upload` | Packing the files of the commit for the container |
| `artifacts` | Taking files out of the container |
| `container`, `docker` | The container trait and its implementation with the `docker` command |
| `config`, `local` | Step file and local settings |
| `init` | Sample step file |
| `notify` | Notify command |
| `progress`, `report`, `dashboard` | Events, line output and live screen |
| `stats`, `html` | Statistics and HTML report |
| `git`, `git_modes` | Reading and checking out commits, file information that Windows cannot store |
| `store` | Results, logs, lock |
| `process` | Running child processes with a time limit and a way to stop |

### Tests

```sh
cargo test                  # needs no Docker
docker pull alpine:3.20
cargo test -- --ignored     # with a real Docker
```

`cargo test` uses a fake runner in place of a container and a fake `docker` script. CI runs only these too.

## Limits

- **On macOS it was only tried with OrbStack** (macOS 27.3, Apple M4, OrbStack's Docker engine 29.8.2, image `alpine:3.20`): passing, failing and timed out commits, the missing network, read-only caches from `/private/tmp` and `/Volumes`, Ctrl-C and SIGTERM, trying again after an unreachable Docker, and `--tui`. **Docker Desktop was not tried.** Neither was Colima. The Intel half of the Mac package was only started with Rosetta, never used on a real Intel Mac. On Linux it was run with Docker 29.
- **On Windows it was never tried with a real Docker.** The tests run on GitHub's Windows Server 2022 machine with a fake program in place of `docker`. Nobody has used the program there by hand. So Docker Desktop, `cache` mounts, `--tui`, colours and closing the window are untried.
- When its window is closed, Windows gives a program a few seconds to remove its containers and then ends it. The next `watch`, `run` or `clean` removes a container that stayed.
- Windows cannot store the executable bit and symbolic links. touchstone-ci reads both from git and passes them to the container correctly, and it does not change line ends. A commit with a file name that Windows does not allow (such as `a:b`) cannot be tested, and such a name among kept files gives a warning.
- On Windows the script of a step cannot be longer than about 32,000 characters, the limit of its command line.
- Short Docker commands get 60 seconds, creating a container gets 5 minutes. On a Mac whose memory and CPU are full, Docker can be slower, and the commit then ends as `error`. The next `watch`, `run` or `clean` removes a container that was created late.
- The network is off, so tests that download dependencies do not work. You can prepare an image that contains them, put them into the repository (as with `cargo vendor`), define a `cache` in the local settings, or write `network = "bridge"`.
- Without `disk_mb` the use of the disk is not limited, and a test can fill the disk of Docker. With it, the use is measured once a second, so a step that writes fast can exceed the limit for a moment. The tested files count, volumes defined by the image do not. Docker's own option `--storage-opt size` is not used, because the Docker 29 that was tried ignored it without an error.
- If an `always` or `failure` step runs after a step that timed out, the process of the timed out step may go on in the background until the container is removed.
- `changed` compares the commit only with its first parent. Changes in commits skipped by `--latest-only` do not count.
- Symbolic links and special files are left out of kept files. The `artifacts_mb` limit applies to the size of the tar archive that carries the files.
- `stats` counts steps of the same name together, even if their script changed. Runs from before this feature are not in the statistics.
- A commit whose result was deleted by `keep` or `prune` looks untested, and `rerun` cannot find it.
- When several jobs run at the same time, the lines of `--follow` are mixed. The logs are not.
- The live screen does not scroll, and lines that do not fit are not visible. It shows only the results of that session.
- The templates of `init` are a starting point. Each of the four languages was tried once with a small project without dependencies in its real image.
- The isolation of Docker is not as strong as that of a virtual machine. It should not be relied on alone for hostile code.
- Steps run in the container as root without privileges. Tools that need privileges, such as `apt-get`, or that refuse to run as root may cause trouble.
- The image must contain `sh` and `sleep`. The container has no `.git` directory and no submodules.
- The cache is read-only. Tools that want to write to their own cache may fail. Because root in the container has no privileges, files that only their owner can read may be unreadable on Linux. With OrbStack they could be read. No particular package manager was tried.
- If the notify command starts a process in the background (`&`), the time limit does not cover it.
- If the retries do not help either, the commit stays `error` and the next one follows. `touchstone-ci run <commit>` tries it again. `run` and `rerun` do not retry by themselves.
- Only one `watch`, `run` or `rerun` can run in a repository at a time. The parallel work happens inside them.
- If the history of git is rewritten and `git gc` deletes the last commit seen, the commits in between cannot be found. A warning is given and only the tip of the branch is tested. A commit deleted while it waits is skipped with a warning too.
- The commits of a branch that is merged into the watched one are tested one by one as well.
- `watch` stops when the terminal closes, even if it was started with `nohup`. A tool such as `tmux` keeps it running.
- Without `keep`, old results are not deleted by themselves.
- `log` and `list` show control characters that could upset the terminal as `�`, so colours appear only with `log --color`. The raw log is in the file.
