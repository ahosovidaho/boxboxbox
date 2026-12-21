//! Races driven in race mode, kept for the recap.
//!
//! A race is archived to `strategy-history/` when it is restarted or another race is chosen
//! (see [`super::Strategy::reset_progress`]). Laps are recorded only in race mode (in practice
//! mode they go to the practice), so every archive with laps is a race driven as a race. The
//! list gives a summary per race; one race comes back whole, for the recap page to draw.

use super::Saved;
use serde::Serialize;
use std::path::Path;

/// Fewer laps than this: a start that was abandoned, not a race
const MIN_LAPS: usize = 2;

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Summary {
    /// File name without `.json` ("current" for the race in `strategy.json`)
    pub id: String,
    /// "2026-11-23 22:43"
    pub at: String,
    pub name: String,
    pub track: String,
    pub car: Option<i32>,
    pub car_name: Option<String>,
    /// Laps driven, laps of the race
    pub laps: i16,
    pub race_laps: Option<u32>,
    pub finished: bool,
    /// Sum of the lap times, best lap, ms
    pub total_ms: i64,
    pub best_ms: Option<i32>,
    pub stops: usize,
    /// Compounds of the stints in order ("RM", "RS", "RS")
    pub compounds: Vec<String>,
}

/// Summary of a race, or None when it has too few laps.
pub fn summary(id: &str, at: &str, car: Option<i32>, s: &Saved) -> Option<Summary> {
    let mut laps: Vec<_> = s.fuel_laps.iter().filter(|l| l.ms.is_some_and(|m| m > 0)).collect();
    // (a race of one lap – shuffle series – is whole with it)
    let one_lap = s.race.as_ref().and_then(|r| r.laps) == Some(1);
    if laps.len() < if one_lap { 1 } else { MIN_LAPS } {
        return None;
    }
    laps.sort_by_key(|l| l.lap);
    let race = s.race.as_ref();
    let done = laps.last().map_or(0, |l| l.lap);
    let race_laps = race.and_then(|r| r.laps);
    let mut compounds: Vec<String> = s.stints.iter().map(|x| x.compound.clone().unwrap_or_else(|| "?".into())).collect();
    if compounds.is_empty() {
        compounds.extend(race.and_then(|r| r.start_compound.clone()));
    }
    Some(Summary {
        id: id.into(),
        at: at.into(),
        name: race.map_or_else(|| "bez závodu".into(), |r| r.name.clone()),
        track: race.map(|r| r.track.clone()).unwrap_or_default(),
        car,
        car_name: car.and_then(crate::telemetry::cars::name).map(str::to_string),
        laps: done,
        race_laps,
        finished: race_laps.is_some_and(|n| done as u32 >= n),
        total_ms: laps.iter().map(|l| l.ms.unwrap_or(0) as i64).sum(),
        best_ms: laps.iter().filter_map(|l| l.ms).min(),
        stops: s.stops.len(),
        compounds,
    })
}

/// What the page for friends shows of a race – only that, no settings or calibration.
pub fn share(r: &Summary, s: &Saved, driver: &str, edit: bool) -> serde_json::Value {
    let mut laps: Vec<_> = s.fuel_laps.iter().filter(|l| l.ms.is_some_and(|m| m > 0)).collect();
    laps.sort_by_key(|l| l.lap);
    let date = r.at.get(..10).and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok());
    serde_json::json!({
        "id": r.id,
        "edit": edit,
        "name": r.name,
        "track": r.track,
        "date": date.map(|d| d.format("%-d. %-m. %Y").to_string()),
        "car": r.car_name,
        "driver": driver.trim().chars().take(24).collect::<String>(),
        "race_laps": r.race_laps,
        "compounds": stint_compounds(s),
        "laps": laps.iter().map(|l| serde_json::json!({ "lap": l.lap, "ms": l.ms, "used": l.used, "refuel": l.refuel })).collect::<Vec<_>>(),
        "stops": s.stops.iter().map(|p| serde_json::json!({ "lap": p.lap, "fuel": p.fuel_added, "tyres": p.tyres })).collect::<Vec<_>>(),
    })
}

/// Compound per stint; the first one from the race settings when it was not recorded.
fn stint_compounds(s: &Saved) -> Vec<Option<String>> {
    let mut out: Vec<Option<String>> = s.stints.iter().map(|x| x.compound.clone()).collect();
    if out.is_empty() {
        out.push(None);
    }
    if out[0].is_none() {
        out[0] = s.race.as_ref().and_then(|r| r.start_compound.clone());
    }
    out
}

/// "2026-11-23_22-43-34_IMSA___Spa__5_5__auto3531" → ("2026-11-23 22:43", Some(3531))
fn parse_name(stem: &str) -> (String, Option<i32>) {
    let at = match (stem.get(..10), stem.get(11..16)) {
        (Some(d), Some(t)) if stem.as_bytes().get(10) == Some(&b'_') => format!("{d} {}", t.replace('-', ":")),
        _ => String::new(),
    };
    let car = stem.rsplit_once("_auto").and_then(|(_, c)| c.parse::<i32>().ok()).filter(|c| *c > 0);
    (at, car)
}

/// The archived races in `dir`, newest first. A race archived twice with nothing new (restarted
/// without driving) is listed once, at the time it was first kept.
pub fn list(dir: &Path) -> Vec<Summary> {
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    let mut out: Vec<Summary> = rd
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let stem = path.file_stem()?.to_str()?.to_string();
            if path.extension()? != "json" {
                return None;
            }
            let saved: Saved = serde_json::from_str(&std::fs::read_to_string(&path).ok()?).ok()?;
            // The car in the file name is the one driven when the race was put away – the race
            // car only if it was not changed after it; newer files say it themselves
            let (at, car) = parse_name(&stem);
            summary(&stem, &at, saved.car.or(car), &saved)
        })
        .collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    let mut seen = std::collections::HashSet::new();
    out.retain(|s| seen.insert((s.name.clone(), s.laps, s.total_ms, s.best_ms)));
    out.reverse();
    out
}

/// One archived race, or None (unknown id, or an id that is not a plain file name).
pub fn load(dir: &Path, id: &str) -> Option<Saved> {
    if !plain(id) {
        return None;
    }
    serde_json::from_str(&std::fs::read_to_string(dir.join(format!("{id}.json"))).ok()?).ok()
}

fn plain(id: &str) -> bool {
    !(id.is_empty() || id.contains(['/', '\\']) || id.contains(".."))
}

/// Correct the compounds of an archived race (stint by stint, as driven): marked as confirmed.
pub fn set_compounds(dir: &Path, id: &str, compounds: &[String]) -> Option<Saved> {
    let mut s = load(dir, id)?;
    for (st, c) in s.stints.iter_mut().zip(compounds) {
        let c = c.trim().to_uppercase();
        if !c.is_empty() {
            st.compound = Some(c);
            st.confirmed = true;
        }
    }
    // A race with one stint recorded only as the start compound
    if s.stints.is_empty() {
        if let Some(c) = compounds.first().map(|c| c.trim().to_uppercase()).filter(|c| !c.is_empty()) {
            s.stints.push(super::Stint { compound: Some(c), confirmed: true, ..Default::default() });
        }
    }
    std::fs::write(dir.join(format!("{id}.json")), serde_json::to_string_pretty(&s).ok()?).ok()?;
    Some(s)
}

/// Take a race out of the history: the file goes to `trash/` of the data folder (not deleted).
pub fn remove(dir: &Path, trash: &Path, id: &str) -> bool {
    if !plain(id) {
        return false;
    }
    let from = dir.join(format!("{id}.json"));
    let _ = std::fs::create_dir_all(trash);
    from.is_file() && std::fs::rename(&from, trash.join(format!("{id}.json"))).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::{FuelLap, Race, Stint, Stop};

    fn spa() -> Saved {
        let ms = [136_169, 131_142, 132_473, 147_941, 170_489, 129_969, 129_840];
        Saved {
            race: Some(Race { name: "IMSA - Spa (5/5)".into(), track: "Spa-Francorchamps".into(), laps: Some(7), ..Default::default() }),
            stints: ["RM", "RS"].iter().map(|c| Stint { compound: Some((*c).into()), ..Default::default() }).collect(),
            stops: vec![Stop { lap: 4, fuel_added: 99.0, tyres: Some(true) }],
            fuel_laps: ms
                .iter()
                .enumerate()
                .map(|(i, m)| FuelLap { lap: i as i16 + 1, used: 11.0, refuel: false, ms: Some(*m), fuel: None })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn races_are_listed_newest_first_without_abandoned_starts() {
        let dir = std::env::temp_dir().join(format!("history-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("2026-11-23_22-43-34_IMSA___Spa__5_5__auto3531.json"), serde_json::to_string(&spa()).unwrap()).unwrap();
        let mut start = spa();
        start.fuel_laps.truncate(1);
        start.stops.clear();
        std::fs::write(dir.join("2026-11-23_21-51-57_IMSA___Spa__5_5__auto3531.json"), serde_json::to_string(&start).unwrap()).unwrap();
        let mut older = spa();
        older.fuel_laps.truncate(3);
        std::fs::write(dir.join("2026-11-17_22-28-29_F1___VC_Abu_Dhabi__5_5__auto0.json"), serde_json::to_string(&older).unwrap()).unwrap();
        // Archived again later with nothing new: listed once, the first time
        std::fs::write(dir.join("2026-11-18_19-00-00_F1___VC_Abu_Dhabi__5_5__auto3562.json"), serde_json::to_string(&older).unwrap())
            .unwrap();
        let l = list(&dir);
        assert_eq!(l.iter().map(|s| s.at.as_str()).collect::<Vec<_>>(), ["2026-11-23 22:43", "2026-11-17 22:28"]);
        let s = &l[0];
        assert_eq!((s.laps, s.finished, s.stops, s.car, s.best_ms), (7, true, 1, Some(3531), Some(129_840)));
        assert_eq!(s.compounds, ["RM", "RS"]);
        assert_eq!(s.total_ms, 978_023);
        assert!(!l[1].finished && l[1].car.is_none());
        assert!(load(&dir, &s.id).is_some());
        assert!(load(&dir, "../strategy").is_none());
        // RM, RM recorded; it was RM, RS
        let fixed = set_compounds(&dir, &s.id, &["rm".into(), "RS".into()]).unwrap();
        assert_eq!(
            fixed.stints.iter().map(|x| (x.compound.clone().unwrap(), x.confirmed)).collect::<Vec<_>>(),
            [("RM".into(), true), ("RS".into(), true)]
        );
        assert_eq!(list(&dir)[0].compounds, ["RM", "RS"]);
        // Out of the history, into the bin
        let trash = dir.join("trash");
        assert!(remove(&dir, &trash, &s.id));
        assert!(trash.join(format!("{}.json", s.id)).is_file());
        assert_eq!(list(&dir).len(), 1);
        assert!(!remove(&dir, &trash, "../x"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_page_for_friends_has_the_race_only() {
        let s = Saved {
            race: Some(super::super::Race {
                name: "Spa </script>".into(),
                laps: Some(2),
                start_compound: Some("RM".into()),
                ..Default::default()
            }),
            fuel_laps: vec![
                super::super::FuelLap { lap: 2, ms: Some(120_000), ..Default::default() },
                super::super::FuelLap { lap: 1, ms: Some(125_000), ..Default::default() },
                super::super::FuelLap { lap: 3, ms: None, ..Default::default() },
            ],
            calibration: [("pit|Spa".to_string(), 20.0)].into(),
            ..Default::default()
        };
        let r = summary("x", "2026-11-03 22:43", Some(3531), &s).unwrap();
        let v = share(&r, &s, "  Viktor  ", false);
        assert_eq!((v["date"].as_str(), v["driver"].as_str(), v["edit"].as_bool()), (Some("3. 11. 2026"), Some("Viktor"), Some(false)));
        assert_eq!(v["laps"].as_array().map(|l| (l.len(), l[0]["lap"].as_i64())), Some((2, Some(1))));
        assert_eq!(v["compounds"][0], "RM");
        assert!(!v.to_string().contains("calibration"));
    }
}
