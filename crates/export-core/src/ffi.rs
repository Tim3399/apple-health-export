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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::TargetKind;
    use crate::testdata::*;

    fn engine() -> Arc<ExportEngine> {
        ExportEngine::new(":memory:".into(), "dev".into()).unwrap()
    }

    fn target(kind: TargetKind) -> TargetConfig {
        TargetConfig {
            id: "t".into(),
            kind,
            url: "http://192.168.178.20:8088/api/health/ingest".into(),
            cert_sha256: None,
        }
    }

    #[test]
    fn send_report_cycle() {
        let e = engine();
        e.add_target("t".into()).unwrap();
        e.ingest_health(
            "stepCount".into(),
            vec![steps()],
            vec![],
            Some(b"A".to_vec()),
        )
        .unwrap();
        assert_eq!(e.anchor("stepCount".into()).unwrap(), Some(b"A".to_vec()));

        let PlannedSend::Send { batch_id, request } = e
            .next_request(target(TargetKind::Dashboard), 100, T0, Some("tok".into()))
            .unwrap()
        else {
            panic!("expected Send")
        };
        assert!(request.headers.iter().any(|h| h.value == "Bearer tok"));

        // Dashboard locked (503): retry later with the same batch.
        assert_eq!(
            e.report("t".into(), batch_id.clone(), 503, T0).unwrap(),
            Outcome::Retry
        );
        assert_eq!(
            e.next_request(target(TargetKind::Dashboard), 100, T0, None)
                .unwrap(),
            PlannedSend::WaitUntil {
                unix_ms: T0 + 30_000
            }
        );
        let PlannedSend::Send {
            batch_id: again, ..
        } = e
            .next_request(target(TargetKind::Dashboard), 100, T0 + 30_000, None)
            .unwrap()
        else {
            panic!("expected Send")
        };
        assert_eq!(again, batch_id);
        assert_eq!(
            e.report("t".into(), again, 200, T0).unwrap(),
            Outcome::Delivered
        );
        assert_eq!(e.pending_count("t".into()).unwrap(), 0);
        assert_eq!(
            e.next_request(target(TargetKind::Dashboard), 100, T0, None)
                .unwrap(),
            PlannedSend::Idle
        );
    }

    #[test]
    fn influx_skips_batches_it_cannot_use() {
        let e = engine();
        e.add_target("t".into()).unwrap();
        e.ingest_reminders(vec![reminder()]).unwrap();
        assert_eq!(
            e.next_request(target(TargetKind::Influx), 100, T0, None)
                .unwrap(),
            PlannedSend::Idle
        );
        assert_eq!(e.pending_count("t".into()).unwrap(), 0);
    }

    #[test]
    fn exported_helpers() {
        assert_eq!(
            hex_sha256(b"abc".to_vec()),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(encode_csv(vec![steps()]).starts_with(crate::encode::CSV_HEADER));
        assert_eq!(encode_ndjson(vec![steps(), sleep()]).lines().count(), 2);
        assert!(parse_pairing("x".into()).is_err());
    }
}
