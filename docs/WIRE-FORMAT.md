# Wire-Format (Schema 1)

Gilt für das Life-Dashboard und den generischen Webhook. Ein vollständiges, aus dem Code erzeugtes Beispiel steht in [examples/batch.json](examples/batch.json); ein Test sorgt dafür, dass es aktuell bleibt.

## Request

```
POST <url aus dem Kopplungscode>
Content-Type: application/json
Authorization: Bearer <token>          (Dashboard)
Idempotency-Key: <batch_id>
X-Timestamp / X-Signature              (nur Webhook, siehe unten)
```

## Batch

| Feld | Typ | Bedeutung |
|---|---|---|
| `schema` | Zahl | immer `1` |
| `device_id` | String | zufällige ID dieses iPhones |
| `batch_id` | String | gleich bei Wiederholung desselben Batches |
| `sent_at` | String | RFC 3339 UTC |
| `samples` | Liste | neue oder geänderte Samples |
| `deleted` | Liste | `{uuid, kind}` gelöschter Samples |
| `reminders` | Liste | Erinnerungen (vollständiger Stand je Eintrag) |

## Sample

| Feld | Typ | Pflicht | Bedeutung |
|---|---|---|---|
| `uuid` | String | ja | HealthKit-UUID, Schlüssel für Upsert und Löschen |
| `type` | String | ja | siehe Typen |
| `start`, `end` | String | ja | RFC 3339 UTC mit Millisekunden, z. B. `2026-12-07T08:00:00.000Z` |
| `value` | Zahl | nein | Messwert in `unit` |
| `unit` | String | nein | HealthKit-Einheit, z. B. `count`, `kg`, `count/min` |
| `category` | Zahl | nein | Rohwert bei Kategorien (Schlafphase) |
| `source` | String | ja | App oder Gerät, das den Wert erfasst hat |
| `device` | String | nein | Gerätename |
| `meta` | Map String→String | nein | Zusatzinfos, siehe Typen |

## Typen

| `type` | `value` / `unit` | `meta` |
|---|---|---|
| `stepCount` | Schritte / `count` | |
| `activeEnergyBurned` | kcal / `kcal` | |
| `bodyMass` | kg / `kg` | |
| `bodyFatPercentage` | Anteil 0–1 / `%` | |
| `heartRate`, `restingHeartRate` | / `count/min` | |
| `heartRateVariabilitySDNN` | / `ms` | |
| `bloodPressureSystolic`, `bloodPressureDiastolic` | / `mmHg` | |
| `sleepAnalysis` | – | `category` = HealthKit-Schlafphase |
| `workout` | Dauer / `s` | `activityType` (HealthKit-Rohwert), `activeEnergyKcal` |
| `stateOfMind` | Valenz −1…1 | `labels` = kommagetrennte Wörter (z. B. `calm,grateful`), `kind` = `daily` oder `momentary` |
| `medicationDoseEvent` | Dosis / Einheit aus Health | `medication` = Spitzname oder Name, `status` = `taken`, `skipped`, `snoozed`, `notInteracted`, `notLogged`, `notificationNotSent`, `scheduled` = geplanter Zeitpunkt (falls geplant) |

Das Dashboard wertet bei `medicationDoseEvent` nur `status = taken` aus.

## Reminder

`id`, `title`, `list`, `due` (optional), `completed`, `completed_at` (optional), `priority`, `notes` (optional). Zeitpunkte als RFC 3339 UTC.

## Antworten

| Status | App macht |
|---|---|
| 2xx | Batch bestätigt, nächster Batch |
| 401, 403 | „neu koppeln“ anzeigen, später erneut |
| 408, 425, 429, 5xx, Netzfehler | später erneut (30 s, verdoppelt, höchstens 6 h) |
| andere 4xx (z. B. 400) | Fehler anzeigen, später erneut; blockiert die Warteschlange dieses Ziels |

## Kopplungscode

`ahexport://pair?url=<pct>&token=<mind. 32 Zeichen>&fp=<SHA-256 hex, optional>&name=<pct>`

`fp` ist Pflicht bei `https://` und wird dann gepinnt. Bei `http://` fehlt es.

## Webhook-Signatur

`X-Timestamp: <Unix-Sekunden>` und `X-Signature: sha256=<hex(HMAC-SHA256(secret, "<X-Timestamp>.<body>"))>`.
