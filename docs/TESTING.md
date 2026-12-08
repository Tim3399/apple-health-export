# Tests

```sh
cargo test -p export-core --all-features
```

Alle Testdaten sind synthetisch (`src/testdata.rs`, `tests/dashboard_contract.rs`). Echte Health-Daten gehören nie ins Repo.

## Was automatisch getestet wird

| Bereich | Tests |
|---|---|
| Vertrag mit dem Dashboard | `tests/dashboard_contract.rs`: Batch mit allen Typen wird mit einer Kopie der Empfangs-Structs aus life-dashboard `server/src/health.rs` (Commit 0c43568) gelesen; Header; Kopplungscode, erzeugt mit dem Code des Dashboards, wird korrekt gelesen |
| Doku | `docs/examples/batch.json` muss exakt der Ausgabe entsprechen (`UPDATE_GOLDEN=1 cargo test` erneuert die Datei) |
| Outbox | Anchor und Daten atomar, Batches, Wiederholung mit gleicher ID, Backoff, mehrere Ziele, Ziel entfernen, Neustart der App mit Datei-DB, falsche Batch-ID, unbekanntes Ziel |
| Encoder | CSV-Quoting (Komma, Anführungszeichen, Zeilenumbruch), NDJSON, Influx-Escaping, nicht-endliche Werte |
| HTTP | Request für Dashboard, Webhook (HMAC gegen bekannten Testvektor), Influx; Einordnung der Status 200/400/401/429/503 |
| Kopplungscode | gültige und ungültige Codes, Prozent-Kodierung, Fingerprint |
| Zeit | RFC 3339 inkl. Schaltjahr, Jahreswechsel, vor 1970 |
| Swift-Schnittstelle | `ExportEngine`: Senden, 503, Warten, erneutes Senden, Bestätigen; Hilfsfunktionen |

CI (`rust.yml`) prüft zusätzlich `cargo fmt` und `clippy -D warnings`.

## Was nicht getestet ist

Ohne Mac und iPhone ist der Swift-Teil ungetestet. Er wurde nie kompiliert; der erste Lauf von `ios.yml` zeigt Compilerfehler.

| Teil | Risiko | Wie prüfen |
|---|---|---|
| Swift kompiliert | API-Namen aus der Doku übernommen, nicht gebaut | `ios.yml` auf `macos-26` |
| HealthKit-Background-Delivery | geht nicht im Simulator ([Apple](https://developer.apple.com/documentation/healthkit/hkhealthstore/enablebackgrounddelivery%28for:frequency:withcompletion:%29)) | TestFlight-Build auf dem iPhone, Daten in Health ändern, Dashboard prüfen |
| Medikamente (iOS 26), Per-Object-Freigabe | Aufruf `requestPerObjectReadAuthorization` nicht ausprobiert | iPhone mit iOS 26 |
| Lokales Netzwerk im Hintergrund | Freigabe muss vorher im Vordergrund erteilt sein | erst „Jetzt synchronisieren“, dann App schließen |
| Zertifikats-Pinning | erst relevant, wenn das Dashboard HTTPS hat | Code mit `fp` koppeln, falsches Zertifikat muss scheitern |
| QR-Scanner (VisionKit) | Kamera nur auf echtem Gerät | Code aus dem Dashboard scannen |
| Erinnerungen (EventKit) | Berechtigungsdialog | auf dem iPhone |
