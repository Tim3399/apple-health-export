# apple-health-export

> ## Your Apple Health data, sent only where you decide.

[![rust](https://github.com/Tim3399/apple-health-export/actions/workflows/rust.yml/badge.svg)](https://github.com/Tim3399/apple-health-export/actions/workflows/rust.yml)
[![ios](https://github.com/Tim3399/apple-health-export/actions/workflows/ios.yml/badge.svg)](https://github.com/Tim3399/apple-health-export/actions/workflows/ios.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-555)](LICENSE)

[What it does](#what-it-does) · [Getting started](#getting-started) · [Your data](#your-data) · [Further reading](#further-reading)

## What it does

apple-health-export is an iPhone app that keeps a copy of your Apple Health data on a server you run yourself. When new data arrives in Health (a workout, a night of sleep, a weight measurement, a logged medication), the app picks it up in the background and sends it to your own endpoint, usually a self-hosted dashboard on your home network. It can also write the same data to CSV or NDJSON files on demand.

There is no account, no cloud service in between and no analytics. The app talks only to the destinations you pair it with.

### What it exports

| Area | Data |
|---|---|
| Body | body mass, body fat |
| Activity | steps, active energy, workouts (type, duration, energy) |
| Heart | heart rate, resting heart rate, heart rate variability, blood pressure |
| Sleep | sleep stages |
| Mind | State of Mind: valence and labels (iOS 18+) |
| Medications | logged doses with medication name and status (iOS 26+) |
| Reminders | title, list, due date, completion |

### Where it sends data

| Destination | Format |
|---|---|
| Your own server, paired via QR code | JSON over HTTP(S), bearer token |
| File, via the share sheet | CSV or NDJSON |
| Any webhook *(core only, no UI yet)* | the same JSON, signed with HMAC-SHA256 |
| InfluxDB v2 *(core only, no UI yet)* | line protocol |

### What makes it reliable

- **Incremental.** Only new, changed and deleted records are sent, never the whole history again.
- **Nothing gets lost.** Changes wait in a local queue until the server confirms them. If the server is offline or the phone is away from home, the app retries later.
- **No duplicates.** Every record carries its HealthKit ID, so the server simply replaces what it already has.
- **Deletions follow.** Delete a record in Health and it disappears on the server too.

## Getting started

The app is not on the App Store. You build it yourself through GitHub Actions and install it via TestFlight; a Mac is not required. See [Development](docs/DEVELOPMENT.md#testflight) for the one-time setup.

1. Install the app from TestFlight and allow access to Health (and Reminders, if you want them).
2. On your server, open the pairing page. It shows a QR code containing `ahexport://pair?url=…&token=…`.
3. In the app, tap **QR-Code scannen** and scan it.
4. Tap **Jetzt synchronisieren** once while the app is open. iOS asks for local network access only in the foreground; after that, syncing runs in the background.

Medications are shared one by one in the iOS permission sheet. Doses of a shared medication are then readable without a further prompt.

Your server needs to accept the [wire format](docs/WIRE-FORMAT.md): a `POST` with a JSON batch, answered with `200`.

## Your data

- Data goes only to destinations you pair or enter. There are no cloud destinations, no tracking and no third-party SDKs.
- Tokens and keys are stored in the iOS Keychain only, never in the app's database, the repository or logs.
- The local queue holds only what has not yet reached every destination and is protected by iOS file protection.
- Pairing over plain `http://` sends data unencrypted across your network. Use `https://` with a certificate fingerprint in the pairing code (`fp=`) to have the app pin your server's certificate.
- The repository's tests use synthetic data only.

## Status

In active development. The Rust core is covered by tests and the iOS app builds in CI, but the app has not yet been run on an iPhone. Background delivery, medications and the QR scanner can only be checked on a real device; [TESTING.md](docs/TESTING.md) lists what is and isn't verified.

## Further reading

- [Wire format](docs/WIRE-FORMAT.md): request, batch, every data type, responses, pairing code, webhook signature
- [Architecture](docs/ARCHITECTURE.md): Rust core and Swift shell, how a sync works, background delivery
- [Development](docs/DEVELOPMENT.md): building, CI, TestFlight setup
- [Testing](docs/TESTING.md): what is tested automatically and what needs a device

## License

[MIT](LICENSE)
