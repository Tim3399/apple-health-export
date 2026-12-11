# Development

## Building

```sh
cargo test -p export-core --all-features    # Linux, Windows or macOS
scripts/build-xcframework.sh                # macOS only: Rust for iOS + Swift bindings
cd ios && xcodegen generate                 # generate the Xcode project
```

The iOS app needs the iOS 26 SDK (Xcode 26) because of the Medications API.

## CI

| Workflow | Runs on | Does |
|---|---|---|
| `rust.yml` | `ubuntu-latest` | `cargo fmt --check`, `clippy -D warnings` on all targets, tests with all features |
| `ios.yml` | `macos-26` | builds the XCFramework, generates the Xcode project, builds for the simulator; archives and uploads to TestFlight on manual runs and monthly |

The repository uses the SHA-256 object format, so it needs `actions/checkout` v6.0.3 or later.

## TestFlight

One-time setup:

1. Join the Apple Developer Program.
2. In App Store Connect, create the app with the bundle ID (default `io.github.tim3399.healthexport`; override with the repository variable `BUNDLE_ID`).
3. In App Store Connect under Users and Access, Integrations, create an API key with the Admin role.
4. In the GitHub repository, set the variable `DEVELOPMENT_TEAM` and the secrets `ASC_KEY_ID`, `ASC_ISSUER_ID` and `ASC_KEY_P8` (contents of the `.p8` file).
5. Run Actions, ios, "Run workflow". TestFlight builds expire after 90 days, so the workflow also rebuilds on the 1st of every month.

## Adding a data type

1. Add the HealthKit type and its unit to `ios/HealthExport/HealthTypes.swift`, or handle a new sample class in `MindAndMeds.swift`.
2. Document `type`, `value`/`unit` and `meta` in [WIRE-FORMAT.md](WIRE-FORMAT.md).
3. Add a synthetic sample to `all_kinds()` in `crates/export-core/tests/dashboard_contract.rs` and regenerate the example with `UPDATE_GOLDEN=1 cargo test`.
