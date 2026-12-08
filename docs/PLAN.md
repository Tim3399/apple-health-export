# apple-health-export – Plan v0.1 (2026-12-07)

Eigene iOS-App, ersetzt Health Auto Export. Getrennt von scale-health-sync (nur gleiches Setup: Rust-Core via UniFFI + Swift, GitHub Actions macOS-Build, TestFlight).

## 1. Exportziele

| # | Ziel | Format | Phase |
|---|------|--------|-------|
| 1 | **Life-Dashboard-Push** (Rust-Server, LAN 192.168.178.20) | JSON-Batches per HTTPS POST | MVP |
| 2 | **Datei-Export lokal** (Files-App/AirDrop, manuell + Kurzbefehle) | JSON (NDJSON), CSV | MVP |
| 3 | Generischer Webhook (beliebige URL) | gleiches JSON, optional HMAC-Signatur | 2 |
| 4 | MQTT (z. B. Home Assistant) | JSON pro Topic `health/<type>` | 2 |
| 5 | InfluxDB | Line Protocol über HTTP | 2 |
| – | iCloud/Google Drive/Dropbox/E-Mail | – | **nein** (Cloud, widerspricht „Daten bleiben lokal") |

Zum Vergleich: Health Auto Export bietet CSV, JSON, Markdown, FIT, GPX; Ziele iCloud Drive, Google Drive, Dropbox, REST API, Home Assistant, MQTT, Kalender, E-Mail ([App Store](https://apps.apple.com/app/id1115567069)).

Zusätzlich (laut Dashboard-Plan): Erinnerungen via EventKit mitexportieren.

## 2. Datenformat (ein Schema für alle Ziele)

```json
{ "schema": 1, "device_id": "…", "batch_id": "uuid", "sent_at": "ISO8601",
  "samples": [{ "uuid": "HK-UUID", "type": "stepCount", "start": "…", "end": "…",
                "value": 123, "unit": "count", "source": "Apple Watch", "meta": {} }],
  "deleted": [{ "uuid": "HK-UUID", "type": "stepCount" }] }
```
- HealthKit-UUID = Primärschlüssel → Server macht idempotentes Upsert, Duplikate egal.
- **Sprache: Rust wo möglich** (Tim, 2026-12-07). Rust-Core: Schema, Serialisierung (JSON/NDJSON/CSV/Line Protocol), Outbox (SQLite), Retry/Backoff, Pairing-Code, HTTP-Request bauen + Antwort bewerten, HMAC. Swift nur, wo Apple keine Alternative hat: HealthKit, EventKit, Keychain, URLSession (Hintergrund, Local-Network-Freigabe, Pinning-Callback), UI.

## 3. Inkrementeller Sync

- Pro Datentyp `HKAnchoredObjectQuery`: liefert neue Samples **und** gelöschte Objekte (`HKDeletedObject`) + neuen Anchor ([Apple](https://developer.apple.com/documentation/healthkit/hkanchoredobjectquery)).
- Neue Daten und neuer Anchor werden in **einer** SQLite-Transaktion in die lokale Outbox geschrieben (Rust). Jedes Ziel hat einen eigenen Cursor; gelöscht wird erst, wenn alle Ziele bestätigt haben. Retries senden denselben Batch mit derselben `batch_id` → at-least-once, durch UUID-Upsert effektiv exactly-once.
- Erst-Import (Backfill) in Blöcken über `limit`.

## 4. Hintergrund-Lieferung

- `HKObserverQuery` + `enableBackgroundDelivery`; Entitlement `com.apple.developer.healthkit.background-delivery` Pflicht ab iOS 15 ([Apple](https://developer.apple.com/documentation/healthkit/hkhealthstore/enablebackgrounddelivery%28for:frequency:withcompletion:%29)).
- Observer-Queries in `didFinishLaunching` registrieren; Completion-Handler immer aufrufen, sonst Backoff und nach 3 Fehlschlägen Stopp (ebd.).
- Manche Typen max. stündlich, z. B. `stepCount` auf iOS (ebd.). Correlation-Typen (z. B. Blutdruck) nicht direkt unterstützt (ebd.) → Einzeltypen beobachten.
- iPhone gesperrt → Lesen schlägt fehl (`errorDatabaseInaccessible`) ([Apple](https://developer.apple.com/documentation/healthkit/hkerror/code/errordatabaseinaccessible)) → Job bleibt offen, nächster Wake/Entsperren holt nach.
- Fallback `BGAppRefreshTask` [ungeprüft – Trainingsdaten, Timing nicht garantiert].
- Hintergrund-Tests nur auf echtem Gerät (Simulator unterstützt es nicht, ebd.).

## 5. Netzwerk & Auth

- Lokales-Netzwerk-Recht: `NSLocalNetworkUsageDescription` nötig; im Hintergrund wird bei unentschiedenem Status **still blockiert** → Freigabe im Onboarding im Vordergrund auslösen ([TN3179](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy)). Nicht im Heim-WLAN → Queue, später senden.
- ATS greift nicht bei IP-Adressen; `http://192.168.178.20` ginge technisch ([Apple Forum, DTS](https://developer.apple.com/forums/thread/66417)). Empfehlung trotzdem: **HTTPS mit selbstsigniertem Zertifikat + Pinning**, sonst Gesundheitsdaten im Klartext im WLAN.
- Pairing per QR-Code vom Dashboard: URL + Geräte-Token + Zertifikats-Fingerprint. Token im Keychain, Server speichert nur Hash, pro Gerät widerrufbar.
- Webhook/MQTT: Bearer-Token bzw. HMAC-SHA256-Header; Secrets nur Keychain, nie im Repo.

## 6. Status

- Erledigt: Rust-Core mit 34 Tests inkl. Vertragstest gegen das Dashboard, Swift-Hülle mit QR-Scanner (ungetestet, kein Mac), CI, Doku (README, WIRE-FORMAT, TESTING).
- Dashboard-Seite fertig (2026-12-08): `POST /api/health/ingest`, Bearer, Idempotenz über `batch_id`; 200 ok, 400 kaputter Batch, 401 neu koppeln, 503 gesperrt (Retry). Kopplung vorerst `http://<LAN-IP>:8088/...` ohne Fingerprint, bis HTTPS gebaut ist.

### Stimmung und Medikamente (2026-12-08, für das Dashboard)
- `stateOfMind` (HKStateOfMind, ab iOS 18): `value` = Valenz −1…1, `meta.labels` = kommagetrennt, `meta.kind` = daily|momentary ([Apple](https://developer.apple.com/documentation/healthkit/hkstateofmind)).
- `medicationDoseEvent` (HKMedicationDoseEvent, ab iOS 26): `value` = Dosis, `meta.medication` = Spitzname oder Name, `meta.status` = taken/skipped/snoozed/notInteracted/notLogged/notificationNotSent ([Apple](https://developer.apple.com/documentation/healthkit/hkmedicationdoseevent/logstatus-swift.enum)). Das Dashboard zählt nur `taken`.
- Medikamente werden pro Medikament freigegeben (Per-Object-Authorization); Dosis-Ereignisse sind danach ohne eigene Anfrage lesbar ([WWDC25 321](https://developer.apple.com/wwdc25/321/)).
- Build braucht das iOS-26-SDK → CI-Runner `macos-26` ([GitHub](https://github.blog/changelog/2026-02-26-macos-26-is-now-generally-available-for-github-hosted-runners/)).

## 7. Offene Punkte (Tim)

1. ~~Repo anlegen~~ erledigt.
2. MVP = Ziele 1+2 ok?
3. HTTPS+Pinning ok, oder erst HTTP im LAN?
4. Welche Datentypen zuerst (Vorschlag: Gewicht, Schritte, Herzfrequenz, Ruhepuls, HRV, Schlaf, Workouts, aktive Energie, Erinnerungen)?
