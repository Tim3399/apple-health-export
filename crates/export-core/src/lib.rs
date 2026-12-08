//! Core of apple-health-export.
//!
//! Swift reads HealthKit/EventKit and runs `URLSession`; everything else lives here:
//! data model, durable outbox with anchors, encoders (JSON, NDJSON, CSV, InfluxDB line
//! protocol), pairing codes and HTTP request building/response classification.

pub mod encode;
pub mod error;
pub mod http;
pub mod model;
pub mod outbox;
pub mod pairing;
pub mod time;

#[cfg(test)]
mod testdata;

#[cfg(feature = "ffi")]
mod ffi;

pub use error::{ExportError, Result};
pub use http::{HttpRequest, Outcome, TargetConfig, TargetKind, build_request, classify};
pub use model::{Batch, Change, Deletion, MetaEntry, Reminder, Sample};
pub use outbox::{NextBatch, Outbox};
pub use pairing::{Pairing, parse_pairing};

#[cfg(feature = "ffi")]
uniffi::setup_scaffolding!();
