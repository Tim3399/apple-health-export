//! Synthetic test fixtures. Never put real health data here.

use crate::model::*;

pub const T0: i64 = 1_796_630_400_000; // 2026-12-07T08:00:00Z

pub fn steps() -> Sample {
    Sample {
        uuid: "00000000-0000-4000-8000-000000000001".into(),
        kind: "stepCount".into(),
        start_ms: T0,
        end_ms: T0 + 3_600_000,
        value: Some(1234.0),
        unit: Some("count".into()),
        category: None,
        source: "Watch".into(),
        device: Some("Watch".into()),
        metadata: vec![],
    }
}

pub fn sleep() -> Sample {
    Sample {
        uuid: "00000000-0000-4000-8000-000000000002".into(),
        kind: "sleepAnalysis".into(),
        start_ms: T0 - 8 * 3_600_000,
        end_ms: T0,
        value: None,
        unit: None,
        category: Some(4),
        source: "iPhone".into(),
        device: None,
        metadata: vec![MetaEntry {
            key: "HKTimeZone".into(),
            value: "Europe/Berlin".into(),
        }],
    }
}

pub fn sample_n(n: u32) -> Sample {
    Sample {
        uuid: format!("00000000-0000-4000-8000-{n:012}"),
        value: Some(f64::from(n)),
        ..steps()
    }
}

pub fn reminder() -> Reminder {
    Reminder {
        id: "rem-1".into(),
        title: "Testeintrag".into(),
        list: "Test".into(),
        due_ms: Some(T0),
        completed: false,
        completed_ms: None,
        priority: 0,
        notes: None,
    }
}

pub fn state_of_mind() -> Sample {
    Sample {
        uuid: "00000000-0000-4000-8000-000000000003".into(),
        kind: "stateOfMind".into(),
        start_ms: T0,
        end_ms: T0,
        value: Some(-0.25),
        unit: None,
        category: None,
        source: "iPhone".into(),
        device: None,
        metadata: vec![
            MetaEntry {
                key: "labels".into(),
                value: "stressed,drained".into(),
            },
            MetaEntry {
                key: "kind".into(),
                value: "momentaryEmotion".into(),
            },
        ],
    }
}

pub fn dose_taken() -> Sample {
    Sample {
        uuid: "00000000-0000-4000-8000-000000000004".into(),
        kind: "medicationDoseEvent".into(),
        start_ms: T0,
        end_ms: T0,
        value: Some(1.0),
        unit: Some("count".into()),
        category: None,
        source: "iPhone".into(),
        device: None,
        metadata: vec![
            MetaEntry {
                key: "medication".into(),
                value: "Testmedikament".into(),
            },
            MetaEntry {
                key: "status".into(),
                value: "taken".into(),
            },
        ],
    }
}
