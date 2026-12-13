//! Moving everything stored under a track name to another track ("this was not Dragon Trail,
//! it was Interlagos"): the stored layout, practice laps and tyre life, handling, calibration,
//! and the track named in the files of the coach, performance measurements, references and
//! notes. Run from the Trať page while the server runs (13 Dec: the same by hand took a stopped
//! server and seven files).
//!
//! When the target track already has a stored layout, the source layout is dropped and its laps
//! join the target's; otherwise the source layout is renamed (and given the catalogue layout of
//! the new name, when the name is one).

use super::practice::track_key;
use super::Strategy;
use serde_json::Value;
use std::fs;
use std::path::Path;

/// What moved, for the message to the driver.
#[derive(Default, Debug, PartialEq)]
pub struct Moved {
    pub name: String,
    pub merged: bool,
    pub practice_laps: usize,
    pub handling_laps: usize,
    pub keys: usize,
    pub files: usize,
}

impl Moved {
    pub fn text(&self, from: &str) -> String {
        format!(
            "„{from}“ je teď „{}“{}. Přesunuto – tréninková kola: {}, jízdní chování: {}, kalibrace: {}, soubory: {}.",
            self.name,
            if self.merged { " (spojeno s už uloženou tratí)" } else { "" },
            self.practice_laps,
            self.handling_laps,
            self.keys,
            self.files
        )
    }
}

/// Renames the stored track `from` to `to` in memory (saved at once) and in the files under
/// `root` (the data folder) and `recordings`.
pub fn rename_track(st: &mut Strategy, root: &Path, recordings: &Path, from: &str, to: &str) -> Result<Moved, String> {
    let (from, to) = (from.trim(), to.trim());
    let old = track_key(from);
    if to.is_empty() {
        return Err("Napiš, jaká je to trať.".into());
    }
    let src = st.practice.saved.shapes.iter().position(|s| track_key(&s.track) == old).ok_or("Trať není uložená.")?;
    let from = st.practice.saved.shapes[src].track.clone();
    let name = st.practice.canonical(to);
    let new = track_key(&name);
    if new == old {
        return Err("To je pořád stejná trať.".into());
    }
    let mut m = Moved { name: name.clone(), ..Default::default() };

    // Stored layout
    if st.practice.saved.shapes.iter().any(|s| track_key(&s.track) == new) {
        st.practice.saved.shapes.remove(src);
        m.merged = true;
    } else {
        let s = &mut st.practice.saved.shapes[src];
        s.track = name.clone();
        s.course = super::courses::by_name(&name).map(|c| c.id);
    }
    // Practice laps, practice track, tyre life
    for l in st.practice.saved.laps.iter_mut().filter(|l| track_key(&l.track) == old) {
        l.track = name.clone();
        m.practice_laps += 1;
    }
    if track_key(&st.practice.saved.track) == old {
        st.practice.saved.track = name.clone();
    }
    st.practice.layout_warning = None;
    st.practice.saved.life =
        std::mem::take(&mut st.practice.saved.life).into_iter().map(|(k, v)| (rekey(&k, &old, &name, &mut m.keys), v)).collect();
    st.practice.save();
    // Handling
    m.handling_laps = st.handling.rename_track(&old, &name);
    // Calibration and pit samples ("deg|car|key|…", "fuelk|car|key", "pit|Name")
    let saved = &mut st.saved;
    saved.calibration = std::mem::take(&mut saved.calibration).into_iter().map(|(k, v)| (rekey(&k, &old, &name, &mut m.keys), v)).collect();
    saved.pit_samples = std::mem::take(&mut saved.pit_samples).into_iter().map(|(k, v)| (rekey(&k, &old, &name, &mut m.keys), v)).collect();
    st.save();

    m.files = rename_in_files(root, recordings, &old, &name);
    eprintln!("track renamed: {from} -> {name} ({m:?})");
    Ok(m)
}

/// A calibration key with a part naming the old track (its key or its name) named anew: a part
/// that was a key stays a key, a name becomes the new name.
fn rekey(key: &str, old: &str, name: &str, n: &mut usize) -> String {
    let mut hit = false;
    let parts: Vec<String> = key
        .split('|')
        .map(|p| {
            if track_key(p) != old {
                return p.to_string();
            }
            hit = true;
            if p == old {
                track_key(name)
            } else {
                name.to_string()
            }
        })
        .collect();
    if hit {
        *n += 1;
    }
    parts.join("|")
}

/// "track" fields naming the old track, at any depth: renamed. Returns the number changed.
fn retrack(v: &mut Value, old: &str, name: &str) -> usize {
    match v {
        Value::Object(map) => {
            let mut n = 0;
            for (k, x) in map.iter_mut() {
                if k == "track" && x.as_str().is_some_and(|t| track_key(t) == old) {
                    *x = Value::String(name.to_string());
                    n += 1;
                } else {
                    n += retrack(x, old, name);
                }
            }
            n
        }
        Value::Array(a) => a.iter_mut().map(|x| retrack(x, old, name)).sum(),
        _ => 0,
    }
}

/// Rewrites a JSON file when it names the old track; true when it changed.
fn retrack_file(path: &Path, old: &str, name: &str) -> bool {
    let Some(mut v) = fs::read_to_string(path).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { return false };
    if retrack(&mut v, old, name) == 0 {
        return false;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_string_pretty(&v).unwrap_or_default()).is_ok() && fs::rename(&tmp, path).is_ok()
}

fn json_files(dir: &Path, depth: usize) -> Vec<std::path::PathBuf> {
    let mut out = vec![];
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() && depth > 0 {
            out.extend(json_files(&p, depth - 1));
        } else if p.extension().is_some_and(|x| x == "json") {
            out.push(p);
        }
    }
    out
}

/// The coach's files per session (corner list, session index, summary), performance
/// measurements, the corner list of the track, references and notes.
fn rename_in_files(root: &Path, recordings: &Path, old: &str, name: &str) -> usize {
    let new = track_key(name);
    let mut n = 0;
    for f in json_files(recordings, 2).into_iter().chain(json_files(&root.join("perf"), 1)) {
        n += retrack_file(&f, old, name) as usize;
    }
    // Corner list of the track: to the new key, unless the new track has its own
    let tracks = root.join("tracks");
    let (src, dst) = (tracks.join(format!("{old}.corners.json")), tracks.join(format!("{new}.corners.json")));
    if src.exists() && !dst.exists() && fs::rename(&src, &dst).is_ok() {
        retrack_file(&dst, old, name);
        n += 1;
    }
    // References live in a folder per track
    let (rs, rd) = (root.join("references").join(old), root.join("references").join(&new));
    if rs.is_dir() && fs::create_dir_all(&rd).is_ok() {
        for e in fs::read_dir(&rs).into_iter().flatten().flatten() {
            let to = rd.join(e.file_name());
            if !to.exists() && fs::rename(e.path(), &to).is_ok() {
                n += 1;
                if to.extension().is_some_and(|x| x == "json") {
                    retrack_file(&to, old, name);
                }
            }
        }
        let _ = fs::remove_dir(&rs); // only when empty
    }
    // Notes: track key → {track, text, updated}
    let notes = root.join("notebook.json");
    if let Some(mut map) = fs::read_to_string(&notes).ok().and_then(|t| serde_json::from_str::<serde_json::Map<String, Value>>(&t).ok()) {
        if !map.contains_key(&new) {
            if let Some(mut v) = map.remove(old) {
                v["track"] = Value::String(name.to_string());
                map.insert(new.clone(), v);
                if fs::write(&notes, serde_json::to_string_pretty(&map).unwrap_or_default()).is_ok() {
                    n += 1;
                }
            }
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::practice::Shape;

    #[test]
    fn everything_under_the_old_name_moves() {
        let dir = std::env::temp_dir().join(format!("boxboxbox-rename-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let rec = dir.join("recordings").join("2026-12-13_14-41-02_car3657");
        fs::create_dir_all(rec.join("analysis")).unwrap();
        fs::create_dir_all(dir.join("tracks")).unwrap();
        fs::create_dir_all(dir.join("perf").join("1541")).unwrap();
        fs::write(rec.join("corners.json"), r#"{"track":"Dragon Trail","corners":[]}"#).unwrap();
        fs::write(rec.join("analysis").join("index.json"), r#"{"track":"Dragon Trail","laps":7}"#).unwrap();
        fs::write(rec.join("analysis").join("summary.json"), r#"{"track":"Spa-Francorchamps"}"#).unwrap();
        fs::write(dir.join("tracks").join("dragontrail.corners.json"), r#"{"track":"Dragon Trail"}"#).unwrap();
        fs::write(dir.join("perf").join("1541").join("a_accel.json"), r#"{"runs":[{"track":"Dragon Trail"}]}"#).unwrap();
        fs::write(dir.join("notebook.json"), r#"{"dragontrail":{"track":"Dragon Trail","text":"T4 brzdit dřív"}}"#).unwrap();

        let mut st = Strategy::load(Some(dir.join("strategy.json")));
        st.practice.saved.shapes.push(Shape { track: "Dragon Trail".into(), pts: vec![[0.0, 0.0]; 60], length_m: 4231.0, course: None });
        st.practice.saved.track = "Dragon Trail".into();
        st.saved.calibration.insert("fuelk|3657|dragontrail".into(), 0.02);
        st.saved.calibration.insert("pit|Dragon Trail".into(), 21.0);
        st.saved.calibration.insert("pit|Spa-Francorchamps".into(), 20.9);

        let m = rename_track(&mut st, &dir, &dir.join("recordings"), "dragon trail", "Autodromo de Interlagos").unwrap();
        assert_eq!((m.name.as_str(), m.merged, m.keys), ("Autodromo de Interlagos", false, 2));
        assert_eq!(st.practice.saved.shapes[0].course, Some(152));
        assert_eq!(st.practice.saved.track, "Autodromo de Interlagos");
        assert!(st.saved.calibration.contains_key("fuelk|3657|autodromodeinterlagos"));
        assert!(st.saved.calibration.contains_key("pit|Autodromo de Interlagos"));
        assert!(st.saved.calibration.contains_key("pit|Spa-Francorchamps"));
        let read = |p: &Path| fs::read_to_string(p).unwrap();
        assert!(read(&rec.join("corners.json")).contains("Autodromo de Interlagos"));
        assert!(read(&rec.join("analysis").join("index.json")).contains("Autodromo de Interlagos"));
        assert!(read(&rec.join("analysis").join("summary.json")).contains("Spa-Francorchamps"));
        assert!(read(&dir.join("perf").join("1541").join("a_accel.json")).contains("Autodromo de Interlagos"));
        assert!(dir.join("tracks").join("autodromodeinterlagos.corners.json").exists());
        assert!(read(&dir.join("notebook.json")).contains("autodromodeinterlagos"));
        assert_eq!(m.files, 5);

        // Into a track that has its own layout: merged
        st.practice.saved.shapes.push(Shape { track: "Fuji".into(), pts: vec![[1.0, 1.0]; 60], length_m: 4563.0, course: None });
        let m = rename_track(&mut st, &dir, &dir.join("recordings"), "Fuji", "Autodromo de Interlagos").unwrap();
        assert!(m.merged);
        assert_eq!(st.practice.saved.shapes.len(), 1);
        assert!(rename_track(&mut st, &dir, &dir.join("recordings"), "Monza", "Fuji").is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
