//! the session log: who was active in a store and when, also without a
//! timer. One file per month and machine, `<store>/log/YYYY-MM-<host>.jsonl`,
//! so two machines never write the same file and sync never conflicts.
//! Lines are only appended. `kind` says what the activity was: `cake` (the
//! form or dashboard open), or what a harness adapter reports, e.g. `chat`
//! or `agent`; `item` is set while a task's timer ran meanwhile.

use chrono::{Local, TimeZone};
use serde::{Deserialize, Serialize};
use std::error::Error;
use std::io::Write;
use std::path::{Path, PathBuf};

/// a pause longer than this ends a stretch of activity
pub const GAP: i64 = 15 * 60;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Line {
    /// unix seconds, RFC 3339 in the file
    #[serde(with = "rfc3339")]
    pub start: i64,
    #[serde(with = "rfc3339")]
    pub end: i64,
    pub who: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
}

impl Line {
    pub fn new(start: i64, end: i64, who: &str, kind: &str) -> Line {
        Line {
            start,
            end,
            who: who.to_string(),
            kind: kind.to_string(),
            session: None,
            item: None,
        }
    }
}

/// unix seconds as RFC 3339 text
mod rfc3339 {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(t: &i64, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&crate::util::format_timestamp(*t))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
        let s = String::deserialize(d)?;
        crate::util::parse_timestamp(&s).map_err(|e| serde::de::Error::custom(e.message))
    }
}

/// this machine's name for the file name, `host` if unknown
pub fn host() -> String {
    let mut buf = [0u8; 256];
    // SAFETY: the buffer is valid for its length; gethostname terminates
    // the name with a 0 byte when it fits
    let ok = unsafe { libc::gethostname(buf.as_mut_ptr() as *mut libc::c_char, buf.len()) } == 0;
    let name: String = if ok {
        String::from_utf8_lossy(&buf[..buf.iter().position(|b| *b == 0).unwrap_or(0)]).to_string()
    } else {
        String::new()
    };
    let name: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    if name.is_empty() { "host".into() } else { name }
}

fn dir(root: &Path) -> PathBuf {
    root.join("log")
}

/// the file of the month `at` falls in, on this machine
pub fn file(root: &Path, at: i64) -> PathBuf {
    let month = Local.timestamp_opt(at, 0).single().map_or("0000-00".into(), |t| t.format("%Y-%m").to_string());
    dir(root).join(format!("{}-{}.jsonl", month, host()))
}

/// appends `lines` (each to the file of its start month); returns the files
pub fn append(root: &Path, lines: &[Line]) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let mut files: Vec<PathBuf> = vec![];
    for line in lines {
        let path = file(root, line.start);
        std::fs::create_dir_all(path.parent().unwrap())?;
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&path)?;
        writeln!(f, "{}", serde_json::to_string(line)?)?;
        if !files.contains(&path) {
            files.push(path);
        }
    }
    Ok(files)
}

/// every line of every machine that overlaps [from, to], by start;
/// unreadable lines are left out
pub fn read(root: &Path, from: i64, to: i64) -> Vec<Line> {
    let Ok(entries) = std::fs::read_dir(dir(root)) else { return vec![] };
    let mut out = vec![];
    for e in entries.flatten() {
        let path = e.path();
        if path.extension().is_none_or(|x| x != "jsonl") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        for l in text.lines() {
            let Ok(line) = serde_json::from_str::<Line>(l) else { continue };
            if line.start <= to && line.end >= from {
                out.push(line);
            }
        }
    }
    out.sort_by_key(|l| l.start);
    out
}

/// activity stretches from moments of activity (sorted or not): moments
/// closer than GAP join; `after` is where the last stretch ended, a first
/// moment within GAP of it continues from there (the pause in between counts)
pub fn stretches(times: &[i64], after: Option<i64>) -> Vec<(i64, i64)> {
    let mut times = times.to_vec();
    times.sort();
    let mut out: Vec<(i64, i64)> = vec![];
    for t in times {
        match out.last_mut() {
            Some((_, e)) if t - *e <= GAP => *e = (*e).max(t),
            _ => match after {
                Some(a) if out.is_empty() && t >= a && t - a <= GAP => out.push((a, t)),
                _ => out.push((t, t)),
            },
        }
    }
    out.retain(|(s, e)| e > s);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util;

    #[test]
    fn stretches_join_close_moments_and_continue_after_the_last() {
        let m = 60;
        assert_eq!(stretches(&[0, 5 * m, 10 * m, 40 * m, 41 * m], None), vec![(0, 10 * m), (40 * m, 41 * m)]);
        // a single moment is no stretch
        assert_eq!(stretches(&[0], None), vec![]);
        // the last stretch ended at 0: 10 min later continues it, 20 does not
        assert_eq!(stretches(&[10 * m, 12 * m], Some(0)), vec![(0, 12 * m)]);
        assert_eq!(stretches(&[20 * m, 22 * m], Some(0)), vec![(20 * m, 22 * m)]);
    }

    #[test]
    fn lines_go_to_the_month_file_and_read_back_by_overlap() {
        let dir = tempfile::tempdir().unwrap();
        let start = util::parse_timestamp("2026-11-15T09:00:00+01:00").unwrap();
        let mut l = Line::new(start, start + 3600, "jul", "chat");
        l.item = Some("x".into());
        let files = append(dir.path(), &[l.clone(), Line::new(start + 7200, start + 7300, "jul", "cake")]).unwrap();
        assert_eq!(files.len(), 1);
        assert!(files[0].file_name().unwrap().to_string_lossy().starts_with("2026-11-"));
        assert_eq!(read(dir.path(), start + 1800, start + 1900), vec![l]);
        assert_eq!(read(dir.path(), start, start + 8000).len(), 2);
        let text = std::fs::read_to_string(&files[0]).unwrap();
        assert!(text.contains(&format!("\"start\":\"{}\"", util::format_timestamp(start))), "{}", text);
    }

    #[test]
    fn read_sorts_by_time_across_offsets_and_drops_bad_lines() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("log")).unwrap();
        // 09:30 in Berlin is before 09:00 in London as text, after it in time
        let lines = [
            r#"{"start":"2026-11-15T09:30:00+01:00","end":"2026-11-15T09:40:00+01:00","who":"a","kind":"chat"}"#,
            r#"{"start":"2026-11-15T09:00:00+00:00","end":"2026-11-15T09:10:00+00:00","who":"b","kind":"chat"}"#,
            r#"{"start":"yesterday","end":"2026-11-15T09:10:00+00:00","who":"c","kind":"chat"}"#,
        ];
        std::fs::write(dir.path().join("log/2026-11-x.jsonl"), lines.join("\n")).unwrap();
        let who: Vec<String> = read(dir.path(), 0, i64::MAX).into_iter().map(|l| l.who).collect();
        assert_eq!(who, ["a", "b"]);
    }
}
