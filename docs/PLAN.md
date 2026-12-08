# apple-health-export – plan v0.1 (2026-12-07)

Own iOS app, replaces Health Auto Export. Separate from scale-health-sync (shares only the setup: Rust core via UniFFI + Swift, GitHub Actions macOS build, TestFlight).

## 1. Destinations

| # | Destination | Format | Phase |
|---|------|--------|-------|
| 1 | **Life dashboard push** (Rust server, LAN) | JSON batches via POST | MVP |
| 2 | **Local file export** (Files app/AirDrop, manual + Shortcuts) | NDJSON, CSV | MVP |
| 3 | Generic webhook (any URL) | same JSON, optional HMAC signature | 2 |
| 4 | MQTT (e.g. Home Assistant) | JSON per topic `health/<type>` | 2 |
| 5 | InfluxDB | line protocol over HTTP | 2 |
| – | iCloud/Google Drive/Dropbox/email | – | **no** (cloud, contradicts "data stays local") |

For comparison: Health Auto Export offers CSV, JSON, Markdown, FIT, GPX; destinations iCloud Drive, Google Drive, Dropbox, REST API, Home Assistant, MQTT, Calendar, email ([App Store](https://apps.apple.com/app/id1115567069)).

Additionally (per the dashboard plan): export Reminders via EventKit.

## 2. Data format (one schema for all destinations)

See [WIRE-FORMAT.md](WIRE-FORMAT.md).

- HealthKit UUID = primary key → the server upserts idempotently, duplicates don't matter.
- **Language: Rust wherever possible.** Rust core: schema, serialization (JSON/NDJSON/CSV/line protocol), outbox (SQLite), retry/backoff, pairing code, building HTTP requests and classifying responses, HMAC. Swift only where Apple offers no alternative: HealthKit, EventKit, Keychain, URLSession (background, local network permission, pinning callback), UI.

## 3. Incremental sync

- Per data type, `HKAnchoredObjectQuery` returns new samples **and** deleted objects (`HKDeletedObject`) plus a new anchor ([Apple](https://developer.apple.com/documentation/healthkit/hkanchoredobjectquery)).
- New data and the new anchor are written to the local outbox in **one** SQLite transaction (Rust). Each destination has its own cursor; data is only pruned once every destination has acknowledged it. Retries send the same batch with the same `batch_id` → at-least-once, effectively exactly-once through UUID upserts.
- Initial import (backfill) in chunks via `limit`.

## 4. Background delivery

- `HKObserverQuery` + `enableBackgroundDelivery`; the entitlement `com.apple.developer.healthkit.background-delivery` is required since iOS 15 ([Apple](https://developer.apple.com/documentation/healthkit/hkhealthstore/enablebackgrounddelivery%28for:frequency:withcompletion:%29)).
- Register observer queries in `didFinishLaunching`; always call the completion handler, otherwise HealthKit backs off and stops after 3 misses (ibid.).
- Some types at most hourly, e.g. `stepCount` on iOS (ibid.). Correlation types (e.g. blood pressure) are not supported directly (ibid.) → observe the individual types.
- iPhone locked → reading fails (`errorDatabaseInaccessible`) ([Apple](https://developer.apple.com/documentation/healthkit/hkerror/code/errordatabaseinaccessible)) → the next wake/unlock catches up.
- Fallback `BGAppRefreshTask` [unverified, timing not guaranteed].
- Background tests only on a real device (not supported in the Simulator, ibid.).

## 5. Network and auth

- Local network permission: `NSLocalNetworkUsageDescription` required; in the background an undetermined state is **silently blocked** → trigger the prompt in the foreground during onboarding ([TN3179](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy)). Not on the home Wi-Fi → queue, send later.
- ATS does not apply to IP addresses; `http://<LAN-IP>` works technically ([Apple Developer Forums, DTS](https://developer.apple.com/forums/thread/66417)). Recommended anyway: **HTTPS with a self-signed certificate + pinning**, otherwise health data crosses the Wi-Fi in plain text.
- Pairing via QR code from the dashboard: URL + device token + certificate fingerprint. Token in the Keychain, the server stores only a hash, revocable per device.
- Webhook/MQTT: bearer token or HMAC-SHA256 header; secrets only in the Keychain, never in the repo.

## 6. Status

- Done: Rust core with 34 tests incl. a contract test against the dashboard, Swift shell with QR scanner (untested, no Mac), CI, docs (README, WIRE-FORMAT, TESTING).
- Dashboard side done (2026-12-08): `POST /api/health/ingest`, bearer, idempotency via `batch_id`; 200 ok, 400 broken batch, 401 re-pair, 503 locked (retry). Pairing for now via `http://<LAN-IP>:8088/...` without a fingerprint until HTTPS exists.

### State of Mind and medications (2026-12-08, for the dashboard)

- `stateOfMind` (HKStateOfMind, iOS 18+): `value` = valence −1…1, `meta.labels` = comma-separated, `meta.kind` = daily|momentary ([Apple](https://developer.apple.com/documentation/healthkit/hkstateofmind)).
- `medicationDoseEvent` (HKMedicationDoseEvent, iOS 26+): `value` = dose, `meta.medication` = nickname or name, `meta.status` = taken/skipped/snoozed/notInteracted/notLogged/notificationNotSent ([Apple](https://developer.apple.com/documentation/healthkit/hkmedicationdoseevent/logstatus-swift.enum)). The dashboard only counts `taken`.
- Medications are shared per medication (per-object authorization); dose events are then readable without a separate prompt ([WWDC25 321](https://developer.apple.com/wwdc25/321/)).
- The build needs the iOS 26 SDK → CI runner `macos-26` ([GitHub](https://github.blog/changelog/2026-02-26-macos-26-is-now-generally-available-for-github-hosted-runners/)).

## 7. Open

1. HTTPS on the dashboard, then pairing with `fp`.
2. MQTT destination.
3. UI for webhook and InfluxDB destinations.
