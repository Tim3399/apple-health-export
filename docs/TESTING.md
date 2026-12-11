# Tests

```sh
cargo test -p export-core --all-features
```

All test data is synthetic (`src/testdata.rs`, `tests/dashboard_contract.rs`). Real health data never goes into the repo.

## What is tested automatically

| Area | Tests |
|---|---|
| Dashboard contract | `tests/dashboard_contract.rs`: a batch with every type is parsed by a copy of the receiver structs of the reference server (a self-hosted dashboard); headers; a pairing code produced by the dashboard's own code is parsed correctly |
| Docs | `docs/examples/batch.json` must match the output exactly (`UPDATE_GOLDEN=1 cargo test` regenerates it) |
| Outbox | anchor and data atomic, batching, retry with the same ID, backoff, multiple destinations, removing a destination, app restart with a file DB, wrong batch ID, unknown destination |
| Encoders | CSV quoting (comma, quotes, newline), NDJSON, Influx escaping, non-finite values |
| HTTP | requests for dashboard, webhook (HMAC against a known test vector), Influx; classification of status 200/400/401/429/503 |
| Pairing code | valid and invalid codes, percent-encoding, fingerprint |
| Time | RFC 3339 incl. leap year, year end, before 1970 |
| Swift interface | `ExportEngine`: send, 503, wait, resend, acknowledge; helper functions |

CI (`rust.yml`) also checks `cargo fmt` and `clippy -D warnings`.

## What is not tested

The Swift app compiles in CI (`ios.yml`, simulator build) but has no automated tests and has not yet run on a device.

| Part | Why | How to check |
|---|---|---|
| HealthKit background delivery | not supported in the Simulator ([Apple](https://developer.apple.com/documentation/healthkit/hkhealthstore/enablebackgrounddelivery%28for:frequency:withcompletion:%29)) | TestFlight build on the iPhone, change data in Health, check the dashboard |
| Medications (iOS 26), per-object authorization | `requestPerObjectReadAuthorization` call never run | iPhone with iOS 26 |
| Local network in the background | permission must be granted in the foreground first | tap "Jetzt synchronisieren", then close the app |
| Certificate pinning | only relevant once the dashboard has HTTPS | pair with a code containing `fp`; a wrong certificate must fail |
| QR scanner (VisionKit) | camera only on a real device | scan the code from the dashboard |
| Reminders (EventKit) | permission prompt | on the iPhone |
