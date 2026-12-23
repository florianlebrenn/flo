<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/flo-cli-dark.svg">
    <img src="assets/flo-cli-light.svg" alt="flo" width="320">
  </picture>
</p>

# flo

A small command-line client for the public API of [florianlebrenn.fr](https://florianlebrenn.fr), Florian LE BRENN's portfolio. It reads public data only: no account, no token, no telemetry.

```console
$ flo cv summary
Consultant ingénieur IA — Go / TypeScript / React
=================================================
Experience:   15+ years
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
  --source-ref refs/tags/<tag>
```

Replace `<tag>` with the release you downloaded, such as `v0.2.2`. Keep both `--signer-workflow` and `--source-ref`: without them, the check would also accept an attestation made by another workflow or from another branch.

## Usage

| Command | Output |
|---|---|
| `flo cv summary` | The public CV summary, as text |
| `flo cv summary --json` | The same, as the API's JSON, unchanged |
| `flo cv full` | The full CV (needs a token), as text; `--json` for the API's JSON |
| `flo cv experience`, `flo cv skills`, `flo cv projects` | One part of the full CV (needs a token) |
| `flo login` | Store your token in the system keyring, after checking it works |
| `flo status` | Is a token set, and does the API accept it? (never shows the token) |
| `flo logout [--revoke]` | Remove the stored token; `--revoke` also cancels it on the server |
| `flo token renew --email you@example.com` | Token expired or lost: get a new link by e-mail, without filling the form again |
| `flo --help` | All commands and options |

`--base-url` (or `FLO_BASE_URL`) points `flo` at another server. It must use `https://` (redirects too), except `http://` to `localhost`, `127.0.0.1` or `[::1]`, and it can't contain a user name, a query or a fragment.

Exit status: `0` success, `1` the API couldn't be reached or answered with an error, `2` bad invocation, `3` an answer this version can't read, `4` a token is needed and missing, or the API refused it.

Text from the server is made inert before it reaches your terminal: control characters and bidirectional overrides show as `�`. With `--json`, a body that contains them raw is refused (status `3`).

## Token

The public summary needs nothing. The full CV needs a personal token, valid 30 days: [ask for one here](https://florianlebrenn.fr/token.html?src=flo&utm_campaign=flo-cli&utm_term=readme), open the link you receive by e-mail, then "Afficher mon token".

```sh
flo login                       # paste the token at the hidden prompt
flo status
flo cv full
```

Token expired or lost? `flo token renew --email you@example.com` sends a new link to that address if it already completed a request (at most one e-mail every 15 minutes, 3 a day), then `flo login` again.

`flo login` stores the token in the system keyring: Keychain on macOS, Credential Manager on Windows. The token is tied to the site it was checked against, and never sent to another `--base-url`. On macOS, after an update of `flo`, the system may ask once to let it read its keychain item: choose "Always Allow".

On Linux, and in CI, set `FLO_TOKEN` instead: `flo` has no Linux keyring support yet, because every Rust client for it currently depends on unmaintained crates. It takes precedence over the keyring, and is only sent to `https://florianlebrenn.fr` or localhost. To keep it in a password manager:

```sh
FLO_TOKEN="$(op read 'op://Private/flo/token')" flo cv full          # 1Password
FLO_TOKEN="$(keepassxc-cli show -sa password db.kdbx flo)" flo cv full   # KeePassXC
```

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
