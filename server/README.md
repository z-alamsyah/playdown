# playdown-server

The helper Playdown installs on a remote machine for remote workspaces. It
keeps terminal sessions running when the SSH link drops and replays their
recent output on reconnect, and serves the explorer's files and uploads. Protocol: [`SERVER_PROTOCOL.md`](../SERVER_PROTOCOL.md).

One static binary (about 800 KB on Linux arm64), no runtime dependencies,
no network listener, no telemetry. Playdown places it at
`~/.playdown/bin/playdown-server` on the server (state in
`~/.playdown/server/<host>`); `rm -rf ~/.playdown` removes it all.

```bash
playdown-server connect   # what Playdown runs over SSH (terminals)
playdown-server fs        # the explorer's file channel, over SSH too
playdown-server recv      # one upload, over SSH
playdown-server status    # is the daemon running, which sessions
playdown-server stop      # close every session, stop the daemon
playdown-server --version
```

## Develop

```bash
cargo test                # unit + end-to-end (spawns real daemons in temp folders)
cargo build --release
# static Linux binaries, as the release workflow builds them:
cargo build --release --target x86_64-unknown-linux-musl
cargo build --release --target aarch64-unknown-linux-musl
```

From macOS, the Linux targets link with the bundled `rust-lld`:

```bash
rustup target add aarch64-unknown-linux-musl
CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld \
RUSTFLAGS="-C link-self-contained=yes" \
cargo build --release --target aarch64-unknown-linux-musl
```

`rust-lld` lives in the toolchain's `lib/rustlib/<host>/bin`; put that on
`PATH` if cargo can't find it.

To run the end-to-end tests on a Linux box without a Rust toolchain there,
build them with `cargo test --release --target <linux-target> --no-run`,
copy the `e2e-*` test binary and `playdown-server` over, and run
`TMPDIR=<scratch folder> PLAYDOWN_SERVER_BIN=<path to playdown-server> ./e2e-*`.

## Try a build with the app

Playdown downloads the helper from the GitHub release of its own version,
which a development build may not have yet, or which may predate your
changes. Point it at your own builds instead, named
`playdown-server-linux-x64` / `playdown-server-linux-arm64`:

```bash
PLAYDOWN_SERVER_BINARY_DIR=/path/to/builds pnpm tauri dev
```

`PLAYDOWN_REMOTE_HOME=/tmp/some-folder` makes the app use that folder on the
server instead of `~/.playdown`. The app's end-to-end tests use both:

```bash
cd src-tauri
PLAYDOWN_TEST_HOST=user@host PLAYDOWN_REMOTE_HOME=/tmp/pd-test \
PLAYDOWN_SERVER_BINARY_DIR=/path/to/builds \
cargo test --lib servers::tests::live -- --ignored --nocapture
# the explorer side (files, watch, uploads), same variables:
#   cargo test --lib server_fs::tests::live -- --ignored --nocapture
```

The terminal test connects, opens shells, kills the ssh link, checks the
reconnect, the replay and a tab closed while the link was down, lets a second
client take a session over and let go of it. The explorer test creates,
saves (and hits a save conflict), renames, searches and trashes files,
watches for changes, uploads a folder (20 MB) and cancels another upload
midway, and checks it all works again after a dropped link. Both check that
no ssh process is left, and finally stop the helper and delete the folder on
the server (also when an assertion fails).

The version in `Cargo.toml` follows the app's version: bump it with
`package.json`, `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json`.
