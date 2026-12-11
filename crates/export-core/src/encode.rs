//! Encoders for file and push formats.

use crate::model::{Batch, Sample, WireSample};

/// Pretty JSON of a whole batch (dashboard/webhook body uses the compact form).
pub fn batch_json(batch: &Batch) -> Vec<u8> {
    serde_json::to_vec(batch).expect("batch is always serializable")
}

/// One JSON object per line; good for large file exports and `jq`.
pub fn ndjson(samples: &[Sample]) -> String {
    let mut out = String::new();
    for s in samples {
        out.push_str(&serde_json::to_string(&WireSample::from(s)).expect("serializable"));
        out.push('\n');
    }
    out
}

pub const CSV_HEADER: &str = "uuid,type,start,end,value,unit,category,source,device";

/// RFC 4180 CSV with a fixed column set (metadata is left out).
pub fn csv(samples: &[Sample]) -> String {
    let mut out = String::from(CSV_HEADER);
    out.push_str("\r\n");
    for s in samples {
        let w = WireSample::from(s);
        let cols = [
            w.uuid,
            w.kind,
            w.start,
            w.end,
            w.value.map(|v| v.to_string()).unwrap_or_default(),
            w.unit.unwrap_or_default(),
            w.category.map(|v| v.to_string()).unwrap_or_default(),
            w.source,
            w.device.unwrap_or_default(),
        ];
        let line: Vec<String> = cols.iter().map(|c| csv_field(c)).collect();
        out.push_str(&line.join(","));
        out.push_str("\r\n");
    }
    out
}

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_owned()
    }
}

/// InfluxDB line protocol with millisecond precision (`precision=ms` on the write URL).
/// Samples without a numeric value or category are skipped.
pub fn influx_lines(samples: &[Sample]) -> String {
    let mut out = String::new();
    for s in samples {
        let mut fields = vec![];
        if let Some(v) = s.value
            && v.is_finite()
        {
            fields.push(format!("value={v}"));
        }
        if let Some(c) = s.category {
            fields.push(format!("category={c}i"));
        }
        if fields.is_empty() {
            continue;
        }
        let duration = s.end_ms - s.start_ms;
        fields.push(format!("duration_ms={duration}i"));
        let mut line = escape_measurement(&s.kind);
        line.push_str(",source=");
        line.push_str(&escape_tag(&s.source));
        if let Some(u) = &s.unit {
            line.push_str(",unit=");
            line.push_str(&escape_tag(u));
        }
        if let Some(d) = &s.device {
            line.push_str(",device=");
            line.push_str(&escape_tag(d));
        }
        line.push(' ');
        line.push_str(&fields.join(","));
        line.push(' ');
        line.push_str(&s.start_ms.to_string());
        out.push_str(&line);
        out.push('\n');
    }
    out
}

fn escape_measurement(s: &str) -> String {
    s.replace(',', "\\,").replace(' ', "\\ ")
}

fn escape_tag(s: &str) -> String {
    let s = s
        .replace(',', "\\,")
        .replace('=', "\\=")
        .replace(' ', "\\ ");
    if s.is_empty() { "unknown".into() } else { s }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdata::*;

    #[test]
    fn csv_quotes_and_header() {
        let mut s = steps();
        s.source = "Alex \"Watch\", v2".into();
        let out = csv(&[s]);
        let mut lines = out.split("\r\n");
        assert_eq!(lines.next(), Some(CSV_HEADER));
        assert_eq!(
            lines.next(),
            Some(
                "00000000-0000-4000-8000-000000000001,stepCount,2026-12-07T08:00:00.000Z,\
                 2026-12-07T09:00:00.000Z,1234,count,,\"Alex \"\"Watch\"\", v2\",Watch"
            )
        );
    }

    #[test]
    fn ndjson_one_line_per_sample() {
        let out = ndjson(&[steps(), sleep()]);
        assert_eq!(out.lines().count(), 2);
        let v: serde_json::Value = serde_json::from_str(out.lines().nth(1).unwrap()).unwrap();
        assert_eq!(v["type"], "sleepAnalysis");
        assert_eq!(v["category"], 4);
        assert!(v.get("value").is_none());
    }

    #[test]
    fn influx_escaping_and_skip() {
        let mut s = steps();
        s.source = "Apple Watch, Alex".into();
        let mut w = steps();
        w.value = None;
        let out = influx_lines(&[s, w, sleep()]);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(
            lines[0],
            "stepCount,source=Apple\\ Watch\\,\\ Alex,unit=count,device=Watch \
             value=1234,duration_ms=3600000i 1796630400000"
        );
        assert!(lines[1].starts_with("sleepAnalysis,source=iPhone category=4i,"));
    }

    #[test]
    fn csv_quotes_newlines() {
        let mut s = steps();
        s.source = "a\nb".into();
        assert!(csv(&[s]).contains(",\"a\nb\","));
    }

    #[test]
    fn influx_skips_non_finite_values() {
        let mut s = steps();
        s.value = Some(f64::NAN);
        assert_eq!(influx_lines(&[s]), "");
    }

    #[test]
    fn influx_negative_and_fraction() {
        let mut s = steps();
        s.kind = "stateOfMind".into();
        s.value = Some(-0.25);
        s.unit = None;
        s.device = None;
        assert_eq!(
            influx_lines(&[s]),
            "stateOfMind,source=Watch value=-0.25,duration_ms=3600000i 1796630400000\n"
        );
    }
}
