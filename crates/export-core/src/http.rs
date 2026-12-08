//! Sans-IO HTTP: Rust builds the request and judges the response, Swift's `URLSession`
//! sends it (it handles background time, Wi-Fi changes and the local-network prompt).

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

use crate::encode;
use crate::model::{Batch, Change, Sample};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum TargetKind {
    /// Own life dashboard: JSON batch, bearer token, pinned certificate.
    Dashboard,
    /// Any URL: JSON batch, optional HMAC-SHA256 signature.
    Webhook,
    /// InfluxDB v2 write API (`.../api/v2/write?org=..&bucket=..&precision=ms`).
    Influx,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct TargetConfig {
    pub id: String,
    pub kind: TargetKind,
    pub url: String,
    pub cert_sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Header {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct HttpRequest {
    pub method: String,
    pub url: String,
    pub headers: Vec<Header>,
    pub body: Vec<u8>,
    /// If set, Swift must reject any server certificate with another SHA-256.
    pub pinned_cert_sha256: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum Outcome {
    /// 2xx: acknowledge the batch.
    Delivered,
    /// Network error, timeout, 408/425/429/5xx: retry later with backoff.
    Retry,
    /// 401/403: token wrong or revoked; user must re-pair. Retries continue slowly.
    AuthFailed,
    /// Other 4xx: receiver rejects the payload. Shown to the user; retried with backoff.
    Rejected,
}

/// Status 0 means the request never got a response (network error).
pub fn classify(status: u16) -> Outcome {
    match status {
        200..=299 => Outcome::Delivered,
        401 | 403 => Outcome::AuthFailed,
        0 | 408 | 425 | 429 | 500..=599 => Outcome::Retry,
        _ => Outcome::Rejected,
    }
}

/// Builds the request for one batch. `None` = nothing this target can use
/// (e.g. only deletions for Influx); the caller should ack the batch directly.
pub fn build_request(
    target: &TargetConfig,
    device_id: &str,
    batch_id: &str,
    changes: &[Change],
    now_ms: i64,
    secret: Option<&str>,
) -> Option<HttpRequest> {
    let h = |n: &str, v: &str| Header {
        name: n.to_owned(),
        value: v.to_owned(),
    };
    let mut headers = vec![h("Idempotency-Key", batch_id)];
    let body = match target.kind {
        TargetKind::Dashboard | TargetKind::Webhook => {
            let batch = Batch::from_changes(device_id, batch_id, now_ms, changes);
            headers.push(h("Content-Type", "application/json"));
            encode::batch_json(&batch)
        }
        TargetKind::Influx => {
            let samples: Vec<Sample> = changes
                .iter()
                .filter_map(|c| match c {
                    Change::Upsert(s) => Some(s.clone()),
                    _ => None,
                })
                .collect();
            let lines = encode::influx_lines(&samples);
            if lines.is_empty() {
                return None;
            }
            headers.push(h("Content-Type", "text/plain; charset=utf-8"));
            lines.into_bytes()
        }
    };
    if let Some(secret) = secret {
        match target.kind {
            TargetKind::Dashboard => headers.push(h("Authorization", &format!("Bearer {secret}"))),
            TargetKind::Influx => headers.push(h("Authorization", &format!("Token {secret}"))),
            TargetKind::Webhook => {
                let ts = (now_ms / 1000).to_string();
                headers.push(h("X-Timestamp", &ts));
                headers.push(h(
                    "X-Signature",
                    &format!("sha256={}", sign(secret, &ts, &body)),
                ));
            }
        }
    }
    Some(HttpRequest {
        method: "POST".into(),
        url: target.url.clone(),
        headers,
        body,
        pinned_cert_sha256: target.cert_sha256.clone(),
    })
}

/// `hex(HMAC-SHA256(secret, "<timestamp>.<body>"))`, verifiable by any receiver.
pub fn sign(secret: &str, timestamp: &str, body: &[u8]) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("any key length");
    mac.update(timestamp.as_bytes());
    mac.update(b".");
    mac.update(body);
    hex(&mac.finalize().into_bytes())
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Deletion;
    use crate::testdata::*;

    fn target(kind: TargetKind) -> TargetConfig {
        TargetConfig {
            id: "t".into(),
            kind,
            url: "https://192.168.178.20:8443/api/health".into(),
            cert_sha256: Some("00".repeat(32)),
        }
    }

    fn header<'a>(r: &'a HttpRequest, n: &str) -> Option<&'a str> {
        r.headers
            .iter()
            .find(|h| h.name == n)
            .map(|h| h.value.as_str())
    }

    #[test]
    fn dashboard_request() {
        let changes = [
            Change::Upsert(steps()),
            Change::Delete(Deletion {
                uuid: "x".into(),
                kind: "stepCount".into(),
            }),
            Change::Reminder(reminder()),
        ];
        let r = build_request(
            &target(TargetKind::Dashboard),
            "dev1",
            "b1",
            &changes,
            T0,
            Some("s3cret"),
        )
        .unwrap();
        assert_eq!(header(&r, "Authorization"), Some("Bearer s3cret"));
        assert_eq!(header(&r, "Idempotency-Key"), Some("b1"));
        assert_eq!(r.pinned_cert_sha256.as_deref(), Some(&*"00".repeat(32)));
        let v: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
        assert_eq!(v["schema"], 1);
        assert_eq!(v["batch_id"], "b1");
        assert_eq!(v["samples"][0]["type"], "stepCount");
        assert_eq!(v["samples"][0]["start"], "2026-12-07T08:00:00.000Z");
        assert_eq!(v["deleted"][0]["uuid"], "x");
        assert_eq!(v["reminders"][0]["title"], "Testeintrag");
    }

    #[test]
    fn webhook_signature_matches_rfc4231_style_vector() {
        // Known HMAC-SHA256 vector: key "key", message "The quick brown fox jumps over the lazy dog".
        let mut mac = Hmac::<Sha256>::new_from_slice(b"key").unwrap();
        mac.update(b"The quick brown fox jumps over the lazy dog");
        assert_eq!(
            hex(&mac.finalize().into_bytes()),
            "f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8"
        );
        let r = build_request(
            &target(TargetKind::Webhook),
            "d",
            "b",
            &[Change::Upsert(steps())],
            T0,
            Some("k"),
        )
        .unwrap();
        let ts = header(&r, "X-Timestamp").unwrap();
        assert_eq!(
            header(&r, "X-Signature").unwrap(),
            format!("sha256={}", sign("k", ts, &r.body))
        );
        assert!(header(&r, "Authorization").is_none());
    }

    #[test]
    fn influx_skips_batches_without_values() {
        let del = [Change::Delete(Deletion {
            uuid: "x".into(),
            kind: "k".into(),
        })];
        assert!(
            build_request(&target(TargetKind::Influx), "d", "b", &del, T0, Some("t")).is_none()
        );
        let r = build_request(
            &target(TargetKind::Influx),
            "d",
            "b",
            &[Change::Upsert(steps())],
            T0,
            Some("t"),
        )
        .unwrap();
        assert_eq!(header(&r, "Authorization"), Some("Token t"));
        assert!(String::from_utf8(r.body).unwrap().starts_with("stepCount,"));
    }

    #[test]
    fn mood_and_medication_wire_format() {
        // Contract with the life dashboard (README, section Gesundheit).
        let changes = [
            Change::Upsert(state_of_mind()),
            Change::Upsert(dose_taken()),
        ];
        let r =
            build_request(&target(TargetKind::Dashboard), "d", "b", &changes, T0, None).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
        let mood = &v["samples"][0];
        assert_eq!(mood["type"], "stateOfMind");
        assert_eq!(mood["value"], -0.25);
        assert_eq!(mood["meta"]["labels"], "stressed,drained");
        assert_eq!(mood["meta"]["kind"], "momentary");
        let dose = &v["samples"][1];
        assert_eq!(dose["type"], "medicationDoseEvent");
        assert_eq!(dose["meta"]["medication"], "Testmedikament");
        assert_eq!(dose["meta"]["status"], "taken");
    }

    #[test]
    fn classification() {
        assert_eq!(classify(204), Outcome::Delivered);
        assert_eq!(classify(0), Outcome::Retry);
        assert_eq!(classify(503), Outcome::Retry);
        assert_eq!(classify(429), Outcome::Retry);
        assert_eq!(classify(401), Outcome::AuthFailed);
        assert_eq!(classify(422), Outcome::Rejected);
        // Life dashboard contract: 200 ok, 400 broken batch, 401 re-pair, 503 locked.
        assert_eq!(classify(200), Outcome::Delivered);
        assert_eq!(classify(400), Outcome::Rejected);
        assert_eq!(classify(401), Outcome::AuthFailed);
        assert_eq!(classify(503), Outcome::Retry);
    }
}
