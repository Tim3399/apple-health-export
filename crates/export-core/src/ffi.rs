//! UniFFI surface for Swift.

use std::sync::{Arc, Mutex};

use crate::error::Result;
use crate::http::{self, HttpRequest, Outcome, TargetConfig};
use crate::model::{Deletion, Reminder, Sample};
use crate::outbox::{NextBatch, Outbox};
use crate::{encode, pairing};

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum PlannedSend {
    /// Queue empty for this target.
    Idle,
    /// Backing off after a failure.
    WaitUntil { unix_ms: i64 },
    /// Send `request`, then call `report` with the batch id and HTTP status.
    Send {
        batch_id: String,
        request: HttpRequest,
    },
}

#[derive(uniffi::Object)]
pub struct ExportEngine {
    outbox: Mutex<Outbox>,
    device_id: String,
}

#[uniffi::export]
impl ExportEngine {
    /// `db_path` should live in the app container with file protection
    /// `completeUntilFirstUserAuthentication`, so background wakes can write.
    #[uniffi::constructor]
    pub fn new(db_path: String, device_id: String) -> Result<Arc<Self>> {
        Ok(Arc::new(Self {
            outbox: Mutex::new(Outbox::open(&db_path)?),
            device_id,
        }))
    }

    pub fn add_target(&self, id: String) -> Result<()> {
        self.outbox.lock().unwrap().add_target(&id)
    }

    pub fn remove_target(&self, id: String) -> Result<()> {
        self.outbox.lock().unwrap().remove_target(&id)
    }

    pub fn anchor(&self, kind: String) -> Result<Option<Vec<u8>>> {
        self.outbox.lock().unwrap().anchor(&kind)
    }

    pub fn ingest_health(
        &self,
        kind: String,
        samples: Vec<Sample>,
        deleted: Vec<Deletion>,
        new_anchor: Option<Vec<u8>>,
    ) -> Result<u64> {
        self.outbox
            .lock()
            .unwrap()
            .ingest_health(&kind, &samples, &deleted, new_anchor.as_deref())
    }

    pub fn ingest_reminders(&self, reminders: Vec<Reminder>) -> Result<u64> {
        self.outbox.lock().unwrap().ingest_reminders(&reminders)
    }

    pub fn pending_count(&self, target_id: String) -> Result<u64> {
        self.outbox.lock().unwrap().pending_count(&target_id)
    }

    /// Next request for a target. `secret` comes from the Keychain and is never stored here.
    pub fn next_request(
        &self,
        target: TargetConfig,
        max_changes: u32,
        now_ms: i64,
        secret: Option<String>,
    ) -> Result<PlannedSend> {
        let mut ob = self.outbox.lock().unwrap();
        loop {
            match ob.next_batch(&target.id, max_changes, now_ms)? {
                NextBatch::Empty => return Ok(PlannedSend::Idle),
                NextBatch::Waiting { until_ms } => {
                    return Ok(PlannedSend::WaitUntil { unix_ms: until_ms });
                }
                NextBatch::Ready { batch_id, changes } => {
                    match http::build_request(
                        &target,
                        &self.device_id,
                        &batch_id,
                        &changes,
                        now_ms,
                        secret.as_deref(),
                    ) {
                        Some(request) => return Ok(PlannedSend::Send { batch_id, request }),
                        // Nothing usable for this target: skip the batch.
                        None => {
                            ob.ack(&target.id, &batch_id)?;
                        }
                    }
                }
            }
        }
    }

    /// Feed back the HTTP status (0 = network error). Acks or schedules a retry.
    pub fn report(
        &self,
        target_id: String,
        batch_id: String,
        status: u16,
        now_ms: i64,
    ) -> Result<Outcome> {
        let outcome = http::classify(status);
        let mut ob = self.outbox.lock().unwrap();
        if outcome == Outcome::Delivered {
            ob.ack(&target_id, &batch_id)?;
        } else {
            ob.fail(&target_id, &batch_id, now_ms)?;
        }
        Ok(outcome)
    }
}

#[uniffi::export]
pub fn parse_pairing(payload: String) -> Result<pairing::Pairing> {
    pairing::parse_pairing(&payload)
}

#[uniffi::export]
pub fn encode_csv(samples: Vec<Sample>) -> String {
    encode::csv(&samples)
}

#[uniffi::export]
pub fn encode_ndjson(samples: Vec<Sample>) -> String {
    encode::ndjson(&samples)
}

#[uniffi::export]
pub fn hex_sha256(data: Vec<u8>) -> String {
    use sha2::{Digest, Sha256};
    http::hex(&Sha256::digest(&data))
}
