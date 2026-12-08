# apple-health-export

An iOS app that automatically sends Apple Health data and Reminders to destinations you run yourself, above all a self-hosted life dashboard on the home network. It replaces Health Auto Export so you know exactly what happens to your data. No cloud destinations, no analytics.

Plan and decisions: [docs/PLAN.md](docs/PLAN.md) · Data format: [docs/WIRE-FORMAT.md](docs/WIRE-FORMAT.md) · Tests: [docs/TESTING.md](docs/TESTING.md)

## Features

| Destination | Format | Status |
|---|---|---|
| Life dashboard (LAN) | JSON batch via `POST`, bearer token, pairing via QR code | done (core tested, app untested) |
| File | CSV or NDJSON via the share sheet | done (core tested, app untested) |
| Webhook (any URL) | same JSON, `X-Signature` = HMAC-SHA256 | in the core, no UI yet |
| InfluxDB v2 | line protocol | in the core, no UI yet |

Exported data: body mass, body fat, steps, heart rate, resting heart rate, HRV, active energy, blood pressure (systolic/diastolic), sleep, workouts, State of Mind (`stateOfMind`, iOS 18+), medication doses (`medicationDoseEvent`, iOS 26+) and Reminders.

## Architecture

Rust wherever possible. Swift only where Apple offers no alternative.

```
HealthKit / EventKit ──(Swift)──► export-core (Rust) ──► HttpRequest ──(Swift URLSession)──► dashboard
                                   │ SQLite outbox                   ◄── HTTP status ──┘
                                   │ anchor + data in one transaction
                                   └ encoders: JSON, NDJSON, CSV, Influx
```

| Path | Language | Contents |
|---|---|---|
| `crates/export-core` | Rust | Data model, outbox (SQLite: anchor and changes in one transaction, cursor per destination, backoff), encoders, pairing code, building HTTP requests and classifying responses (sans-IO), HMAC. |
| `crates/export-core/tests` | Rust | Contract test against the dashboard's receiver, golden file for the docs. |
| `uniffi-bindgen` | Rust | Generates the Swift bindings (UniFFI 0.33). |
| `ios/HealthExport` | Swift | HealthKit (anchored and observer queries, background delivery), EventKit, Keychain, URLSession with certificate pinning, QR scanner, SwiftUI. |
| `scripts/build-xcframework.sh` | Bash | Builds Rust for iOS, generates bindings, packs the XCFramework (macOS only). |
| `.github/workflows` | YAML | `rust.yml`: fmt, clippy, tests on Linux. `ios.yml`: build on `macos-26`, TestFlight upload on demand or monthly. |

### How a sync works

1. HealthKit wakes the app when data changes (observer query + background delivery). Some types at most hourly, e.g. steps ([Apple](https://developer.apple.com/documentation/healthkit/hkhealthstore/enablebackgrounddelivery%28for:frequency:withcompletion:%29)).
2. Per type, an anchored query returns new and deleted samples since the last anchor ([Apple](https://developer.apple.com/documentation/healthkit/hkanchoredobjectquery)).
3. Rust writes the changes and the new anchor to the outbox in one transaction, so a crash cannot lose data.
4. Rust builds the batch, Swift sends it, Rust classifies the response: 2xx acknowledges; 503/5xx/429/network error retries (30 s, doubling, at most 6 h); 401/403 means re-pair.
5. Retries send the same batch with the same `batch_id`. The receiver upserts samples by HealthKit UUID, so there are no duplicates.

While the iPhone is locked, HealthKit cannot be read ([Apple](https://developer.apple.com/documentation/healthkit/hkerror/code/errordatabaseinaccessible)). The next wake catches up.

## Pairing with the dashboard

1. In the dashboard, open the Health app and choose "iPhone koppeln" (open the dashboard via its LAN address for this, not `localhost`).
2. In the app, tap "QR-Code scannen" or paste the code `ahexport://pair?url=…&token=…&name=…`.
3. On the first send, iOS asks for local network access. This prompt only appears in the foreground; in the background iOS silently blocks instead ([TN3179](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy)). So tap "Jetzt synchronisieren" once.

Medications are shared per medication in iOS. After that, their doses can be read without a further prompt ([WWDC25, session 321](https://developer.apple.com/wwdc25/321/)).

## Privacy

- Data only goes to destinations you pair or enter yourself. No cloud destinations, no tracking, no third-party SDKs.
- Tokens and keys live only in the iOS Keychain (`AfterFirstUnlockThisDeviceOnly`), never in the outbox, the repo or logs.
- The outbox lives in the app container with file protection `completeUntilFirstUserAuthentication` and only holds what has not yet reached every destination.
- The connection to the dashboard is **not encrypted yet** (http on the LAN) until the dashboard offers HTTPS. The core already supports certificate pinning (`fp` in the pairing code).
- Tests use synthetic data only.

## Building

```sh
cargo test -p export-core --all-features    # Linux, Windows or macOS
scripts/build-xcframework.sh                # macOS only: Rust for iOS + Swift bindings
cd ios && xcodegen generate                 # generate the Xcode project
```

Without a Mac, GitHub Actions builds everything (`ios.yml`).

### TestFlight setup (once)

1. Join the Apple Developer Program.
2. In App Store Connect, create the app with the bundle ID (default `io.github.tim3399.healthexport`, override with the repo variable `BUNDLE_ID`).
3. In App Store Connect under Users and Access, Integrations, create an API key (role Admin).
4. In the GitHub repo, set the variable `DEVELOPMENT_TEAM` and the secrets `ASC_KEY_ID`, `ASC_ISSUER_ID`, `ASC_KEY_P8`.
5. Actions, ios, "Run workflow". TestFlight builds expire after 90 days, so the workflow rebuilds monthly.

## License

MIT
