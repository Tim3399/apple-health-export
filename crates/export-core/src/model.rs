//! Data model shared by every export target.
//!
//! Swift converts HealthKit/EventKit objects into these records; everything after that
//! (queueing, encoding, request building) happens in Rust.

use serde::{Deserialize, Serialize};

/// Version of the wire format in [`Batch`]. Bump on breaking changes.
pub const SCHEMA_VERSION: u32 = 1;

/// One HealthKit sample (quantity, category or workout).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Sample {
    /// `HKObject.uuid`, stable across exports; receivers upsert on it.
    pub uuid: String,
    /// Short type name, e.g. `stepCount`, `sleepAnalysis`, `workout`.
    pub kind: String,
    pub start_ms: i64,
    pub end_ms: i64,
    /// Quantity value (quantity samples, workout duration/energy go to `metadata`).
    pub value: Option<f64>,
    /// HealthKit unit string, e.g. `count`, `kg`, `count/min`.
    pub unit: Option<String>,
    /// Raw category value (category samples, e.g. sleep stage).
    pub category: Option<i64>,
    /// `HKSource.name`, e.g. `Apple Watch`.
    pub source: String,
    /// `HKDevice.name` / model, if known.
    pub device: Option<String>,
    /// Flattened metadata (string values only).
    pub metadata: Vec<MetaEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct MetaEntry {
    pub key: String,
    pub value: String,
}

/// A sample that was deleted in HealthKit (`HKDeletedObject`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Deletion {
    pub uuid: String,
    pub kind: String,
}

/// A reminder from EventKit (full snapshot; receivers upsert on `id`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Reminder {
    /// `EKReminder.calendarItemIdentifier`.
    pub id: String,
    pub title: String,
    pub list: String,
    pub due_ms: Option<i64>,
    pub completed: bool,
    pub completed_ms: Option<i64>,
    pub priority: i64,
    pub notes: Option<String>,
}

/// One change waiting in the outbox.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Change {
    Upsert(Sample),
    Delete(Deletion),
    Reminder(Reminder),
}

/// What gets sent to a target. Same shape for dashboard and generic webhooks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Batch {
    pub schema: u32,
    pub device_id: String,
    /// Stable across retries of the same batch, so receivers can drop duplicates.
    pub batch_id: String,
    pub sent_at: String,
    pub samples: Vec<WireSample>,
    pub deleted: Vec<Deletion>,
    pub reminders: Vec<WireReminder>,
}

/// [`Sample`] with RFC 3339 timestamps, as sent on the wire.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WireSample {
    pub uuid: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub start: String,
    pub end: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<i64>,
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub meta: std::collections::BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WireReminder {
    pub id: String,
    pub title: String,
    pub list: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due: Option<String>,
    pub completed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<String>,
    pub priority: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

impl From<&Sample> for WireSample {
    fn from(s: &Sample) -> Self {
        use crate::time::rfc3339_utc;
        Self {
            uuid: s.uuid.clone(),
            kind: s.kind.clone(),
            start: rfc3339_utc(s.start_ms),
            end: rfc3339_utc(s.end_ms),
            value: s.value,
            unit: s.unit.clone(),
            category: s.category,
            source: s.source.clone(),
            device: s.device.clone(),
            meta: s
                .metadata
                .iter()
                .map(|m| (m.key.clone(), m.value.clone()))
                .collect(),
        }
    }
}

impl From<&Reminder> for WireReminder {
    fn from(r: &Reminder) -> Self {
        use crate::time::rfc3339_utc;
        Self {
            id: r.id.clone(),
            title: r.title.clone(),
            list: r.list.clone(),
            due: r.due_ms.map(rfc3339_utc),
            completed: r.completed,
            completed_at: r.completed_ms.map(rfc3339_utc),
            priority: r.priority,
            notes: r.notes.clone(),
        }
    }
}

impl Batch {
    pub fn from_changes(device_id: &str, batch_id: &str, now_ms: i64, changes: &[Change]) -> Self {
        let mut b = Batch {
            schema: SCHEMA_VERSION,
            device_id: device_id.to_owned(),
            batch_id: batch_id.to_owned(),
            sent_at: crate::time::rfc3339_utc(now_ms),
            samples: vec![],
            deleted: vec![],
            reminders: vec![],
        };
        for c in changes {
            match c {
                Change::Upsert(s) => b.samples.push(s.into()),
                Change::Delete(d) => b.deleted.push(d.clone()),
                Change::Reminder(r) => b.reminders.push(r.into()),
            }
        }
        b
    }
}
