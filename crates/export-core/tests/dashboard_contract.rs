//! Contract test against the life dashboard's receiver.
//!
//! The structs below are copied from life-dashboard `server/src/health.rs` (commit 0c43568,
//! 2026-12-08), the code that deserializes `POST /api/health/ingest`. If the dashboard
//! changes its types, update the copy here and make this test pass again.
//!
//! All data is synthetic.

use export_core::model::{Change, Deletion, MetaEntry, Reminder, Sample};
use export_core::{TargetConfig, TargetKind, build_request, parse_pairing};

mod dashboard {
    use serde::Deserialize;

    #[derive(Debug, Deserialize)]
    pub struct Batch {
        pub schema: u32,
        pub device_id: String,
        pub batch_id: String,
        #[serde(default)]
        pub samples: Vec<Sample>,
        #[serde(default)]
        pub deleted: Vec<Deletion>,
        #[serde(default)]
        pub reminders: Vec<Reminder>,
    }

    #[derive(Debug, Deserialize)]
    pub struct Sample {
        pub uuid: String,
        #[serde(rename = "type")]
        pub kind: String,
        pub start: String,
        pub end: String,
        pub value: Option<f64>,
        pub unit: Option<String>,
        pub category: Option<i64>,
        #[serde(default)]
        pub source: String,
        pub device: Option<String>,
        #[serde(default)]
        pub meta: std::collections::BTreeMap<String, String>,
    }

    #[derive(Debug, Deserialize)]
    pub struct Deletion {
        pub uuid: String,
    }

    #[derive(Debug, Deserialize)]
    pub struct Reminder {
        pub id: String,
        pub title: String,
        #[serde(default)]
        pub list: String,
        pub due: Option<String>,
        #[serde(default)]
        pub completed: bool,
        pub completed_at: Option<String>,
        #[serde(default)]
        pub priority: i64,
        pub notes: Option<String>,
    }

    /// Copy of the dashboard's `pct` (percent-encoding for the pairing code).
    pub fn pct(s: &str) -> String {
        s.bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                    (b as char).to_string()
                }
                _ => format!("%{b:02X}"),
            })
            .collect()
    }

    /// Copy of the dashboard's `pairing_code`.
    pub fn pairing_code(url: &str, token: &str, name: &str) -> String {
        format!(
            "ahexport://pair?url={}&token={token}&name={}",
            pct(url),
            pct(name)
        )
    }
}

const T0: i64 = 1_796_630_400_000; // 2026-12-07T08:00:00Z

fn meta(pairs: &[(&str, &str)]) -> Vec<MetaEntry> {
    pairs
        .iter()
        .map(|(k, v)| MetaEntry {
            key: (*k).into(),
            value: (*v).into(),
        })
        .collect()
}

fn sample(n: u32, kind: &str, value: Option<f64>, unit: Option<&str>) -> Sample {
    Sample {
        uuid: format!("00000000-0000-4000-8000-{n:012}"),
        kind: kind.into(),
        start_ms: T0,
        end_ms: T0 + 60_000,
        value,
        unit: unit.map(Into::into),
        category: None,
        source: "Synthetic".into(),
        device: None,
        metadata: vec![],
    }
}

/// One change of every type the dashboard reads (README, "Gesundheit und Erinnerungen").
fn all_kinds() -> Vec<Change> {
    let mut sleep = sample(6, "sleepAnalysis", None, None);
    sleep.category = Some(3);
    let mut workout = sample(8, "workout", Some(1800.0), Some("s"));
    workout.metadata = meta(&[("activityType", "37"), ("activeEnergyKcal", "250")]);
    let mut dose = sample(9, "medicationDoseEvent", Some(1.0), Some("count"));
    dose.metadata = meta(&[("medication", "Testmedikament"), ("status", "taken")]);
    let mut mood = sample(10, "stateOfMind", Some(0.5), None);
    mood.metadata = meta(&[("labels", "calm,grateful"), ("kind", "daily")]);
    vec![
        Change::Upsert(sample(1, "stepCount", Some(1234.0), Some("count"))),
        Change::Upsert(sample(2, "activeEnergyBurned", Some(88.5), Some("kcal"))),
        Change::Upsert(sample(3, "bodyMass", Some(80.2), Some("kg"))),
        Change::Upsert(sample(4, "bodyFatPercentage", Some(0.18), Some("%"))),
        Change::Upsert(sample(5, "restingHeartRate", Some(55.0), Some("count/min"))),
        Change::Upsert(sleep),
        Change::Upsert(workout),
        Change::Upsert(dose),
        Change::Upsert(mood),
        Change::Delete(Deletion {
            uuid: "00000000-0000-4000-8000-000000000099".into(),
            kind: "stepCount".into(),
        }),
        Change::Reminder(Reminder {
            id: "rem-1".into(),
            title: "Testeintrag".into(),
            list: "Test".into(),
            due_ms: Some(T0),
            completed: true,
            completed_ms: Some(T0 + 1),
            priority: 1,
            notes: Some("synthetisch".into()),
        }),
    ]
}

fn dashboard_target() -> TargetConfig {
    TargetConfig {
        id: "dashboard".into(),
        kind: TargetKind::Dashboard,
        url: "http://192.168.178.20:8088/api/health/ingest".into(),
        cert_sha256: None,
    }
}

/// Strict RFC 3339 UTC check for what we emit: `YYYY-MM-DDTHH:MM:SS.mmmZ`.
fn is_rfc3339_utc_ms(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 24
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            10 => *c == b'T',
            13 | 16 => *c == b':',
            19 => *c == b'.',
            23 => *c == b'Z',
            _ => c.is_ascii_digit(),
        })
}

#[test]
fn dashboard_accepts_every_kind() {
    let changes = all_kinds();
    let req = build_request(
        &dashboard_target(),
        "dev-1",
        "dashboard-1-11",
        &changes,
        T0,
        Some(&"a".repeat(64)),
    )
    .expect("dashboard always gets a request");

    let b: dashboard::Batch = serde_json::from_slice(&req.body).expect("dashboard can parse it");
    assert_eq!(b.schema, 1);
    assert_eq!(b.device_id, "dev-1");
    assert_eq!(b.batch_id, "dashboard-1-11");
    assert_eq!(b.samples.len(), 9);
    assert_eq!(b.deleted.len(), 1);
    assert_eq!(b.deleted[0].uuid, "00000000-0000-4000-8000-000000000099");
    assert_eq!(b.reminders.len(), 1);

    for s in &b.samples {
        assert!(is_rfc3339_utc_ms(&s.start), "{}: start {}", s.kind, s.start);
        assert!(is_rfc3339_utc_ms(&s.end), "{}: end {}", s.kind, s.end);
        assert_eq!(s.uuid.len(), 36);
        assert_eq!(s.source, "Synthetic");
        assert!(s.device.is_none());
    }
    let by = |k: &str| b.samples.iter().find(|s| s.kind == k).unwrap();
    assert_eq!(by("stepCount").value, Some(1234.0));
    assert_eq!(by("stepCount").unit.as_deref(), Some("count"));
    assert_eq!(by("sleepAnalysis").category, Some(3));
    assert_eq!(by("sleepAnalysis").value, None);
    assert_eq!(by("workout").meta["activityType"], "37");

    let dose = by("medicationDoseEvent");
    assert_eq!(dose.meta["medication"], "Testmedikament");
    assert_eq!(dose.meta["status"], "taken");

    let mood = by("stateOfMind");
    assert_eq!(mood.value, Some(0.5));
    assert_eq!(mood.meta["labels"], "calm,grateful");
    assert_eq!(mood.meta["kind"], "daily");

    let r = &b.reminders[0];
    assert_eq!(r.id, "rem-1");
    assert!(r.completed);
    assert!(is_rfc3339_utc_ms(r.due.as_deref().unwrap()));
    assert!(is_rfc3339_utc_ms(r.completed_at.as_deref().unwrap()));
    assert_eq!(r.notes.as_deref(), Some("synthetisch"));
    assert_eq!(r.list, "Test");
    assert_eq!(r.priority, 1);
    assert_eq!(r.title, "Testeintrag");
}

#[test]
fn dashboard_request_headers() {
    let req = build_request(
        &dashboard_target(),
        "d",
        "b-7",
        &all_kinds(),
        T0,
        Some("tok"),
    )
    .unwrap();
    let h = |n: &str| {
        req.headers
            .iter()
            .find(|h| h.name == n)
            .map(|h| h.value.clone())
    };
    assert_eq!(req.method, "POST");
    assert_eq!(req.url, "http://192.168.178.20:8088/api/health/ingest");
    assert_eq!(h("Authorization").as_deref(), Some("Bearer tok"));
    assert_eq!(h("Content-Type").as_deref(), Some("application/json"));
    assert_eq!(h("Idempotency-Key").as_deref(), Some("b-7"));
    assert_eq!(req.pinned_cert_sha256, None);
}

#[test]
fn pairing_code_from_dashboard_round_trips() {
    let token = "0123456789abcdef".repeat(4);
    let url = "http://192.168.178.20:8088/api/health/ingest";
    let code = dashboard::pairing_code(url, &token, "Life Dashboard");
    let p = parse_pairing(&code).unwrap();
    assert_eq!(p.url, url);
    assert_eq!(p.token, token);
    assert_eq!(p.name, "Life Dashboard");
    assert_eq!(p.cert_sha256, None);
}

/// Golden file: `docs/examples/batch.json` is the documented example and must match
/// what the code produces. Regenerate with `UPDATE_GOLDEN=1 cargo test`.
#[test]
fn documented_example_matches_output() {
    let req = build_request(
        &dashboard_target(),
        "dev-1",
        "dashboard-1-11",
        &all_kinds(),
        T0,
        None,
    )
    .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
    let pretty = serde_json::to_string_pretty(&v).unwrap() + "\n";
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/examples/batch.json"
    );
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(path, &pretty).unwrap();
    }
    let doc = std::fs::read_to_string(path).expect("docs/examples/batch.json exists");
    assert_eq!(
        doc, pretty,
        "docs/examples/batch.json is outdated; run UPDATE_GOLDEN=1 cargo test"
    );
}
