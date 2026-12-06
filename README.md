# Corre

A local-first mail, calendar and contacts app. The app lives in [`native/`](native/), a fork
of [MailCraft](https://github.com/UCS-Care-Group/mailcraft); see [native/CORRE.md](native/CORRE.md)
for what Corre adds and changes.

## Run

```sh
cd native
cargo run --release -p mailcraft
```

## Check

```sh
cd native
cargo run --locked -p xtask -- ci
```

CI runs these checks on Linux, macOS and Windows ([ci.yml](.github/workflows/ci.yml)).

## Signed macOS build

[macos-release.yml](.github/workflows/macos-release.yml) builds, signs and notarizes
`Corre.app` in a DMG. Push a `v*` tag, or run it from Actions → **macOS signed build**.
The DMG is attached to the run. Apple Silicon only for now.

## Upgrading from MunkiMail

The first start moves an earlier MunkiMail install's settings, mailbox and remembered
passwords into place. Details in [native/CORRE.md](native/CORRE.md).
