//! Pairing payload shown as QR code by the dashboard.
//!
//! Format: `ahexport://pair?url=<pct-encoded>&token=<token>&fp=<sha256 hex>&name=<label>`
//! `fp` is the SHA-256 of the server's DER certificate; the app pins it.

use crate::error::{ExportError, Result};

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Pairing {
    pub url: String,
    pub token: String,
    /// Lowercase hex, 64 chars. `None` only for plain `http://` URLs.
    pub cert_sha256: Option<String>,
    pub name: String,
}

pub fn parse_pairing(payload: &str) -> Result<Pairing> {
    let invalid = |m: &str| ExportError::Invalid { msg: m.to_owned() };
    let query = payload
        .strip_prefix("ahexport://pair?")
        .ok_or_else(|| invalid("not an apple-health-export pairing code"))?;
    let (mut url, mut token, mut fp, mut name) = (None, None, None, None);
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let v = percent_decode(v).ok_or_else(|| invalid("bad percent-encoding"))?;
        match k {
            "url" => url = Some(v),
            "token" => token = Some(v),
            "fp" => fp = Some(v.to_ascii_lowercase().replace(':', "")),
            "name" => name = Some(v),
            _ => {}
        }
    }
    let url = url.ok_or_else(|| invalid("missing url"))?;
    let token = token
        .filter(|t| t.len() >= 32)
        .ok_or_else(|| invalid("missing or short token"))?;
    let https = url.starts_with("https://");
    if !https && !url.starts_with("http://") {
        return Err(invalid("url must be http(s)"));
    }
    if let Some(f) = &fp {
        if f.len() != 64 || !f.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(invalid("fp must be a SHA-256 hex digest"));
        }
    } else if https {
        return Err(invalid("https pairing needs a certificate fingerprint"));
    }
    Ok(Pairing {
        url,
        token,
        cert_sha256: fp,
        name: name.unwrap_or_else(|| "Dashboard".into()),
    })
}

fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' => {
                let h = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
                out.push(u8::from_str_radix(h, 16).ok()?);
                i += 3;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN: &str = "tok_0123456789abcdef0123456789abcdef";
    const FP: &str = "AB:CD:EF:01:23:45:67:89:AB:CD:EF:01:23:45:67:89:AB:CD:EF:01:23:45:67:89:AB:CD:EF:01:23:45:67:89";

    #[test]
    fn parses_https_with_fingerprint() {
        let p = parse_pairing(&format!(
            "ahexport://pair?url=https%3A%2F%2F192.168.178.20%3A8443%2Fapi%2Fhealth&token={TOKEN}&fp={FP}&name=Life+Dashboard"
        ))
        .unwrap();
        assert_eq!(p.url, "https://192.168.178.20:8443/api/health");
        assert_eq!(p.cert_sha256.unwrap(), "abcdef0123456789".repeat(4));
        assert_eq!(p.name, "Life Dashboard");
    }

    #[test]
    fn rejects_bad_input() {
        assert!(parse_pairing("https://evil").is_err());
        assert!(parse_pairing(&format!("ahexport://pair?url=https://x&token={TOKEN}")).is_err());
        assert!(parse_pairing("ahexport://pair?url=http://x&token=short").is_err());
        assert!(parse_pairing(&format!("ahexport://pair?url=ftp://x&token={TOKEN}")).is_err());
        assert!(
            parse_pairing(&format!(
                "ahexport://pair?url=https://x&token={TOKEN}&fp=zz"
            ))
            .is_err()
        );
    }

    #[test]
    fn plain_http_without_fp_is_allowed() {
        let p = parse_pairing(&format!(
            "ahexport://pair?url=http://192.168.178.20:8080/ingest&token={TOKEN}"
        ))
        .unwrap();
        assert_eq!(p.cert_sha256, None);
    }

    #[test]
    fn dashboard_code_format() {
        // Exact format the reference dashboard emits (plain http, no fingerprint).
        let token = "0123456789abcdef".repeat(4);
        let p = parse_pairing(&format!(
            "ahexport://pair?url=http%3A%2F%2F192.168.178.20%3A8088%2Fapi%2Fhealth%2Fingest&token={token}&name=Life+Dashboard"
        ))
        .unwrap();
        assert_eq!(p.url, "http://192.168.178.20:8088/api/health/ingest");
        assert_eq!(p.token, token);
        assert_eq!(p.cert_sha256, None);
    }

    #[test]
    fn name_defaults_and_space_encodings() {
        let t = "0123456789abcdef".repeat(4);
        let p = parse_pairing(&format!("ahexport://pair?url=http://h/i&token={t}")).unwrap();
        assert_eq!(p.name, "Dashboard");
        let p = parse_pairing(&format!(
            "ahexport://pair?url=http://h/i&token={t}&name=A%20B"
        ))
        .unwrap();
        assert_eq!(p.name, "A B");
        assert!(
            parse_pairing(&format!(
                "ahexport://pair?url=http://h/i&token={t}&name=%G1"
            ))
            .is_err()
        );
        assert!(
            parse_pairing(&format!("ahexport://pair?url=http://h/i&token={t}&name=%2")).is_err()
        );
    }
}
