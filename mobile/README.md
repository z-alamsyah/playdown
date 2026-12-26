# Playdown Mobile (Android)

Tablet and phone app for a Playdown running on your computer: files, editor,
terminals, Claude chats, meters, and alerts when a session needs you. It talks
to the computer's `playdown-remote` companion; there is no cloud service.

## Pair
On the computer: Settings ▸ Remote ▸ **Pair a device…** ▸ **In the Playdown
app** → scan the QR (or type the address and code), check that both screens show
the same 6 digits, then choose Approve (full access) or View only on the computer.

The code stays good for the 10 minutes the pairing window is open, and several
devices can use it. Five wrong codes close the window. A computer holds up to 12
devices, browsers and apps together.

## What a device may do
Full access can edit and write files. **View only** devices read files only inside
the folders open in Playdown, offer only those folders, and cannot type, save or
change anything. The computer can switch a device between the two at any time in
Settings ▸ Remote: the app reads the computer's answer on every connect
(`hello.view_only`) and the connection is closed once so the change takes effect.
Removing a device is different: the app is told so and does not retry.

## Network
- **Tailscale** (`100.x` / `*.ts.net`): encrypted end to end by Tailscale.
- **Wi‑Fi / LAN**: plain `ws://` — anyone on the same network can read the
  traffic. The app says so when you pair over it. Use Tailscale away from home.
- The app only connects to loopback, private, link-local, CGNAT (Tailscale) and
  `.ts.net` addresses.

## Alerts
Settings ▸ **Keep connected in the background** keeps a quiet "Watching"
notification and one connection per computer, so "Needs you" / "Finished"
notifications arrive with the app closed. A Claude permission request shows the
tool and command with Allow / Deny (full-access devices only). The lock screen
shows only "A session needs you" unless you turn details on. After a phone
restart, open the app once.

## Build
```sh
export ANDROID_HOME=... NDK_HOME=... JAVA_HOME=...   # JDK 17
scripts/build-apk.sh   # signs with ~/.playdown-signing/playdown-release.jks (password in `pass`)
```
Another key: `KEYSTORE=... KS_PASS=...`; `NO_RELEASE_KEY=1` signs with the debug key
(testing only). Back up the release keystore: without it an installed app cannot
be updated. App id: `com.zico.playdown.mobile`.
CI: `.github/workflows/android.yml` builds on every change to the app; a
`mobile-vX.Y.Z` tag signs the APK and publishes it as a pre-release. Secrets:
`ANDROID_KEYSTORE_BASE64` (`base64 -i playdown-release.jks`) and
`ANDROID_KEYSTORE_PASSWORD`. Only the signing job sees them.
Tests: `cargo test --lib` in `src-tauri`; the UI lives in `../src/tablet` and
`../src/remote` (`pnpm build:tablet`).
