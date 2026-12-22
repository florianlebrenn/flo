# flo

A small command-line client for the public API of [florianlebrenn.fr](https://florianlebrenn.fr), Florian LE BRENN's portfolio. It reads public data only: no account, no token, no telemetry.

```console
$ flo cv summary
Consultant ingénieur IA — Go / TypeScript / React
=================================================
Experience:   10+ years
...
```

## Install

With [Homebrew](https://brew.sh) (macOS and Linux):

```sh
brew install florianlebrenn/tap/flo
```

macOS and Linux, without Homebrew:

```sh
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/florianlebrenn/flo/releases/latest/download/flo-installer.sh | sh
```

Windows (PowerShell):

```powershell
powershell -ExecutionPolicy Bypass -c "irm https://github.com/florianlebrenn/flo/releases/latest/download/flo-installer.ps1 | iex"
```

The script needs `curl` (or `wget`), `tar` and `xz`. It installs `flo` in `~/.cargo/bin`; set `FLO_INSTALL_DIR` to choose another folder.

Or download an archive for your platform from [the releases](https://github.com/florianlebrenn/flo/releases) and put `flo` on your `PATH`. Builds exist for macOS (Apple Silicon and Intel), Linux (x86-64 and ARM64, static: any distribution, Alpine included) and Windows (x86-64, also runs on Windows on ARM).

From source, with Rust 1.85 or later: `cargo install --locked --git https://github.com/florianlebrenn/flo`.

### Check a download

Each release lists SHA-256 checksums, and each archive has a build attestation from GitHub Actions. With the [GitHub CLI](https://cli.github.com):

```sh
gh attestation verify flo-aarch64-apple-darwin.tar.xz --repo florianlebrenn/flo \
  --signer-workflow florianlebrenn/flo/.github/workflows/release.yml \
  --source-ref refs/tags/v0.1.1
```

## Usage

| Command | Output |
|---|---|
| `flo cv summary` | The public CV summary, as text |
| `flo cv summary --json` | The same, as the API's JSON, unchanged |
| `flo --help` | All commands and options |

`--base-url` (or `FLO_BASE_URL`) points `flo` at another server. It must use `https://` (redirects too), except `http://` to `localhost`, `127.0.0.1` or `[::1]`, and it can't contain a user name, a query or a fragment.

Exit status: `0` success, `1` the API couldn't be reached or answered with an error, `2` bad invocation, `3` an answer this version can't read.

Text from the server is made inert before it reaches your terminal: control characters and bidirectional overrides show as `�`. With `--json`, a body that contains them raw is refused (status `3`).

## For AI agents

[`skills/flo/SKILL.md`](skills/flo/SKILL.md) teaches an agent when and how to use `flo`. It follows the Agent Skills format: copy the `skills/flo` folder into your tool's skills folder, for example `~/.claude/skills/` for Claude Code.

## Development

```sh
cargo test                                    # unit tests, no network
cargo clippy --all-targets -- -D warnings
cargo run -- cv summary                       # against the live API
FLO_BASE_URL=http://localhost:8000 cargo run -- cv summary   # against a local API
```

`src/summary.rs` parses and renders the response and has no I/O. `src/api.rs` does the HTTP. `tests/fixtures/cv_summary.json` is a copy of a real response.

Releases are built by [dist](https://github.com/axodotdev/cargo-dist): bump the version in `Cargo.toml`, merge, then push a tag such as `v0.1.1`. The *Install check* workflow then installs the release with the commands above on macOS, Linux (Ubuntu, Ubuntu 20.04, Alpine, Rocky Linux 8) and Windows, and runs it.

## License

Copyright 2026 Florian LE BRENN. Licensed under the [Apache License 2.0](LICENSE).

If you redistribute this code or a work based on it, keep the [NOTICE](NOTICE) file's attribution, as section 4 of the license requires.
