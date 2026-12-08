//! Durable outbox in SQLite.
//!
//! HealthKit changes and the new query anchor are written in **one transaction**, so a
//! crash can never advance the anchor without the data being queued. Each target keeps
//! its own cursor; a change is pruned once every target has acknowledged it. A batch is
//! a fixed id range, so a retry re-sends exactly the same content under the same id.

use rusqlite::{Connection, OptionalExtension, params};

use crate::error::Result;
use crate::model::{Change, Deletion, Reminder, Sample};

pub struct Outbox {
    db: Connection,
}

#[derive(Debug, Clone, PartialEq)]
pub enum NextBatch {
    /// Nothing to send.
    Empty,
    /// Last attempt failed; try again at this time.
    Waiting { until_ms: i64 },
    Ready {
        batch_id: String,
        changes: Vec<Change>,
    },
}

/// Retry delay after `attempts` failures: 30 s, 1 min, 2 min … capped at 6 h.
pub fn backoff_ms(attempts: u32) -> i64 {
    const BASE: i64 = 30_000;
    const CAP: i64 = 6 * 3_600_000;
    let exp = attempts.saturating_sub(1).min(20);
    (BASE << exp).min(CAP)
}

impl Outbox {
    pub fn open(path: &str) -> Result<Self> {
        Self::init(Connection::open(path)?)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(db: Connection) -> Result<Self> {
        db.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS changes(
               id INTEGER PRIMARY KEY AUTOINCREMENT, payload TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS anchors(kind TEXT PRIMARY KEY, anchor BLOB NOT NULL);
             CREATE TABLE IF NOT EXISTS targets(id TEXT PRIMARY KEY, cursor INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS inflight(
               target TEXT PRIMARY KEY, batch_id TEXT NOT NULL,
               first_id INTEGER NOT NULL, last_id INTEGER NOT NULL,
               attempts INTEGER NOT NULL, next_try_ms INTEGER NOT NULL);",
        )?;
        Ok(Self { db })
    }

    /// Registers a target. New targets receive whatever is still queued plus everything after.
    pub fn add_target(&self, id: &str) -> Result<()> {
        self.db.execute(
            "INSERT OR IGNORE INTO targets(id, cursor) VALUES (?1, 0)",
            params![id],
        )?;
        Ok(())
    }

    pub fn remove_target(&mut self, id: &str) -> Result<()> {
        let tx = self.db.transaction()?;
        tx.execute("DELETE FROM targets WHERE id = ?1", params![id])?;
        tx.execute("DELETE FROM inflight WHERE target = ?1", params![id])?;
        tx.commit()?;
        self.prune()
    }

    /// Last committed anchor for a HealthKit type (opaque bytes from `NSKeyedArchiver`).
    pub fn anchor(&self, kind: &str) -> Result<Option<Vec<u8>>> {
        Ok(self
            .db
            .query_row(
                "SELECT anchor FROM anchors WHERE kind = ?1",
                params![kind],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Queues HealthKit changes and stores the new anchor atomically.
    pub fn ingest_health(
        &mut self,
        kind: &str,
        samples: &[Sample],
        deleted: &[Deletion],
        new_anchor: Option<&[u8]>,
    ) -> Result<u64> {
        let tx = self.db.transaction()?;
        let mut n = 0;
        {
            let mut ins = tx.prepare_cached("INSERT INTO changes(payload) VALUES (?1)")?;
            for s in samples {
                ins.execute(params![serde_json::to_string(&Change::Upsert(s.clone()))?])?;
                n += 1;
            }
            for d in deleted {
                ins.execute(params![serde_json::to_string(&Change::Delete(d.clone()))?])?;
                n += 1;
            }
        }
        if let Some(a) = new_anchor {
            tx.execute(
                "INSERT INTO anchors(kind, anchor) VALUES (?1, ?2)
                 ON CONFLICT(kind) DO UPDATE SET anchor = excluded.anchor",
                params![kind, a],
            )?;
        }
        tx.commit()?;
        Ok(n)
    }

    /// Queues reminder snapshots (EventKit has no anchors; caller diffs or sends all).
    pub fn ingest_reminders(&mut self, reminders: &[Reminder]) -> Result<u64> {
        let tx = self.db.transaction()?;
        {
            let mut ins = tx.prepare_cached("INSERT INTO changes(payload) VALUES (?1)")?;
            for r in reminders {
                ins.execute(params![serde_json::to_string(&Change::Reminder(
                    r.clone()
                ))?])?;
            }
        }
        tx.commit()?;
        Ok(reminders.len() as u64)
    }

    pub fn pending_count(&self, target: &str) -> Result<u64> {
        let n: i64 = self.db.query_row(
            "SELECT COUNT(*) FROM changes WHERE id > (SELECT cursor FROM targets WHERE id = ?1)",
            params![target],
            |r| r.get(0),
        )?;
        Ok(n as u64)
    }

    /// Returns the batch to send next. Repeats an unacknowledged batch unchanged.
    pub fn next_batch(&self, target: &str, max: u32, now_ms: i64) -> Result<NextBatch> {
        let inflight: Option<(String, i64, i64, i64)> = self
            .db
            .query_row(
                "SELECT batch_id, first_id, last_id, next_try_ms FROM inflight WHERE target = ?1",
                params![target],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        if let Some((batch_id, first, last, next_try)) = inflight {
            if next_try > now_ms {
                return Ok(NextBatch::Waiting { until_ms: next_try });
            }
            let changes = self.load_range(first, last)?;
            return Ok(NextBatch::Ready { batch_id, changes });
        }

        let cursor: i64 = self.db.query_row(
            "SELECT cursor FROM targets WHERE id = ?1",
            params![target],
            |r| r.get(0),
        )?;
        let last: Option<i64> = self.db.query_row(
            "SELECT MAX(id) FROM (SELECT id FROM changes WHERE id > ?1 ORDER BY id LIMIT ?2)",
            params![cursor, max],
            |r| r.get(0),
        )?;
        let Some(last) = last else {
            return Ok(NextBatch::Empty);
        };
        let first = cursor + 1;
        let batch_id = format!("{target}-{first}-{last}");
        self.db.execute(
            "INSERT INTO inflight(target, batch_id, first_id, last_id, attempts, next_try_ms)
             VALUES (?1, ?2, ?3, ?4, 0, 0)",
            params![target, batch_id, first, last],
        )?;
        let changes = self.load_range(first, last)?;
        Ok(NextBatch::Ready { batch_id, changes })
    }

    fn load_range(&self, first: i64, last: i64) -> Result<Vec<Change>> {
        let mut st = self
            .db
            .prepare_cached("SELECT payload FROM changes WHERE id BETWEEN ?1 AND ?2 ORDER BY id")?;
        let rows = st.query_map(params![first, last], |r| r.get::<_, String>(0))?;
        let mut out = vec![];
        for p in rows {
            out.push(serde_json::from_str(&p?)?);
        }
        Ok(out)
    }

    /// Target confirmed the batch: advance its cursor and prune fully delivered changes.
    pub fn ack(&mut self, target: &str, batch_id: &str) -> Result<bool> {
        let tx = self.db.transaction()?;
        let last: Option<i64> = tx
            .query_row(
                "SELECT last_id FROM inflight WHERE target = ?1 AND batch_id = ?2",
                params![target, batch_id],
                |r| r.get(0),
            )
            .optional()?;
        let Some(last) = last else {
            return Ok(false);
        };
        tx.execute(
            "UPDATE targets SET cursor = ?2 WHERE id = ?1",
            params![target, last],
        )?;
        tx.execute("DELETE FROM inflight WHERE target = ?1", params![target])?;
        tx.commit()?;
        self.prune()?;
        Ok(true)
    }

    /// Delivery failed: schedule the same batch again with exponential backoff.
    pub fn fail(&self, target: &str, batch_id: &str, now_ms: i64) -> Result<i64> {
        let attempts: Option<i64> = self
            .db
            .query_row(
                "SELECT attempts FROM inflight WHERE target = ?1 AND batch_id = ?2",
                params![target, batch_id],
                |r| r.get(0),
            )
            .optional()?;
        let attempts = attempts.unwrap_or(0) as u32 + 1;
        let next = now_ms + backoff_ms(attempts);
        self.db.execute(
            "UPDATE inflight SET attempts = ?3, next_try_ms = ?4 WHERE target = ?1 AND batch_id = ?2",
            params![target, batch_id, attempts, next],
        )?;
        Ok(next)
    }

    fn prune(&self) -> Result<()> {
        self.db.execute(
            "DELETE FROM changes WHERE id <= (SELECT COALESCE(MIN(cursor), 0) FROM targets)
               AND EXISTS (SELECT 1 FROM targets)",
            [],
        )?;
        Ok(())
    }

    #[cfg(test)]
    fn total_changes(&self) -> i64 {
        self.db
            .query_row("SELECT COUNT(*) FROM changes", [], |r| r.get(0))
            .unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdata::*;

    fn ready(nb: NextBatch) -> (String, Vec<Change>) {
        match nb {
            NextBatch::Ready { batch_id, changes } => (batch_id, changes),
            other => panic!("expected Ready, got {other:?}"),
        }
    }

    #[test]
    fn anchor_is_stored_with_changes() {
        let mut o = Outbox::open_in_memory().unwrap();
        assert_eq!(o.anchor("stepCount").unwrap(), None);
        o.ingest_health("stepCount", &[steps()], &[], Some(b"A1"))
            .unwrap();
        assert_eq!(o.anchor("stepCount").unwrap().as_deref(), Some(&b"A1"[..]));
        o.ingest_health("stepCount", &[], &[], Some(b"A2")).unwrap();
        assert_eq!(o.anchor("stepCount").unwrap().as_deref(), Some(&b"A2"[..]));
    }

    #[test]
    fn batching_ack_and_prune() {
        let mut o = Outbox::open_in_memory().unwrap();
        o.add_target("dash").unwrap();
        let samples: Vec<_> = (1..=5).map(sample_n).collect();
        o.ingest_health("stepCount", &samples, &[], None).unwrap();
        o.ingest_reminders(&[reminder()]).unwrap();
        assert_eq!(o.pending_count("dash").unwrap(), 6);

        let (id1, c1) = ready(o.next_batch("dash", 4, 0).unwrap());
        assert_eq!(c1.len(), 4);
        // Unacked batch is repeated unchanged.
        let (id1b, c1b) = ready(o.next_batch("dash", 4, 0).unwrap());
        assert_eq!((id1.clone(), c1), (id1b, c1b));

        assert!(o.ack("dash", &id1).unwrap());
        assert!(!o.ack("dash", &id1).unwrap(), "double ack is a no-op");
        assert_eq!(o.total_changes(), 2);

        let (id2, c2) = ready(o.next_batch("dash", 4, 0).unwrap());
        assert_eq!(c2.len(), 2);
        assert!(matches!(c2[1], Change::Reminder(_)));
        o.ack("dash", &id2).unwrap();
        assert_eq!(o.next_batch("dash", 4, 0).unwrap(), NextBatch::Empty);
        assert_eq!(o.total_changes(), 0);
    }

    #[test]
    fn failure_backs_off() {
        let mut o = Outbox::open_in_memory().unwrap();
        o.add_target("dash").unwrap();
        o.ingest_health("stepCount", &[steps()], &[], None).unwrap();
        let (id, _) = ready(o.next_batch("dash", 10, 0).unwrap());
        assert_eq!(o.fail("dash", &id, 1_000).unwrap(), 31_000);
        assert_eq!(
            o.next_batch("dash", 10, 2_000).unwrap(),
            NextBatch::Waiting { until_ms: 31_000 }
        );
        let (id_again, _) = ready(o.next_batch("dash", 10, 31_000).unwrap());
        assert_eq!(id, id_again);
        assert_eq!(o.fail("dash", &id, 31_000).unwrap(), 91_000);
    }

    #[test]
    fn slow_target_keeps_data_for_others() {
        let mut o = Outbox::open_in_memory().unwrap();
        o.add_target("dash").unwrap();
        o.add_target("file").unwrap();
        o.ingest_health("stepCount", &[steps()], &[], None).unwrap();
        let (id, _) = ready(o.next_batch("dash", 10, 0).unwrap());
        o.ack("dash", &id).unwrap();
        assert_eq!(o.total_changes(), 1, "file target has not acked yet");
        let (id, c) = ready(o.next_batch("file", 10, 0).unwrap());
        assert_eq!(c.len(), 1);
        o.ack("file", &id).unwrap();
        assert_eq!(o.total_changes(), 0);
    }

    #[test]
    fn removing_target_unblocks_prune() {
        let mut o = Outbox::open_in_memory().unwrap();
        o.add_target("dash").unwrap();
        o.add_target("old").unwrap();
        o.ingest_health("stepCount", &[steps()], &[], None).unwrap();
        let (id, _) = ready(o.next_batch("dash", 10, 0).unwrap());
        o.ack("dash", &id).unwrap();
        o.remove_target("old").unwrap();
        assert_eq!(o.total_changes(), 0);
    }

    #[test]
    fn backoff_caps() {
        assert_eq!(backoff_ms(1), 30_000);
        assert_eq!(backoff_ms(2), 60_000);
        assert_eq!(backoff_ms(50), 6 * 3_600_000);
    }

    #[test]
    fn survives_restart() {
        let path = std::env::temp_dir().join(format!(
            "ahe-outbox-{}-{}.sqlite",
            std::process::id(),
            line!()
        ));
        let p = path.to_str().unwrap();
        let batch_id;
        {
            let mut o = Outbox::open(p).unwrap();
            o.add_target("dash").unwrap();
            o.ingest_health("stepCount", &[steps(), sleep()], &[], Some(b"A1"))
                .unwrap();
            batch_id = ready(o.next_batch("dash", 1, 0).unwrap()).0;
            o.fail("dash", &batch_id, 0).unwrap();
        }
        // App killed and relaunched: anchor, queue and in-flight batch are still there.
        let mut o = Outbox::open(p).unwrap();
        assert_eq!(o.anchor("stepCount").unwrap().as_deref(), Some(&b"A1"[..]));
        assert_eq!(o.pending_count("dash").unwrap(), 2);
        assert_eq!(
            o.next_batch("dash", 1, 0).unwrap(),
            NextBatch::Waiting { until_ms: 30_000 }
        );
        let (again, c) = ready(o.next_batch("dash", 1, 30_000).unwrap());
        assert_eq!(again, batch_id);
        assert_eq!(c, vec![Change::Upsert(steps())]);
        o.ack("dash", &again).unwrap();
        assert_eq!(o.pending_count("dash").unwrap(), 1);
        drop(o);
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{p}{suffix}"));
        }
    }

    #[test]
    fn deletions_are_queued() {
        let mut o = Outbox::open_in_memory().unwrap();
        o.add_target("dash").unwrap();
        let d = Deletion {
            uuid: "u".into(),
            kind: "stepCount".into(),
        };
        assert_eq!(
            o.ingest_health("stepCount", &[], std::slice::from_ref(&d), None)
                .unwrap(),
            1
        );
        let (_, c) = ready(o.next_batch("dash", 10, 0).unwrap());
        assert_eq!(c, vec![Change::Delete(d)]);
    }

    #[test]
    fn unknown_target_is_an_error_not_a_panic() {
        let o = Outbox::open_in_memory().unwrap();
        assert!(o.next_batch("nope", 10, 0).is_err());
    }

    #[test]
    fn ack_with_wrong_batch_id_changes_nothing() {
        let mut o = Outbox::open_in_memory().unwrap();
        o.add_target("dash").unwrap();
        o.ingest_health("stepCount", &[steps()], &[], None).unwrap();
        let (id, _) = ready(o.next_batch("dash", 10, 0).unwrap());
        assert!(!o.ack("dash", "other").unwrap());
        assert_eq!(o.pending_count("dash").unwrap(), 1);
        assert!(o.ack("dash", &id).unwrap());
    }
}
