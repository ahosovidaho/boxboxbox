//! Carrying the data from one server to another: what was learnt on the Mac into the app that
//! runs its own server, and the laps driven there back. The import only adds what is missing –
//! laps, races, tracks, setups – so it can be repeated and used in both directions.
//!
//! The file is gzip with one JSON value per line: a header, then `[path, text]` for every file.
//! Recordings (hundreds of MB) stay where they are.

use crate::strategy::{handling, practice::PracticeSaved, Saved, Strategy};
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use serde::Serialize;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

const HEADER: &str = r#"{"boxboxbox_transfer":1}"#;
/// Merged entry by entry
const MERGED: [&str; 4] = ["practice.json", "strategy.json", "setups.json", "handling.json"];
/// Copied when missing here
const SINGLE: [&str; 2] = ["notebook.json", "coach/training.json"];
const FOLDERS: [&str; 4] = ["strategy-history", "tracks", "references", "perf"];
/// Unpacked size that is certainly not ours
const MAX_BYTES: u64 = 512 << 20;

#[derive(Serialize, Debug, Default, PartialEq)]
pub struct Report {
    /// Practice laps, track layouts, car setups added
    pub laps: usize,
    pub tracks: usize,
    pub setups: usize,
    /// Races in the history, reference laps
    pub races: usize,
    pub references: usize,
    /// Other files (measurements, corners, notes)
    pub files: usize,
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            // Laps captured but not named yet
            if e.file_name() != "pending" {
                walk(&p, out);
            }
        } else if p.extension().is_some_and(|x| x == "json" || x == "csv") {
            out.push(p);
        }
    }
}

pub fn export(root: &Path) -> std::io::Result<Vec<u8>> {
    let mut files: Vec<PathBuf> = MERGED.iter().chain(&SINGLE).map(|f| root.join(f)).filter(|p| p.is_file()).collect();
    for d in FOLDERS {
        let start = files.len();
        walk(&root.join(d), &mut files);
        files[start..].sort();
    }
    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    writeln!(gz, "{HEADER}")?;
    for f in files {
        // A file that disappears or is half written meanwhile is left out
        let (Ok(rel), Ok(text)) = (f.strip_prefix(root), fs::read_to_string(&f)) else { continue };
        let rel = rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
        serde_json::to_writer(&mut gz, &(rel, text))?;
        gz.write_all(b"\n")?;
    }
    gz.finish()
}

/// Only files the export writes, never outside the data folder.
fn allowed(rel: &str) -> bool {
    let p = Path::new(rel);
    let plain = p.components().all(|c| matches!(c, Component::Normal(_))) && !rel.contains('\\') && !rel.contains(':');
    let first = rel.split('/').next().unwrap_or_default();
    let kind = p.extension().is_some_and(|x| x == "json" || x == "csv");
    plain && kind && (MERGED.contains(&rel) || SINGLE.contains(&rel) || (rel.contains('/') && FOLDERS.contains(&first)))
}

pub fn import(root: &Path, strategy: &Mutex<Strategy>, gz: &[u8]) -> Result<Report, String> {
    let bad = || "Soubor není přenos dat BOXBOXBOX.".to_string();
    // Everything is read before anything is written: a broken transfer changes nothing
    let mut lines = BufReader::new(GzDecoder::new(gz).take(MAX_BYTES)).lines();
    if lines.next().and_then(Result::ok).as_deref() != Some(HEADER) {
        return Err(bad());
    }
    let mut files: Vec<(String, String)> = vec![];
    for l in lines {
        let l = l.map_err(|_| "Přenos je neúplný, zkus to znovu.".to_string())?;
        let (rel, text): (String, String) = serde_json::from_str(&l).map_err(|_| bad())?;
        if !allowed(&rel) {
            return Err(format!("Nečekaný soubor v přenosu: {rel}"));
        }
        // An unreadable file must not pass for an empty one
        if rel.ends_with(".json") && serde_json::from_str::<serde::de::IgnoredAny>(&text).is_err() {
            continue;
        }
        files.push((rel, text));
    }

    let mut r = Report::default();
    {
        let mut st = strategy.lock().unwrap_or_else(|e| e.into_inner());
        backup(root)?;
        for (rel, text) in files.iter().filter(|(rel, _)| MERGED.contains(&rel.as_str())) {
            match rel.as_str() {
                "practice.json" => {
                    if let Ok(p) = serde_json::from_str::<PracticeSaved>(text) {
                        (r.laps, r.tracks) = st.practice.merge(p);
                    }
                }
                "strategy.json" => {
                    if let Ok(s) = serde_json::from_str::<Saved>(text) {
                        st.merge_learnt(s);
                    }
                }
                "setups.json" => r.setups = st.setups.merge(text),
                _ => {
                    if let Ok(l) = serde_json::from_str::<Vec<handling::LapStats>>(text) {
                        st.handling.merge(l);
                    }
                }
            }
        }
        st.data_added();
    }
    for (rel, text) in files.iter().filter(|(rel, _)| !MERGED.contains(&rel.as_str())) {
        let to = root.join(rel);
        if to.exists() {
            continue;
        }
        let write = || {
            fs::create_dir_all(to.parent().unwrap_or(root))?;
            let tmp = to.with_extension("transfer");
            fs::write(&tmp, text)?;
            fs::rename(&tmp, &to)
        };
        write().map_err(|e| format!("{rel}: {e}"))?;
        match rel.split('/').next() {
            Some("strategy-history") => r.races += 1,
            Some("references") if rel.ends_with(".json") => r.references += 1,
            _ => r.files += 1,
        }
    }
    Ok(r)
}

/// The merged files as they were, into `zalohy/` (the last three imports).
fn backup(root: &Path) -> Result<(), String> {
    let all = root.join("zalohy");
    let dir = all.join(chrono::Local::now().format("%Y-%m-%d_%H-%M-%S").to_string());
    for f in MERGED {
        let from = root.join(f);
        if from.is_file() {
            fs::create_dir_all(&dir).and_then(|_| fs::copy(&from, dir.join(f))).map_err(|e| format!("Zálohu {f} nejde uložit: {e}"))?;
        }
    }
    let mut old: Vec<PathBuf> = fs::read_dir(&all).into_iter().flatten().flatten().map(|e| e.path()).collect();
    old.sort();
    for d in old.iter().rev().skip(3) {
        let _ = fs::remove_dir_all(d);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::practice::{PracticeLap, Shape};
    use crate::strategy::Race;

    fn lap(at: &str, ms: i32) -> PracticeLap {
        PracticeLap {
            at: at.into(),
            car: 1,
            track: "Spa".into(),
            compound: "RS".into(),
            ms,
            clean: true,
            counted: true,
            ..Default::default()
        }
    }

    #[test]
    fn both_ways_and_again() {
        let base = std::env::temp_dir().join(format!("bbb-transfer-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (mac, phone) = (base.join("mac"), base.join("phone"));
        fs::create_dir_all(mac.join("strategy-history")).unwrap();
        fs::create_dir_all(mac.join("references/pending")).unwrap();
        fs::write(mac.join("strategy-history/a.json"), "{}").unwrap();
        fs::write(mac.join("references/pending/x.json"), "{}").unwrap();
        fs::write(mac.join("config.toml"), "ps5_ip = \"1.2.3.4\"").unwrap();
        let mut m = Strategy::load(Some(mac.join("strategy.json")));
        m.practice.saved.laps = vec![lap("2026-12-19 10:00", 131_000), lap("2026-12-19 10:03", 130_500)];
        m.practice.saved.shapes = vec![Shape { track: "Spa".into(), pts: vec![[0.0, 0.0]], length_m: 7000.0, course: None }];
        m.practice.saved.track = "Spa".into();
        m.practice.save();
        m.saved.race = Some(Race { name: "Spa".into(), ..Default::default() });
        m.saved.calibration.insert("pit|spa".into(), 21.5);
        m.save();
        let m = Mutex::new(m);

        let p = Mutex::new(Strategy::load(Some(phone.join("strategy.json"))));
        let r = import(&phone, &p, &export(&mac).unwrap()).unwrap();
        assert_eq!((r.laps, r.tracks, r.races), (2, 1, 1));
        assert!(!phone.join("references/pending").exists() && !phone.join("config.toml").exists());
        {
            let mut s = p.lock().unwrap();
            assert_eq!(s.practice.saved.track, "Spa");
            assert_eq!(s.saved.race.as_ref().map(|r| r.name.as_str()), Some("Spa"));
            assert_eq!(s.saved.calibration.get("pit|spa"), Some(&21.5));
            // A lap driven with the phone, and one marked as not counting there
            s.practice.saved.laps.push(lap("2026-12-22 20:00", 129_000));
            s.practice.saved.laps[0].counted = false;
            s.practice.save();
        }
        // The same again adds nothing and keeps the mark
        assert_eq!(import(&phone, &p, &export(&mac).unwrap()).unwrap(), Report::default());
        assert!(!p.lock().unwrap().practice.saved.laps[0].counted);
        // Back to the Mac: only the new lap
        let r = import(&mac, &m, &export(&phone).unwrap()).unwrap();
        assert_eq!((r.laps, r.races), (1, 0));
        assert_eq!(m.lock().unwrap().practice.saved.laps.last().map(|l| l.ms), Some(129_000));
        assert!(mac.join("zalohy").exists(), "backup");
        assert_eq!(Strategy::load(Some(mac.join("strategy.json"))).practice.saved.laps.len(), 3, "on disk");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn foreign_and_broken_files_change_nothing() {
        for bad in [
            "../x.json",
            "/etc/x.json",
            "tracks/../../x.json",
            "config.toml",
            "recordings/a/x.csv",
            "tracks",
            "perf\\..\\x.json",
            "c:/x.json",
        ] {
            assert!(!allowed(bad), "{bad}");
        }
        assert!(allowed("tracks/spa.corners.json") && allowed("references/spa/a.csv"));
        let dir = std::env::temp_dir().join(format!("bbb-transfer-bad-{}", std::process::id()));
        let s = Mutex::new(Strategy::load(Some(dir.join("strategy.json"))));
        assert!(import(&dir, &s, b"nonsense").is_err());
        let mut gz = GzEncoder::new(Vec::new(), Compression::default());
        writeln!(gz, "{HEADER}\n[\"tracks/a.json\",\"{{}}\"]\n[\"../b.json\",\"{{}}\"]").unwrap();
        let whole = gz.finish().unwrap();
        assert!(import(&dir, &s, &whole).is_err());
        assert!(import(&dir, &s, &whole[..whole.len() / 2]).is_err());
        assert!(!dir.join("tracks").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
