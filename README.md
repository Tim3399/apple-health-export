# apple-health-export

Eigene iOS-App, die Apple-Health-Daten und Erinnerungen automatisch an Ziele schickt, die du selbst betreibst, vor allem an das eigene Life-Dashboard im Heimnetz. Sie ersetzt Health Auto Export, damit du genau weißt, was mit den Daten passiert. Es gibt keine Cloud-Ziele und keine Analytics.

Plan und Entscheidungen: [docs/PLAN.md](docs/PLAN.md) · Datenformat: [docs/WIRE-FORMAT.md](docs/WIRE-FORMAT.md) · Tests: [docs/TESTING.md](docs/TESTING.md)

## Was die App kann

| Ziel | Format | Status |
|---|---|---|
| Life-Dashboard (LAN) | JSON-Batch per `POST`, Bearer-Token, Kopplung per QR-Code | fertig (Core getestet, App ungetestet) |
| Datei | CSV oder NDJSON über das Teilen-Menü | fertig (Core getestet, App ungetestet) |
| Webhook (beliebige URL) | gleiches JSON, `X-Signature` = HMAC-SHA256 | im Core, noch ohne UI |
| InfluxDB v2 | Line Protocol | im Core, noch ohne UI |

Exportierte Daten: Gewicht, Körperfett, Schritte, Puls, Ruhepuls, HRV, aktive Energie, Blutdruck (systolisch/diastolisch), Schlaf, Workouts, Stimmung (`stateOfMind`, ab iOS 18), Medikamenten-Einnahmen (`medicationDoseEvent`, ab iOS 26) und Erinnerungen.

## Aufbau

Rust überall, wo es geht. Swift nur dort, wo Apple keine Alternative bietet.

```
HealthKit / EventKit ──(Swift)──► export-core (Rust) ──► HttpRequest ──(Swift URLSession)──► Dashboard
                                   │ Outbox in SQLite                ◄── HTTP-Status ──┘
                                   │ Anchor + Daten atomar
                                   └ Encoder: JSON, NDJSON, CSV, Influx
```

| Pfad | Sprache | Inhalt |
|---|---|---|
| `crates/export-core` | Rust | Datenmodell, Outbox (SQLite: Anchor und Änderungen in einer Transaktion, eigener Cursor pro Ziel, Backoff), Encoder, Kopplungscode, HTTP-Requests bauen und Antworten bewerten (sans-IO), HMAC. |
| `crates/export-core/tests` | Rust | Vertragstest gegen den Empfänger des Dashboards, Golden File für die Doku. |
| `uniffi-bindgen` | Rust | Erzeugt die Swift-Bindings (UniFFI 0.33). |
| `ios/HealthExport` | Swift | HealthKit (Anchored- und Observer-Queries, Background Delivery), EventKit, Keychain, URLSession mit Zertifikats-Pinning, QR-Scanner, SwiftUI. |
| `scripts/build-xcframework.sh` | Bash | Rust für iOS bauen, Bindings erzeugen, XCFramework packen (nur macOS). |
| `.github/workflows` | YAML | `rust.yml`: fmt, clippy, Tests unter Linux. `ios.yml`: Build auf `macos-26`, Upload zu TestFlight manuell oder monatlich. |

### So läuft ein Sync

1. HealthKit weckt die App, wenn sich Daten ändern (Observer-Query + Background Delivery). Manche Typen höchstens stündlich, z. B. Schritte ([Apple](https://developer.apple.com/documentation/healthkit/hkhealthstore/enablebackgrounddelivery%28for:frequency:withcompletion:%29)).
2. Pro Typ liefert eine Anchored-Query neue und gelöschte Samples seit dem letzten Anchor ([Apple](https://developer.apple.com/documentation/healthkit/hkanchoredobjectquery)).
3. Rust schreibt Änderungen und neuen Anchor in einer Transaktion in die Outbox. Ein Absturz kann also keine Daten verlieren.
4. Rust baut den Batch, Swift sendet ihn, Rust bewertet die Antwort: 2xx bestätigt, 503/5xx/429/Netzfehler wiederholen (30 s, verdoppelt, höchstens 6 h), 401/403 heißt neu koppeln.
5. Wiederholungen schicken denselben Batch mit derselben `batch_id`. Der Empfänger ersetzt Samples über die HealthKit-UUID, also entstehen keine Duplikate.

Ist das iPhone gesperrt, kann HealthKit nicht gelesen werden ([Apple](https://developer.apple.com/documentation/healthkit/hkerror/code/errordatabaseinaccessible)). Der Sync holt das beim nächsten Wecken nach.

## Mit dem Dashboard koppeln

1. Im Dashboard die Gesundheit-App öffnen, „iPhone koppeln“ (Dashboard dafür über die LAN-Adresse öffnen, nicht `localhost`).
2. In der App „QR-Code scannen“ oder den Code `ahexport://pair?url=…&token=…&name=…` einfügen.
3. Beim ersten Senden fragt iOS nach dem Zugriff aufs lokale Netzwerk. Diese Frage kommt nur im Vordergrund; im Hintergrund blockiert iOS sonst still ([TN3179](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy)). Deshalb einmal „Jetzt synchronisieren“ drücken.

Medikamente gibst du in iOS pro Medikament frei. Danach sind die Einnahmen ohne weitere Abfrage lesbar ([WWDC25, Session 321](https://developer.apple.com/wwdc25/321/)).

## Datenschutz

- Daten gehen nur an Ziele, die du selbst koppelst oder einträgst. Es gibt keine Cloud-Ziele, kein Tracking und keine Drittanbieter-SDKs.
- Tokens und Schlüssel liegen nur im iOS-Schlüsselbund (`AfterFirstUnlockThisDeviceOnly`), nie in der Outbox, im Repo oder in Logs.
- Die Outbox liegt im App-Container mit Dateischutz `completeUntilFirstUserAuthentication` und enthält nur, was noch nicht bei allen Zielen angekommen ist.
- Die Verbindung zum Dashboard ist **noch unverschlüsselt** (http im WLAN), bis das Dashboard HTTPS anbietet. Der Core unterstützt Zertifikats-Pinning schon (`fp` im Kopplungscode).
- Tests verwenden ausschließlich synthetische Daten.

## Bauen

```sh
cargo test -p export-core --all-features    # Linux, Windows oder macOS
scripts/build-xcframework.sh                # nur macOS: Rust für iOS + Swift-Bindings
cd ios && xcodegen generate                 # Xcode-Projekt erzeugen
```

Ohne Mac baut GitHub Actions alles (`ios.yml`).

### TestFlight einrichten (einmalig)

1. Mitglied im Apple Developer Program sein.
2. In App Store Connect die App mit der Bundle-ID anlegen (Standard `io.github.tim3399.healthexport`, änderbar über die Repo-Variable `BUNDLE_ID`).
3. In App Store Connect unter Users and Access, Integrations einen API-Key erstellen (Rolle Admin).
4. Im GitHub-Repo eintragen: Variable `DEVELOPMENT_TEAM`, Secrets `ASC_KEY_ID`, `ASC_ISSUER_ID`, `ASC_KEY_P8`.
5. Actions, ios, „Run workflow“. TestFlight-Builds laufen nach 90 Tagen ab, daher baut der Workflow monatlich neu.

## Lizenz

MIT
