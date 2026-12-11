# Architecture

Rust wherever possible, Swift only where Apple offers no alternative (HealthKit, EventKit, Keychain, URLSession, UI).

```
HealthKit / EventKit ──(Swift)──► export-core (Rust) ──► HttpRequest ──(Swift URLSession)──► server
                                   │ SQLite outbox                   ◄── HTTP status ──┘
                                   │ anchor + data in one transaction
                                   └ encoders: JSON, NDJSON, CSV, Influx
```

| Path | Language | Contents |
|---|---|---|
| `crates/export-core` | Rust | Data model, outbox, encoders, pairing code parser, HTTP request building and response classification (sans-IO), HMAC signing. |
| `crates/export-core/tests` | Rust | Contract test against a receiver, golden file for the docs. |
| `uniffi-bindgen` | Rust | Generates the Swift bindings (UniFFI 0.33). |
| `ios/HealthExport` | Swift | HealthKit queries and background delivery, EventKit, Keychain, URLSession with certificate pinning, QR scanner, SwiftUI. |
| `scripts/build-xcframework.sh` | Bash | Builds Rust for iOS, generates bindings, packs the XCFramework (macOS only). |

## How a sync works

1. HealthKit wakes the app when data changes (observer query + background delivery). Some types are delivered at most hourly, e.g. steps ([Apple](https://developer.apple.com/documentation/healthkit/hkhealthstore/enablebackgrounddelivery%28for:frequency:withcompletion:%29)).
2. Per type, an anchored object query returns new and deleted samples since the last anchor ([Apple](https://developer.apple.com/documentation/healthkit/hkanchoredobjectquery)).
3. Rust writes the changes and the new anchor to the outbox in one SQLite transaction, so a crash cannot advance the anchor without queuing the data.
4. Rust builds a batch, Swift sends it, Rust classifies the response: 2xx acknowledges; 408/425/429/5xx and network errors retry with backoff (30 s, doubling, capped at 6 h); 401/403 asks the user to re-pair.
5. A retry sends the same batch under the same `batch_id`. Receivers upsert by HealthKit UUID, so delivery is at-least-once without duplicates.

Each destination has its own cursor in the outbox. A change is pruned once every destination has acknowledged it.

## Background and device constraints

- Background delivery needs the `com.apple.developer.healthkit.background-delivery` entitlement. Observer queries are registered in `didFinishLaunching`, and their completion handler is always called; otherwise HealthKit backs off and stops after three misses ([Apple](https://developer.apple.com/documentation/healthkit/hkhealthstore/enablebackgrounddelivery%28for:frequency:withcompletion:%29)).
- While the device is locked, HealthKit cannot be read ([Apple](https://developer.apple.com/documentation/healthkit/hkerror/code/errordatabaseinaccessible)); the next wake catches up.
- Local network access is prompted only in the foreground; in the background an undetermined permission is silently denied ([TN3179](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy)).
- Correlation types (blood pressure) are not supported for background delivery, so systolic and diastolic are observed separately.
- A `BGAppRefreshTask` retries queued batches when no HealthKit wake comes; iOS decides when it runs.
- Medications use per-object authorization: the user shares each medication, and its doses become readable ([WWDC25, session 321](https://developer.apple.com/wwdc25/321/)).
