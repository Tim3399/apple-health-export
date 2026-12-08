# apple-health-export

Eigene iOS-App, die Apple-Health-Daten (und Erinnerungen) automatisch exportiert, ohne Cloud. Ersetzt Health Auto Export. Plan: [docs/PLAN.md](docs/PLAN.md).

## Aufbau

| Pfad | Inhalt |
|---|---|
| `crates/export-core` | Rust: Datenmodell, Outbox (SQLite, Anchor + Daten atomar), Encoder (JSON, NDJSON, CSV, InfluxDB Line Protocol), Pairing-Code, HTTP-Requests bauen/bewerten (sans-IO), HMAC. Tests nur mit synthetischen Daten. |
| `uniffi-bindgen` | Erzeugt die Swift-Bindings (UniFFI 0.33). |
| `ios/` | SwiftUI-Hülle: HealthKit (Anchored + Observer Queries, Background Delivery), EventKit, Keychain, URLSession mit Zertifikats-Pinning. Xcode-Projekt per XcodeGen aus `project.yml`. |
| `scripts/build-xcframework.sh` | Rust für iOS bauen + XCFramework (nur macOS). |
| `.github/workflows` | `rust.yml` testet unter Linux, `ios.yml` baut unter macOS und lädt manuell/monatlich zu TestFlight hoch. |

## Exportziele

- **Life-Dashboard** (LAN): `POST` JSON-Batch, `Authorization: Bearer`, `Idempotency-Key: <batch_id>`, Zertifikat per SHA-256 gepinnt. Kopplung über Code `ahexport://pair?url=…&token=…&fp=…&name=…`.
- **Datei**: CSV oder NDJSON über das Teilen-Menü.
- Vorbereitet im Core: generischer Webhook (`X-Signature: sha256=HMAC(secret, "<ts>.<body>")`), InfluxDB v2.

## TestFlight einrichten

Wie bei scale-health-sync: Repo-Variable `DEVELOPMENT_TEAM`, optional `BUNDLE_ID` (Standard `io.github.tim3399.healthexport`), Secrets `ASC_KEY_ID`, `ASC_ISSUER_ID`, `ASC_KEY_P8`. Dann Actions, ios, „Run workflow“.

## Lokal testen

```sh
cargo test -p export-core
```

## Lizenz

MIT
