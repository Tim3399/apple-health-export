# Wire format (schema 1)

Used for paired servers and the generic webhook. A complete example generated from the code is in [examples/batch.json](examples/batch.json); a test keeps it up to date.

## Request

```
POST <url from the pairing code>
Content-Type: application/json
Authorization: Bearer <token>          (paired server)
Idempotency-Key: <batch_id>
X-Timestamp / X-Signature              (webhook only, see below)
```

## Batch

| Field | Type | Meaning |
|---|---|---|
| `schema` | number | always `1` |
| `device_id` | string | random ID of this iPhone |
| `batch_id` | string | identical when the same batch is retried |
| `sent_at` | string | RFC 3339 UTC |
| `samples` | list | new or changed samples |
| `deleted` | list | `{uuid, kind}` of deleted samples |
| `reminders` | list | reminders (full state per item) |

## Sample

| Field | Type | Required | Meaning |
|---|---|---|---|
| `uuid` | string | yes | HealthKit UUID, key for upsert and delete |
| `type` | string | yes | see types |
| `start`, `end` | string | yes | RFC 3339 UTC with milliseconds, e.g. `2026-12-07T08:00:00.000Z` |
| `value` | number | no | value in `unit` |
| `unit` | string | no | HealthKit unit, e.g. `count`, `kg`, `count/min` |
| `category` | number | no | raw value for category types (sleep stage) |
| `source` | string | yes | app or device that recorded the value |
| `device` | string | no | device name |
| `meta` | map string→string | no | extra info, see types |

## Types

| `type` | `value` / `unit` | `meta` |
|---|---|---|
| `stepCount` | steps / `count` | |
| `activeEnergyBurned` | kcal / `kcal` | |
| `bodyMass` | kg / `kg` | |
| `bodyFatPercentage` | fraction 0–1 / `%` | |
| `heartRate`, `restingHeartRate` | / `count/min` | |
| `heartRateVariabilitySDNN` | / `ms` | |
| `bloodPressureSystolic`, `bloodPressureDiastolic` | / `mmHg` | |
| `sleepAnalysis` | – | `category` = HealthKit sleep stage |
| `workout` | duration / `s` | `activityType` (HealthKit raw value), `activeEnergyKcal` |
| `stateOfMind` | valence −1…1 | `labels` = comma-separated words (e.g. `calm,grateful`), `kind` = `daily` or `momentary` |
| `medicationDoseEvent` | dose / unit from Health | `medication` = nickname or name, `status` = `taken`, `skipped`, `snoozed`, `notInteracted`, `notLogged`, `notificationNotSent`, `scheduled` = scheduled time (if scheduled) |

For `medicationDoseEvent`, only `status = taken` means the dose was taken; receivers should filter on it.

## Reminder

`id`, `title`, `list`, `due` (optional), `completed`, `completed_at` (optional), `priority`, `notes` (optional). Times as RFC 3339 UTC.

## Responses

| Status | App behaviour |
|---|---|
| 2xx | batch acknowledged, next batch |
| 401, 403 | shows "re-pair", retries later |
| 408, 425, 429, 5xx, network error | retries later (30 s, doubling, at most 6 h) |
| other 4xx (e.g. 400) | shows the error, retries later; blocks this destination's queue |

## Pairing code

`ahexport://pair?url=<pct>&token=<at least 32 chars>&fp=<SHA-256 hex, optional>&name=<pct>`

`fp` is required for `https://` and is then pinned. For `http://` it is absent.

## Webhook signature

`X-Timestamp: <Unix seconds>` and `X-Signature: sha256=<hex(HMAC-SHA256(secret, "<X-Timestamp>.<body>"))>`.
