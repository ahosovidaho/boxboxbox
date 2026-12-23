//! Practice mode: laps driven in practice are kept per car, track, compound and race multipliers.
//! From them the pace of every compound, the time lost per lap of tyre age and the fuel per lap
//! are computed; the race planner uses them for a race on the same track with the same car.
//!
//! The telemetry knows neither the track nor the compound: the driver marks the compound, and the
//! track is recognised by the shape of the driven lap (GT7 positions are fixed per layout) or
//! typed in once. The name stands for one layout ("Nürburgring GP", "Nürburgring Nordschleife"):
//! a lap whose shape does not fit the shape stored for the name is not used, so two layouts are
//! never mixed. Laps driven by the AI ("automat") can be left out with `counting = false`.
//!
//! Saved in `practice.json` next to `strategy.json`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Shape points: every n-th point of the map (2 m apart → ~20 m)
pub const SHAPE_STEP: usize = 10;
/// Shape matching (see [`shape_fit`]): a point is on the other line within this distance (m)
const FIT_TOL_M: f32 = 15.0;
/// Share of the stored layout the lap has to cover, and the longest stretch of it the lap may
/// leave (m): a missing or added chicane leaves ~150 m (Barcelona GP / GP without chicane)
const FIT_SHAPE_COVER: f32 = 0.93;
const FIT_SHAPE_GAP_M: f32 = 80.0;
/// A stretch at the start and finish line the lap may leave out (grid, pit lane), m
const FIT_LINE_GAP_M: f32 = 800.0;
/// A stretch "at the line" starts or ends this close to it, m
const FIT_NEAR_LINE_M: f32 = 60.0;
/// Share of the lap that has to be on the layout (an excursion or a spin leaves some off it)
const FIT_LAP_COVER: f32 = 0.8;
/// Share of the covered points driven in the direction of the layout (a reverse layout: none)
const FIT_DIRECTION: f32 = 0.75;
/// A clean lap slower than the typical one by more than this (s or share) was a mistake
const OUTLIER_S: f32 = 2.0;
const OUTLIER_SHARE: f32 = 0.02;
/// Degradation is fitted from at least this many laps spanning this many laps of tyre age
const FIT_LAPS: usize = 4;
/// A break this long between laps (minutes) means a new session on new tyres
const NEW_SESSION_MIN: i64 = 15;
/// A practice name chosen longer ago than this does not name a new track without asking
const NEW_TRACK_NAME_MIN: i64 = 120;
const FIT_SPAN: u32 = 3;
/// Practice laps the fuel per lap is taken from (the latest)
const FUEL_RECENT: usize = 15;
/// Laps before and after needed to call a compound's pace old, and the improvement that counts
const STALE_LAPS: usize = 5;
const STALE_S: f32 = 0.5;
const MAX_LAPS: usize = 3000;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct PracticeLap {
    /// Local time when the lap ended, "2026-10-14 19:30"
    pub at: String,
    pub car: i32,
    /// Id of the car setup it was driven with ("" = none chosen)
    pub setup: String,
    pub track: String,
    pub compound: String,
    /// Timed laps on this set before this lap
    pub age: u32,
    pub ms: i32,
    /// Fuel burnt
    pub fuel: f32,
    /// Fuel in the tank at the start of the lap (for the fuel-corrected setup comparison)
    pub fuel_start: Option<f32>,
    pub wear_mult: f32,
    pub fuel_mult: f32,
    /// Full lap from the line, no pit stop, not the lap out of the pit
    pub clean: bool,
    /// Counted for the figures (false: AI driving, or excluded by the driver)
    pub counted: bool,
    /// The lap was driven on another layout than the track name says
    pub wrong_layout: bool,
    /// Pit stop in this lap (standing in the pit, refuelling); litres put in
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub pit: bool,
    #[serde(skip_serializing_if = "is_zero")]
    pub refuel_l: f32,
    /// The lap out of the pit (started slowly after a stop in the lap before)
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub out: bool,
}

fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

/// A lap after a stop that crosses the line slower than this started in the pit lane (an
/// out-lap); faster, the stop was just before the line (Spa: the box) or no pit at all, km/h
const OUT_LAP_KMH: f32 = 120.0;
/// A lap into or out of the pit off the stored length of the layout by more than this share was
/// driven on another layout (the pit lane changes the length by a few per cent at most)
const PIT_LAP_LENGTH_TOL: f32 = 0.12;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Shape {
    /// Track and layout, e.g. "Nürburgring GP"
    pub track: String,
    pub pts: Vec<[f32; 2]>,
    #[serde(default)]
    pub length_m: f32,
    /// Layout in the catalogue ([`super::courses`]); `None` = not known (yet)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub course: Option<i32>,
}

impl Shape {
    /// Base track: from the layout, else from the name
    pub fn base(&self) -> Option<i32> {
        self.course.and_then(super::courses::get).map(|c| c.base).or_else(|| super::courses::base_of(&self.track))
    }
}

/// A lap on a layout not stored yet, waiting for the driver to say which one it is.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackQuestion {
    /// Positions every [`SHAPE_STEP`] packets
    pub pts: Vec<[f32; 2]>,
    pub length_m: f32,
    /// Catalogue layouts the length fits, closest first
    pub candidates: Vec<i32>,
    /// Asked instead of storing the shape under the practice name chosen long before: the answer
    /// becomes the practice track
    pub for_name: bool,
}

/// The catalogue layout a stored shape is, when it can be told without asking: the name is a
/// layout of the catalogue, or exactly one layout of its base track fits its length (the name
/// decides between a layout and its variant: "bez šikany"/"no chicane", "reverse"/"opačně").
/// The track key without the words that only some sources write ("Circuit de Spa-Francorchamps"
/// from the championship calendar is "Spa-Francorchamps" in GT7, "Yas Marina Circuit" is "Yas
/// Marina"): for matching names, never as a key of stored data.
pub fn loose_key(name: &str) -> String {
    let mut k = track_key(name);
    for p in ["circuitde", "circuitof", "circuitodel", "circuitode", "circuitodi", "autodromodi", "autodromo", "circuito", "circuit", "the"]
    {
        if k.len() > p.len() + 3 && k.starts_with(p) {
            k = k[p.len()..].to_string();
            break;
        }
    }
    for p in ["circuit", "raceway", "racecourse", "gp"] {
        if k.len() > p.len() + 3 && k.ends_with(p) {
            k.truncate(k.len() - p.len());
            break;
        }
    }
    k
}

pub fn guess_course(name: &str, length_m: f32) -> Option<i32> {
    if let Some(c) = super::courses::by_name(name) {
        return Some(c.id);
    }
    let base = super::courses::base_of(name)?;
    let mut c = super::courses::candidates(length_m, Some(base));
    let k = track_key(name);
    let no_chicane = k.contains("bezsikany") || k.contains("nochicane");
    let reverse = k.contains("reverse") || k.contains("opacn") || k.contains("obracen");
    if c.len() > 1 {
        // The name says nothing of the direction and the layout runs both ways: the driver says
        if !reverse && c.iter().any(|x| x.reverse) && c.iter().any(|x| !x.reverse) {
            return None;
        }
        c.retain(|x| x.reverse == reverse);
        if no_chicane {
            c.retain(|x| track_key(&x.name).contains("nochicane"));
        } else if c.iter().any(|x| track_key(&x.name).contains("nochicane")) && c.len() > 1 {
            c.retain(|x| !track_key(&x.name).contains("nochicane"));
        }
    }
    (c.len() == 1).then(|| c[0].id)
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct PracticeSaved {
    /// Practice mode on (otherwise laps go to the race strategy)
    pub active: bool,
    pub track: String,
    pub compound: Option<String>,
    /// Timed laps on the current set
    pub set_age: u32,
    pub counting: bool,
    pub wear_mult: f32,
    pub fuel_mult: f32,
    pub laps: Vec<PracticeLap>,
    pub shapes: Vec<Shape>,
    /// Laps a set lasts, entered by the driver; key "car|track|compound|wear multiplier"
    pub life: BTreeMap<String, u32>,
    /// When the driver chose the track name ("%Y-%m-%d %H:%M"; empty: before this was kept)
    pub track_set: String,
    /// The dashboard tells practice from race by itself and practice follows the track it
    /// recognises by its shape (off: the driver switches and names the track)
    pub auto: bool,
}

impl Default for PracticeSaved {
    fn default() -> Self {
        PracticeSaved {
            active: false,
            track: String::new(),
            compound: None,
            set_age: 0,
            counting: true,
            wear_mult: 1.0,
            fuel_mult: 1.0,
            laps: vec![],
            shapes: vec![],
            life: BTreeMap::new(),
            track_set: String::new(),
            auto: true,
        }
    }
}

/// Figures of one compound.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct CompoundStats {
    pub compound: String,
    /// Clean, counted laps used
    pub laps: usize,
    pub best_ms: Option<i32>,
    /// Median lap time, ms
    pub typical_ms: Option<i32>,
    /// Lap time on new tyres (fitted), s
    pub base: Option<f32>,
    /// Time lost per lap of tyre age, s (None: not enough laps yet)
    pub deg: Option<f32>,
    /// Slower than the fastest compound, s
    pub pace: Option<f32>,
    pub fuel_per_lap: Option<f32>,
    /// Longest run on one set, laps
    pub max_age: u32,
    /// Entered by the driver
    pub life: Option<u32>,
    /// Day of the last lap, "2026-11-01"
    pub last: Option<String>,
    /// The pace is old: the fastest compound got this much faster (median lap, s) since the
    /// last lap on this one – the driver improved, so this compound's gap is overstated
    pub stale: Option<f32>,
}

/// Practice figures for a car on a track with given multipliers.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Summary {
    pub car: i32,
    pub track: String,
    pub wear_mult: f32,
    pub fuel_mult: f32,
    pub compounds: Vec<CompoundStats>,
    pub fuel_per_lap: Option<f32>,
}

/// Same name, ignoring case, accents and punctuation ("Nürburgring GP" = "nurburgring-gp").
pub fn track_key(name: &str) -> String {
    name.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' | 'ě' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' | 'ů' => 'u',
            'č' | 'ç' => 'c',
            'ř' => 'r',
            'š' => 's',
            'ž' => 'z',
            'ý' => 'y',
            'ň' | 'ñ' => 'n',
            'ť' => 't',
            'ď' => 'd',
            c => c,
        })
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn same_mult(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

fn median(v: &mut [f32]) -> Option<f32> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(f32::total_cmp);
    let n = v.len();
    Some(if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 })
}

/// Laps for the wear fit: a new run (set of tyres) whenever the tyre age does not go up. Laps
/// without the fuel at their start get the run's typical load (the fuel effect then cancels).
fn runs(laps: &[&&&PracticeLap]) -> Vec<super::degr::Obs> {
    let mut run = 0;
    let mut prev: Option<u32> = None;
    laps.iter()
        .map(|l| {
            if prev.is_some_and(|a| l.age <= a) {
                run += 1;
            }
            prev = Some(l.age);
            // Fuel at the start of the lap: recorded, else roughly a full tank minus what was burnt
            let fuel = l.fuel_start.unwrap_or(100.0 - l.fuel * l.age as f32);
            super::degr::Obs { run, age: l.age as f32, fuel, secs: l.ms as f32 / 1000.0 }
        })
        .collect()
}

pub struct Practice {
    pub saved: PracticeSaved,
    file: Option<PathBuf>,
    /// The lap running now had a pit stop / the previous one ended in the pit
    pit_this_lap: bool,
    pit_last_lap: bool,
    /// Litres put in during the running lap
    pit_added: f32,
    /// Speed at the line when the running lap began
    start_kmh: Option<f32>,
    /// The running lap came straight after lap 0 (a start from the pit or the grid)
    first_lap: bool,
    /// A full lap on a layout not stored yet: which one is it? (the driver picks from the catalogue)
    pub question: Option<TrackQuestion>,
    /// The lap just finished fits the layout of the track name (set by [`Practice::shape`])
    layout_ok: bool,
    /// Why the last lap did not fit the track name
    pub layout_warning: Option<String>,
    /// Laps not kept because no compound was chosen (this run of the server)
    pub missed_laps: u32,
    /// Fuel at the start of the lap that is being finished (set just before [`Practice::lap_done`])
    pub fuel_start: Option<f32>,
    /// The last lap beat the best of the car on the track (any day): (lap end, ms, previous best)
    pub record: Option<(String, i32, i32)>,
}

/// Time trial laps (nothing burnt, nothing worn) out when the car also has laps with
/// consumption: always a full tank and new tyres, they say nothing about a race. A car that never
/// burns (a kart) keeps its laps.
pub fn burning_only(laps: &mut Vec<&PracticeLap>) {
    if laps.iter().any(|l| l.fuel > 0.0) {
        laps.retain(|l| l.fuel > 0.0);
    }
}

impl Practice {
    pub fn load(file: Option<PathBuf>) -> Self {
        let mut saved: PracticeSaved =
            file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        // Layouts stored before the catalogue: the catalogue layout where it is clear
        let mut changed = false;
        for sh in saved.shapes.iter_mut().filter(|s| s.course.is_none()) {
            sh.course = guess_course(&sh.track, sh.length_m);
            changed |= sh.course.is_some();
        }
        let mut p = Practice {
            saved,
            file,
            pit_this_lap: false,
            pit_last_lap: false,
            pit_added: 0.0,
            start_kmh: None,
            first_lap: false,
            question: None,
            layout_ok: true,
            layout_warning: None,
            missed_laps: 0,
            fuel_start: None,
            record: None,
        };
        if changed {
            p.save();
        }
        p.adopt_names();
        p
    }

    /// Laps, layouts and tyre lives from another server; what is here already stays as it is.
    /// Returns the laps and layouts added.
    pub fn merge(&mut self, from: PracticeSaved) -> (usize, usize) {
        let fresh = self.saved.laps.is_empty() && self.saved.track.is_empty();
        let before = (self.saved.laps.len(), self.saved.shapes.len());
        for sh in from.shapes {
            let known = |s: &Shape| track_key(&s.track) == track_key(&sh.track) || (s.course.is_some() && s.course == sh.course);
            if !self.saved.shapes.iter().any(known) {
                self.saved.shapes.push(sh);
            }
        }
        let id = |l: &PracticeLap| (l.at.clone(), l.car, l.ms);
        let have: std::collections::HashSet<_> = self.saved.laps.iter().map(id).collect();
        self.saved.laps.extend(from.laps.into_iter().filter(|l| !have.contains(&id(l))));
        self.saved.laps.sort_by(|a, b| a.at.cmp(&b.at));
        for (k, v) in from.life {
            self.saved.life.entry(k).or_insert(v);
        }
        if fresh {
            self.saved.track = from.track;
            (self.saved.wear_mult, self.saved.fuel_mult) = (from.wear_mult, from.fuel_mult);
        }
        self.adopt_names();
        self.save();
        (self.saved.laps.len() - before.0, self.saved.shapes.len() - before.1)
    }

    /// The stored layout a track name stands for: the shape of that name, else the one of the
    /// catalogue layout the name is, else the only one stored of its base track (a race named
    /// "Circuit de Barcelona-Catalunya" on the championship website → the stored Barcelona layout).
    pub fn stored_name(&self, track: &str) -> Option<String> {
        let key = track_key(track);
        if key.is_empty() {
            return None;
        }
        let shapes = &self.saved.shapes;
        if let Some(sh) = shapes.iter().find(|s| track_key(&s.track) == key) {
            return Some(sh.track.clone());
        }
        if let Some(c) = super::courses::by_name(track) {
            return shapes.iter().find(|s| s.course == Some(c.id)).map(|s| s.track.clone());
        }
        let base = super::courses::base_of(track)?;
        let on: Vec<&Shape> = shapes.iter().filter(|s| s.base() == Some(base)).collect();
        (on.len() == 1).then(|| on[0].track.clone())
    }

    /// Sets the catalogue layout of a stored shape (the driver confirmed it).
    pub fn set_course(&mut self, track: &str, course: Option<i32>) -> bool {
        let key = track_key(track);
        let Some(sh) = self.saved.shapes.iter_mut().find(|s| track_key(&s.track) == key) else { return false };
        sh.course = course;
        self.save();
        true
    }

    pub fn save(&self) {
        let Some(file) = &self.file else { return };
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = file.with_extension("json.tmp");
        if std::fs::write(&tmp, serde_json::to_string_pretty(&self.saved).unwrap_or_default()).is_ok() {
            let _ = std::fs::rename(tmp, file);
        }
    }

    /// A pit stop (standing in the pit, refuelling) during the running lap.
    pub fn pit(&mut self) {
        self.pit_this_lap = true;
    }

    /// Fuel put in during the running lap.
    pub fn refuel(&mut self, litres: f32) {
        self.pit_this_lap = true;
        self.pit_added += litres;
    }

    /// A new lap began at this speed (at the line); `first`: straight after lap 0.
    pub fn lap_start(&mut self, kmh: f32, first: bool) {
        self.start_kmh = Some(kmh);
        self.first_lap = first;
    }

    /// New tyres were fitted (detected after a stop, or pressed by the driver).
    pub fn new_set(&mut self, compound: Option<&str>) {
        if let Some(c) = compound {
            self.saved.compound = Some(c.to_uppercase());
        }
        self.saved.set_age = 0;
        self.save();
    }

    /// A timed lap ended. `closed`: it ended where it started (not the short first race lap).
    /// Returns whether the lap was stored.
    pub fn lap_done(&mut self, car: i32, setup: &str, used: f32, refuel: bool, ms: Option<i32>, closed: bool) -> bool {
        let pit = self.pit_this_lap || refuel;
        // After a stop only a slow start is an out-lap: a stand just before the line (the box at
        // Spa, a spin at the Bus Stop) leaves the next lap a flying one
        // The first lap after lap 0 begun slowly is an out-lap too: a start from the pit that was
        // too short to count as a stop (13 Dec: Caterham, Nordschleife from the pit exit at 59 km/h)
        let slow = self.start_kmh.take().is_none_or(|v| v < OUT_LAP_KMH);
        let out_lap = slow && (self.pit_last_lap || std::mem::take(&mut self.first_lap));
        self.first_lap = false;
        let refuel_l = std::mem::take(&mut self.pit_added);
        let wrong_layout = !std::mem::replace(&mut self.layout_ok, true);
        let fuel_start = self.fuel_start.take();
        self.pit_last_lap = pit;
        self.pit_this_lap = false;
        let Some(ms) = ms.filter(|m| *m > 0) else { return false };
        // No compound chosen: the one of the last lap with this car on this track; none known
        // – the lap cannot be kept, the dashboard says so (it used to go silently)
        if self.saved.compound.is_none() {
            let key = track_key(&self.saved.track);
            self.saved.compound =
                self.saved.laps.iter().rev().find(|l| l.car == car && track_key(&l.track) == key).map(|l| l.compound.clone());
        }
        let Some(compound) = self.saved.compound.clone() else {
            self.missed_laps += 1;
            return false;
        };
        self.missed_laps = 0;
        if self.saved.track.is_empty() {
            return false;
        }
        // Another car or track than the last lap, or a break (a new session, another day): new tyres.
        // Without the break rule the first set of 19 Oct counted on from 16 Oct (age 8 instead of 0).
        let lap_start = chrono::Local::now().naive_local() - chrono::TimeDelta::milliseconds(ms as i64);
        let after_break = |l: &PracticeLap| {
            chrono::NaiveDateTime::parse_from_str(&l.at, "%Y-%m-%d %H:%M")
                .map(|at| lap_start - at > chrono::TimeDelta::minutes(NEW_SESSION_MIN))
                .unwrap_or(false)
        };
        if self.saved.laps.last().is_some_and(|l| l.car != car || track_key(&l.track) != track_key(&self.saved.track) || after_break(l)) {
            self.saved.set_age = 0;
        }
        let s = &mut self.saved;
        s.laps.push(PracticeLap {
            at: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(),
            car,
            setup: setup.to_string(),
            track: s.track.clone(),
            compound,
            age: s.set_age,
            ms,
            fuel: used.max(0.0),
            fuel_start,
            wear_mult: s.wear_mult,
            fuel_mult: s.fuel_mult,
            clean: closed && !pit && !out_lap && !wrong_layout,
            counted: s.counting,
            wrong_layout,
            pit,
            refuel_l,
            out: out_lap,
        });
        if s.laps.len() > MAX_LAPS {
            s.laps.remove(0);
        }
        s.set_age += 1;
        self.save();
        true
    }

    /// Shape of the lap that just ended (called before [`Practice::lap_done`]): recognise the
    /// track when none is set, remember the shape of a new track name, and check that the lap
    /// fits the layout stored for the name.
    pub fn shape(&mut self, lap: &[(f32, f32)]) {
        if lap.len() < 50 {
            return;
        }
        let length_m: f32 = lap.windows(2).map(|w| ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt()).sum();
        // A lap into or out of the pit runs partly in the pit lane: its shape says nothing about
        // the layout. Its length does: far off the stored one it was another layout (13 Dec: the
        // two laps after a start from the pit on a 5.1 km layout were kept as the 4.2 km Dragon Trail).
        if self.pit_this_lap || self.pit_last_lap {
            let name = self.saved.track.clone();
            let key = track_key(&name);
            // Automatic: the lap is another stored track all the same (a start from the pit there)
            if self.saved.auto {
                let pts: Vec<[f32; 2]> = lap.iter().step_by(SHAPE_STEP).map(|(x, z)| [*x, *z]).collect();
                if let Some(other) = track_of(&self.saved.shapes, &pts).filter(|t| track_key(t) != key) {
                    self.set_track(&other);
                    return;
                }
            }
            let stored = self.saved.shapes.iter().find(|s| track_key(&s.track) == key && s.length_m > 0.0).map(|s| s.length_m);
            if let Some(len) = stored.filter(|len| (length_m - len).abs() > len * PIT_LAP_LENGTH_TOL) {
                self.layout_warning = Some(format!(
                    "Kolo má {:.1} km, uložená trať „{name}“ {:.1} km – jiná varianta? Vyber nebo pojmenuj správnou trať. Kolo se nepočítá.",
                    length_m / 1000.0,
                    len / 1000.0
                ));
                self.layout_ok = false;
            }
            return;
        }
        let pts: Vec<[f32; 2]> = lap.iter().step_by(SHAPE_STEP).map(|(x, z)| [*x, *z]).collect();
        let matching = track_of(&self.saved.shapes, &pts);
        let name = self.saved.track.clone();
        if matching.is_some() {
            self.question = None;
        }
        if name.is_empty() {
            match matching {
                Some(t) => {
                    self.saved.track = t;
                    self.layout_warning = None;
                    self.save();
                }
                None => self.ask(pts, length_m, None),
            }
            return;
        }
        let key = track_key(&name);
        let stored = self.saved.shapes.iter().find(|s| track_key(&s.track) == key);
        let fits = stored.map(|s| shape_fit(&pts, &s.pts).is_some());
        // The whole layout driven, only part of the lap off it: an excursion, not another layout
        let excursion = stored
            .and_then(|s| fit_metrics(&pts, &s.pts))
            .is_some_and(|m| m.shape_cover >= FIT_SHAPE_COVER && m.longest_gap_m <= FIT_SHAPE_GAP_M && m.direction >= FIT_DIRECTION);
        // A shape stored by an older version has no length yet: take it from this lap
        if fits == Some(true) {
            if let Some(s) = self.saved.shapes.iter_mut().find(|s| track_key(&s.track) == key && s.length_m <= 0.0) {
                s.length_m = length_m;
                self.save();
            }
        }
        // Automatic: a lap of another stored track switches practice there (13 Dec: an Interlagos
        // time trial under the old "Dragon Trail"; 17 Dec: races of another track as practice)
        if self.saved.auto && fits != Some(true) {
            if let Some(other) = matching.clone() {
                self.saved.track = other;
                self.saved.track_set = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
                self.layout_warning = None;
                self.save();
                return;
            }
        }
        self.layout_warning = match (fits, matching) {
            (Some(true), _) => None,
            (Some(false), Some(other)) => {
                Some(format!("Kolo odpovídá trati „{other}“, ne „{name}“. Oprav název trati – kolo se nepočítá."))
            }
            (Some(false), None) if excursion => {
                Some("Kolo vedlo kus mimo trať (výlet, hodiny) – nepočítá se.".to_string())
            }
            (Some(false), None) if self.saved.auto => {
                self.ask(pts, length_m, None);
                if let Some(q) = self.question.as_mut() {
                    q.for_name = true;
                }
                Some("Nová trať – vyber v otázce, kde jedeš. Kolo se nepočítá.".to_string())
            }
            (Some(false), None) => Some(format!(
                "Kolo má jiný tvar než uložená trať „{name}“ – jiná varianta? Pojmenuj ji jinak (např. „{name} – varianta 2“). Kolo se nepočítá."
            )),
            // The same track written differently ("Circuit de Spa-Francorchamps" from the calendar):
            // practice goes on under the stored name, the lap counts
            (None, Some(other)) if self.canonical(&name) == other => {
                self.saved.track = other;
                self.save();
                None
            }
            (None, Some(other)) => {
                Some(format!("Kolo odpovídá už uložené trati „{other}“. Vyber ji, ať se data nerozdělí. Kolo se nepočítá."))
            }
            // A track never stored, and the name was chosen long ago: ask, the name may be left
            // over (13 Dec: Interlagos time trial stored as "Dragon Trail", chosen for a race)
            (None, None) if self.name_is_old() => {
                self.ask(pts, length_m, None);
                if let Some(q) = self.question.as_mut() {
                    q.for_name = true;
                }
                Some(format!(
                    "Nová trať – jsi opravdu na „{name}“? Název je vybraný už dávno, potvrď trať v otázce nahoře. Kolo se nepočítá."
                ))
            }
            (None, None) => {
                let course = guess_course(&name, length_m);
                self.saved.shapes.push(Shape { track: name, pts, length_m, course });
                self.save();
                None
            }
        };
        self.layout_ok = self.layout_warning.is_none();
    }

    /// Race mode: does the lap that just ended fit the stored layout of the race track?
    pub fn layout_check(&self, track: &str, lap: &[(f32, f32)]) -> LayoutCheck {
        if lap.len() < 50 || track.trim().is_empty() {
            return LayoutCheck::Unknown;
        }
        let pts: Vec<[f32; 2]> = lap.iter().step_by(SHAPE_STEP).map(|(x, z)| [*x, *z]).collect();
        let key = track_key(track);
        let stored = self.saved.shapes.iter().find(|s| track_key(&s.track) == key);
        if stored.is_some_and(|s| shape_fit(&pts, &s.pts).is_some()) {
            return LayoutCheck::Fits;
        }
        match (best_fit(&self.saved.shapes, &pts), stored) {
            (Some(other), _) => {
                // The race names a layout of the catalogue: it has to be that one. It names only the
                // base track (the championship website: "Circuit de Barcelona-Catalunya"): any
                // layout of it fits.
                let exact = super::courses::by_name(track);
                let same = match exact {
                    Some(c) => other.course == Some(c.id),
                    None => super::courses::base_of(track).is_some_and(|b| other.base() == Some(b)),
                };
                if same {
                    LayoutCheck::Fits
                } else {
                    LayoutCheck::Other(other.track.clone())
                }
            }
            (None, Some(_)) => LayoutCheck::Different,
            (None, None) => LayoutCheck::Unknown,
        }
    }

    /// Stores the layout of a full lap (e.g. a reference lap from a replay) under `name`, unless the
    /// name has a layout already or the lap fits another stored track. Returns the track the lap
    /// belongs to.
    pub fn learn_layout(&mut self, name: &str, lap: &[[f32; 2]]) -> Option<String> {
        if lap.len() < 50 || name.trim().is_empty() {
            return None;
        }
        let pts: Vec<[f32; 2]> = lap.iter().step_by(SHAPE_STEP).copied().collect();
        if let Some(t) = track_of(&self.saved.shapes, &pts) {
            return Some(t);
        }
        let key = track_key(name);
        if self.saved.shapes.iter().any(|s| track_key(&s.track) == key) {
            return None; // the name belongs to another layout
        }
        let length_m: f32 = lap.windows(2).map(|w| ((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2)).sqrt()).sum();
        let course = guess_course(name, length_m);
        self.saved.shapes.push(Shape { track: name.trim().to_string(), pts, length_m, course });
        self.save();
        Some(name.trim().to_string())
    }

    /// Laps of the practice track recorded on compound `from` were on `to` (a wrong tyre chip –
    /// 15 Dec: the game in Czech calls sports soft "SM"); tyre lives move along. Returns how many.
    pub fn relabel(&mut self, from: &str, to: &str) -> usize {
        let (from, to) = (from.to_uppercase(), to.to_uppercase());
        let key = track_key(&self.saved.track);
        let mut n = 0;
        for l in self.saved.laps.iter_mut().filter(|l| track_key(&l.track) == key && l.compound == from) {
            l.compound = to.clone();
            n += 1;
        }
        self.saved.life = std::mem::take(&mut self.saved.life)
            .into_iter()
            .map(|(k, v)| {
                let p: Vec<&str> = k.split('|').collect();
                if p.len() == 4 && p[1] == key && p[2] == from {
                    (format!("{}|{}|{}|{}", p[0], p[1], to, p[3]), v)
                } else {
                    (k, v)
                }
            })
            .collect();
        if self.saved.compound.as_deref() == Some(from.as_str()) {
            self.saved.compound = Some(to);
        }
        self.save();
        n
    }

    /// The last lap is the fastest clean practice lap of the car on the track (any day): its end,
    /// ms and the best before it.
    pub fn record_candidate(&self) -> Option<(String, i32, i32)> {
        let last = self.saved.laps.last()?;
        if !(last.clean && last.counted && !last.wrong_layout && last.ms > 0) {
            return None;
        }
        let key = track_key(&last.track);
        let n = self.saved.laps.len();
        let prev = self.saved.laps[..n - 1]
            .iter()
            .filter(|l| l.car == last.car && l.clean && l.counted && !l.wrong_layout && l.ms > 0 && track_key(&l.track) == key)
            .map(|l| l.ms)
            .min();
        prev.filter(|p| last.ms < *p).map(|prev| (last.at.clone(), last.ms, prev))
    }

    /// The driver chose the practice track.
    pub fn set_track(&mut self, name: &str) {
        self.saved.track = self.canonical(name);
        self.saved.track_set = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
        self.layout_warning = None;
        self.save();
    }

    /// The practice name was chosen long before this lap (or the driver drove off elsewhere
    /// since): a new shape is not stored under it without asking.
    fn name_is_old(&self) -> bool {
        chrono::NaiveDateTime::parse_from_str(&self.saved.track_set, "%Y-%m-%d %H:%M")
            .is_ok_and(|at| chrono::Local::now().naive_local() - at > chrono::TimeDelta::minutes(NEW_TRACK_NAME_MIN))
    }

    /// Asks which layout a lap fits no stored shape of. `hint`: a track name that narrows the
    /// candidates to its base track (the race track).
    pub fn ask(&mut self, pts: Vec<[f32; 2]>, length_m: f32, hint: Option<&str>) {
        if pts.len() < 50 || self.question.as_ref().is_some_and(|q| shape_fit(&pts, &q.pts).is_some()) {
            return;
        }
        let base = hint.and_then(super::courses::base_of);
        let mut c = super::courses::candidates(length_m, base);
        if c.is_empty() {
            c = super::courses::candidates(length_m, None);
        }
        let candidates = c.iter().take(16).map(|c| c.id).collect();
        self.question = Some(TrackQuestion { pts, length_m, candidates, for_name: false });
    }

    /// The driver says which catalogue layout the asked lap is: its shape is stored under the
    /// layout's name, and practice takes it as the track when none is set.
    pub fn answer(&mut self, course: i32) -> Result<String, String> {
        let c = super::courses::get(course).ok_or("Neznámá trať.")?;
        let q = self.question.as_ref().ok_or("Žádné kolo nečeká na trať.")?;
        let key = track_key(&c.name);
        if self.saved.shapes.iter().any(|s| track_key(&s.track) == key || s.course == Some(course)) {
            return Err(format!("„{}“ už má uložený jiný tvar – kolo je asi jiná varianta.", c.name));
        }
        self.saved.shapes.push(Shape { track: c.name.clone(), pts: q.pts.clone(), length_m: q.length_m, course: Some(course) });
        let for_name = std::mem::take(&mut self.question).is_some_and(|q| q.for_name);
        if (self.saved.track.is_empty() || for_name) && self.saved.active {
            self.saved.track = c.name.clone();
            self.saved.track_set = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
            self.layout_warning = None;
        }
        self.save();
        Ok(c.name.clone())
    }

    /// The name a track goes by here: a name written differently (from the calendar, typed) maps
    /// to the stored layout of the same track – the same key, the same key without "Circuit de"
    /// and the like, or the same catalogue layout. Unknown names stay as they are.
    pub fn canonical(&self, name: &str) -> String {
        let name = name.trim();
        if name.is_empty() {
            return String::new();
        }
        let key = track_key(name);
        if let Some(s) = self.saved.shapes.iter().find(|s| track_key(&s.track) == key) {
            return s.track.clone();
        }
        let loose = loose_key(name);
        let by_loose: Vec<&Shape> = self.saved.shapes.iter().filter(|s| loose_key(&s.track) == loose).collect();
        if by_loose.len() == 1 {
            return by_loose[0].track.clone();
        }
        if let Some(c) = super::courses::by_name(name) {
            if let Some(s) = self.saved.shapes.iter().find(|s| s.course == Some(c.id)) {
                return s.track.clone();
            }
        }
        name.to_string()
    }

    /// Practice and stored laps under a name written differently than the stored layout (the
    /// race picked from the calendar): moved to the layout's name. Laps refused only because of
    /// the name ("another layout") count again when they are not much slower than the best of them.
    pub fn adopt_names(&mut self) -> bool {
        let mut changed = false;
        let cur = self.canonical(&self.saved.track);
        if cur != self.saved.track {
            self.saved.track = cur;
            changed = true;
        }
        let names: Vec<String> =
            self.saved.laps.iter().map(|l| l.track.clone()).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        for n in names {
            let c = self.canonical(&n);
            if c == n {
                continue;
            }
            let best = self.saved.laps.iter().filter(|l| l.track == n).map(|l| l.ms).min().unwrap_or(0);
            for l in self.saved.laps.iter_mut().filter(|l| l.track == n) {
                l.track = c.clone();
                if l.wrong_layout {
                    l.wrong_layout = false;
                    // What else made it unclean is not known: a lap near the best of them is clean
                    l.clean = l.ms > 0 && (l.ms as f64) <= best as f64 * 1.04;
                }
            }
            changed = true;
        }
        if changed {
            self.save();
        }
        changed
    }

    /// Length (m) of the layout stored for the track name.
    pub fn track_length(&self, track: &str) -> Option<f32> {
        let key = track_key(track);
        self.saved.shapes.iter().find(|s| track_key(&s.track) == key).map(|s| s.length_m).filter(|l| *l > 0.0)
    }

    pub fn set_life(&mut self, car: i32, track: &str, compound: &str, wear_mult: f32, life: Option<u32>) {
        let key = life_key(car, track, compound, wear_mult);
        match life.filter(|l| *l > 0) {
            Some(l) => self.saved.life.insert(key, l),
            None => self.saved.life.remove(&key),
        };
        self.save();
    }

    /// Leave a lap out of the figures (or take it back).
    pub fn toggle_lap(&mut self, index: usize) {
        if let Some(l) = self.saved.laps.get_mut(index) {
            l.counted = !l.counted;
            self.save();
        }
    }

    /// The car with the most practice laps on the track (when the race car is not known yet).
    pub fn main_car(&self, track: &str) -> Option<i32> {
        let key = track_key(track);
        let mut count: BTreeMap<i32, usize> = BTreeMap::new();
        for l in self.saved.laps.iter().filter(|l| track_key(&l.track) == key && l.counted && l.clean) {
            *count.entry(l.car).or_default() += 1;
        }
        count.into_iter().max_by_key(|(_, n)| *n).map(|(c, _)| c)
    }

    /// Figures for a car on a track at the given multipliers.
    pub fn summary(&self, car: i32, setup: &str, track: &str, wear_mult: f32, fuel_mult: f32, fuel_s: f32) -> Summary {
        let key = track_key(track);
        let mut laps: Vec<&PracticeLap> = self
            .saved
            .laps
            .iter()
            .filter(|l| {
                l.car == car
                    && l.setup == setup
                    && track_key(&l.track) == key
                    && same_mult(l.wear_mult, wear_mult)
                    && same_mult(l.fuel_mult, fuel_mult)
                    && l.clean
                    && l.counted
            })
            .collect();
        burning_only(&mut laps);
        let mut names: Vec<String> = laps.iter().map(|l| l.compound.clone()).collect();
        names.sort();
        names.dedup();
        let mut compounds: Vec<CompoundStats> = names
            .iter()
            .map(|c| {
                let all: Vec<&&PracticeLap> = laps.iter().filter(|l| &l.compound == c).collect();
                let mut times: Vec<f32> = all.iter().map(|l| l.ms as f32 / 1000.0).collect();
                let typical = median(&mut times).unwrap_or(0.0);
                // Mistakes (spin, off, traffic) out
                let ok: Vec<&&&PracticeLap> =
                    all.iter().filter(|l| (l.ms as f32 / 1000.0) <= typical + OUTLIER_S.max(typical * OUTLIER_SHARE)).collect();
                let points: Vec<(f32, f32)> = ok.iter().map(|l| (l.age as f32, l.ms as f32 / 1000.0)).collect();
                let (min_age, max_age) = ok.iter().fold((u32::MAX, 0), |(lo, hi), l| (lo.min(l.age), hi.max(l.age)));
                let mean_age = points.iter().map(|p| p.0).sum::<f32>() / points.len().max(1) as f32;
                let mean_t = points.iter().map(|p| p.1).sum::<f32>() / points.len().max(1) as f32;
                // Wear within each run (one set of tyres), the lighter tank taken out
                // (see [`super::degr`]); a plain line over all laps hides the wear completely
                let obs = runs(&ok);
                let deg = (points.len() >= FIT_LAPS && max_age.saturating_sub(min_age) >= FIT_SPAN)
                    .then(|| super::degr::run_fit(&obs, fuel_s))
                    .flatten();
                // Time on new tyres with half a tank (50 l): compounds compared at the same load
                let mean_fuel = obs.iter().map(|o| o.fuel).sum::<f32>() / obs.len().max(1) as f32;
                let base = match deg {
                    Some(d) => Some(mean_t - fuel_s * (mean_fuel - 50.0) - d * mean_age),
                    // Too few laps for a slope: typical time back to new tyres at the default rate
                    None if !points.is_empty() => Some(typical - super::DEFAULT_DEG * mean_age),
                    None => None,
                };
                let mut fuel: Vec<f32> = ok.iter().map(|l| l.fuel).filter(|f| *f > 0.0).collect();
                CompoundStats {
                    compound: c.clone(),
                    laps: ok.len(),
                    best_ms: ok.iter().map(|l| l.ms).min(),
                    typical_ms: (!ok.is_empty()).then_some((typical * 1000.0).round() as i32),
                    base,
                    deg,
                    pace: None,
                    fuel_per_lap: median(&mut fuel),
                    max_age: if ok.is_empty() { 0 } else { max_age + 1 },
                    life: self.saved.life.get(&life_key(car, track, c, wear_mult)).copied(),
                    last: None,
                    stale: None,
                }
            })
            .collect();
        let fastest = compounds.iter().filter_map(|c| c.base).fold(f32::MAX, f32::min);
        for c in &mut compounds {
            c.pace = c.base.map(|b| b - fastest);
        }
        // A compound driven only in older sessions: how much faster the driver got since then
        // on the most driven compound (median lap before and after its last lap)
        let last_at = |c: &str| laps.iter().filter(|l| l.compound == c).map(|l| l.at.as_str()).max().map(str::to_string);
        if let Some(fast) = compounds.iter().max_by_key(|c| c.laps).map(|c| c.compound.clone()) {
            for c in compounds.iter_mut().filter(|c| c.compound != fast && c.pace.is_some()) {
                let Some(last) = last_at(&c.compound) else { continue };
                let split = |after: bool| {
                    laps.iter()
                        .filter(|l| l.compound == fast && (l.at.as_str() > last.as_str()) == after)
                        .map(|l| l.ms as f32 / 1000.0)
                        .collect::<Vec<_>>()
                };
                let (mut before, mut after) = (split(false), split(true));
                if before.len() >= STALE_LAPS && after.len() >= STALE_LAPS {
                    let d = median(&mut before).unwrap_or(0.0) - median(&mut after).unwrap_or(0.0);
                    c.stale = (d >= STALE_S).then_some(d);
                }
            }
        }
        for c in &mut compounds {
            c.last = last_at(&c.compound).map(|a| a.chars().take(10).collect());
        }
        // Compounds with only a life entered (not driven yet) still show up
        let prefix = format!("{car}|{key}|");
        for (k, life) in &self.saved.life {
            if let Some(rest) = k.strip_prefix(&prefix) {
                let mut parts = rest.split('|');
                let (Some(c), Some(w)) = (parts.next(), parts.next().and_then(|w| w.parse::<f32>().ok())) else { continue };
                if same_mult(w, wear_mult) && !compounds.iter().any(|x| x.compound == c) {
                    compounds.push(CompoundStats { compound: c.to_string(), life: Some(*life), ..Default::default() });
                }
            }
        }
        compounds.sort_by_key(|c| order(&c.compound));
        // Fuel: the latest laps – the consumption rises as the driver gets faster and fuller on
        // the throttle, an average over weeks of practice is too low for the race
        let mut recent: Vec<&&PracticeLap> = laps.iter().filter(|l| l.fuel > 0.0).collect();
        recent.sort_by(|a, b| a.at.cmp(&b.at));
        let mut fuel: Vec<f32> = recent[recent.len().saturating_sub(FUEL_RECENT)..].iter().map(|l| l.fuel).collect();
        Summary { car, track: track.to_string(), wear_mult, fuel_mult, compounds, fuel_per_lap: median(&mut fuel) }
    }
}

fn life_key(car: i32, track: &str, compound: &str, wear_mult: f32) -> String {
    format!("{car}|{}|{}|{}", track_key(track), compound.to_uppercase(), wear_mult)
}

/// Racing before sport before comfort, soft before hard.
fn order(c: &str) -> (usize, usize) {
    let mut ch = c.chars();
    let kind = ch.next().map_or(9, |k| "RSC".find(k).unwrap_or(9));
    let hard = ch.next().map_or(9, |h| "SMH".find(h).unwrap_or(9));
    (kind, hard)
}

/// Result of [`Practice::layout_check`].
#[derive(Debug, Clone, PartialEq)]
pub enum LayoutCheck {
    Fits,
    /// The lap fits another stored track
    Other(String),
    /// The race track is stored and the lap does not fit it (nor any other stored track)
    Different,
    /// Nothing to compare with
    Unknown,
}

/// Layout among `shapes` that the positions of a lap fit, if any.
pub fn track_of(shapes: &[Shape], pts: &[[f32; 2]]) -> Option<String> {
    best_fit(shapes, pts).map(|s| s.track.clone())
}

/// The stored layout that fits the lap best.
pub fn best_fit<'a>(shapes: &'a [Shape], pts: &[[f32; 2]]) -> Option<&'a Shape> {
    if pts.len() < 50 {
        return None;
    }
    shapes.iter().filter_map(|s| shape_fit(pts, &s.pts).map(|d| (s, d))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(s, _)| s)
}

fn dist(a: &[f32; 2], b: &[f32; 2]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

/// Every n-th point, so at most `max` are left
fn thin(v: &[[f32; 2]], max: usize) -> Vec<[f32; 2]> {
    let step = v.len().div_ceil(max.max(1)).max(1);
    v.iter().step_by(step).copied().collect()
}

/// Nearest point of `line` to `p`: index and distance.
fn nearest(line: &[[f32; 2]], p: &[f32; 2]) -> (usize, f32) {
    line.iter().enumerate().map(|(i, q)| (i, dist(p, q))).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((0, f32::MAX))
}

/// Direction of travel at point `i` of an ordered line
fn tangent(line: &[[f32; 2]], i: usize) -> [f32; 2] {
    let (a, b) = (line[i.saturating_sub(1)], line[(i + 1).min(line.len() - 1)]);
    [b[0] - a[0], b[1] - a[1]]
}

/// Does a lap (ordered positions) fit a stored layout (ordered positions)? `Some(mean distance)`
/// when the lap covers the layout over its whole length (no stretch of it left out: a chicane
/// is a different layout), most of the lap lies on the layout, and it is driven the same way
/// round (a reverse layout is a different layout).
pub fn shape_fit(lap: &[[f32; 2]], shape: &[[f32; 2]]) -> Option<f32> {
    let m = fit_metrics(lap, shape)?;
    (m.shape_cover >= FIT_SHAPE_COVER && m.longest_gap_m <= FIT_SHAPE_GAP_M && m.direction >= FIT_DIRECTION && m.lap_cover >= FIT_LAP_COVER)
        .then_some(m.mean_m)
}

/// How a lap lies on a stored layout (see [`shape_fit`]).
#[derive(Debug, Clone, Copy)]
pub struct FitMetrics {
    /// Share of the layout the lap covers, longest stretch of it left out (m)
    pub shape_cover: f32,
    pub longest_gap_m: f32,
    /// Share of the covered points driven the same way round
    pub direction: f32,
    /// Share of the lap on the layout
    pub lap_cover: f32,
    pub mean_m: f32,
}

pub fn fit_metrics(lap: &[[f32; 2]], shape: &[[f32; 2]]) -> Option<FitMetrics> {
    if lap.len() < 10 || shape.len() < 10 {
        return None;
    }
    let lap = thin(lap, 1500);
    let shape = thin(shape, 1500);
    let (mut covered, mut agree, mut sum) = (0usize, 0usize, 0f32);
    // Stretches of the layout the lap leaves out: (first point, points, metres)
    let mut gaps: Vec<(usize, usize, f32)> = Vec::new();
    for (i, p) in shape.iter().enumerate() {
        let (j, d) = nearest(&lap, p);
        if d <= FIT_TOL_M {
            covered += 1;
            sum += d;
            let (t, u) = (tangent(&shape, i), tangent(&lap, j));
            if t[0] * u[0] + t[1] * u[1] > 0.0 {
                agree += 1;
            }
        } else {
            let step = if i > 0 { dist(p, &shape[i - 1]) } else { 0.0 };
            match gaps.last_mut() {
                Some(g) if g.0 + g.1 == i => {
                    g.1 += 1;
                    g.2 += step;
                }
                _ => gaps.push((i, 1, step)),
            }
        }
    }
    // A stretch at the line (where a stored lap starts and ends) is the grid of a standing start
    // or the pit lane: the lap is still this layout. A layout variant differs inside the lap.
    let n = shape.len();
    // Arc length along the layout up to each point
    let mut arc = vec![0f32; n];
    for i in 1..n {
        arc[i] = arc[i - 1] + dist(&shape[i], &shape[i - 1]);
    }
    let total = arc[n - 1];
    let touches = |g: &(usize, usize, f32)| arc[g.0] <= FIT_NEAR_LINE_M || total - arc[g.0 + g.1 - 1] <= FIT_NEAR_LINE_M;
    let at_line: (usize, f32) = gaps.iter().filter(|g| touches(g)).fold((0, 0.0), |a, g| (a.0 + g.1, a.1 + g.2));
    let excused = if at_line.1 <= FIT_LINE_GAP_M { at_line.0 } else { 0 };
    let longest =
        gaps.iter().filter(|g| excused == 0 || !touches(g)).map(|g| g.2).chain((excused == 0).then_some(at_line.1)).fold(0f32, f32::max);
    let sample = thin(&lap, 200);
    let on = sample.iter().filter(|p| nearest(&shape, p).1 <= FIT_TOL_M).count();
    Some(FitMetrics {
        shape_cover: covered as f32 / (n - excused).max(1) as f32,
        longest_gap_m: longest,
        direction: agree as f32 / covered.max(1) as f32,
        lap_cover: on as f32 / sample.len().max(1) as f32,
        mean_m: sum / covered.max(1) as f32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn practice() -> Practice {
        let mut p = Practice::load(None);
        p.saved.active = true;
        p.saved.track = "Nürburgring GP".into();
        p.saved.wear_mult = 6.0;
        p.saved.fuel_mult = 3.0;
        p
    }

    /// `n` laps on a new set: base + deg·age, `fuel` per lap
    fn stint(p: &mut Practice, compound: &str, n: u32, base: f32, deg: f32, fuel: f32) {
        p.new_set(Some(compound));
        for age in 0..n {
            p.lap_done(3475, "", fuel, false, Some(((base + deg * age as f32) * 1000.0) as i32), true);
        }
    }

    #[test]
    fn laps_without_a_compound_take_the_last_one_or_are_counted_as_missed() {
        let mut p = practice();
        p.saved.compound = None;
        p.lap_done(3475, "", 6.9, false, Some(160_000), true);
        assert_eq!((p.saved.laps.len(), p.missed_laps), (0, 1));
        stint(&mut p, "SM", 2, 161.0, 0.0, 6.9);
        // The compound forgotten (a restart of the server, say): the last one of this car here
        p.saved.compound = None;
        p.lap_done(3475, "", 6.9, false, Some(161_500), true);
        assert_eq!(p.saved.laps.last().map(|l| l.compound.as_str()), Some("SM"));
        assert_eq!(p.missed_laps, 0);
        // Another car: nothing to go by
        p.saved.compound = None;
        p.lap_done(9999, "", 6.9, false, Some(161_500), true);
        assert_eq!(p.missed_laps, 1);
    }

    #[test]
    fn pace_degradation_and_fuel_per_compound() {
        let mut p = practice();
        stint(&mut p, "SS", 8, 160.0, 0.30, 6.9);
        stint(&mut p, "SM", 10, 161.0, 0.12, 6.9);
        // A spin: way off, ignored
        p.lap_done(3475, "", 6.9, false, Some(175_000), true);
        let s = p.summary(3475, "", "nurburgring gp", 6.0, 3.0, crate::strategy::degr::DEFAULT_FUEL_S);
        let ss = s.compounds.iter().find(|c| c.compound == "SS").unwrap();
        let sm = s.compounds.iter().find(|c| c.compound == "SM").unwrap();
        assert_eq!(s.compounds[0].compound, "SS"); // soft first
                                                   // Lap times as given (0.30 and 0.12 per lap) while the tank empties by 6.9 l a lap: the
                                                   // tyres lose that plus the 0.04 s × 6.9 l the lighter car gains
        assert!((ss.deg.unwrap() - (0.30 + 0.04 * 6.9)).abs() < 0.01, "{ss:?}");
        assert!((sm.deg.unwrap() - (0.12 + 0.04 * 6.9)).abs() < 0.01, "{sm:?}");
        assert!(ss.pace.unwrap().abs() < 0.01 && (sm.pace.unwrap() - 1.0).abs() < 0.02, "{s:?}");
        assert!((s.fuel_per_lap.unwrap() - 6.9).abs() < 1e-4);
        assert_eq!(sm.laps, 10);
        // Other multipliers: nothing
        assert!(p.summary(3475, "", "Nürburgring GP", 1.0, 1.0, crate::strategy::degr::DEFAULT_FUEL_S).compounds.is_empty());
    }

    #[test]
    fn old_compound_pace_is_flagged_and_fuel_comes_from_the_latest_laps() {
        let mut p = practice();
        // 1 Nov: SS and SM; 16 Nov: SS only, 2 s faster and burning more fuel (flat out)
        stint(&mut p, "SS", 6, 160.0, 0.0, 6.9);
        stint(&mut p, "SM", 10, 161.5, 0.0, 6.9);
        stint(&mut p, "SS", 8, 158.0, 0.0, 7.8);
        for (i, l) in p.saved.laps.iter_mut().enumerate() {
            l.at = if i < 16 { format!("2026-11-01 20:{i:02}") } else { format!("2026-11-16 20:{i:02}") };
        }
        let s = p.summary(3475, "", "Nürburgring GP", 6.0, 3.0, crate::strategy::degr::DEFAULT_FUEL_S);
        let sm = s.compounds.iter().find(|c| c.compound == "SM").unwrap();
        assert_eq!(sm.last.as_deref(), Some("2026-11-01"));
        assert!((sm.stale.unwrap() - 2.0).abs() < 0.01, "{sm:?}");
        assert_eq!(s.compounds.iter().find(|c| c.compound == "SS").unwrap().stale, None);
        // The latest 15 laps: 8 at 7.8 and 7 at 6.9 → 7.8 (the median over all 24 laps: 6.9)
        assert!((s.fuel_per_lap.unwrap() - 7.8).abs() < 1e-4, "{s:?}");
    }

    #[test]
    fn pit_and_out_laps_are_not_clean_and_ai_laps_not_counted() {
        let mut p = practice();
        p.new_set(Some("RM"));
        p.lap_done(1, "", 7.0, false, Some(100_000), false); // short first lap
        p.pit();
        p.lap_done(1, "", 5.0, false, Some(130_000), true); // in-lap
        p.lap_done(1, "", 7.0, false, Some(110_000), true); // out-lap
        p.lap_done(1, "", 7.0, false, Some(101_000), true); // clean
        p.saved.counting = false;
        p.lap_done(1, "", 7.0, false, Some(99_000), true); // automat
        let clean: Vec<bool> = p.saved.laps.iter().map(|l| l.clean && l.counted).collect();
        assert_eq!(clean, [false, false, false, true, false]);
        // Another car: the set starts from new
        p.saved.counting = true;
        p.lap_done(2, "", 7.0, false, Some(99_000), true);
        assert_eq!(p.saved.laps.last().unwrap().age, 0);
        let s = p.summary(1, "", "Nürburgring GP", 6.0, 3.0, crate::strategy::degr::DEFAULT_FUEL_S);
        assert_eq!(s.compounds[0].laps, 1);
        assert_eq!(s.compounds[0].deg, None); // not enough laps
    }

    #[test]
    fn track_is_recognised_by_its_shape() {
        let circle = |r: f32, dx: f32| -> Vec<(f32, f32)> {
            (0..1000).map(|i| i as f32 / 1000.0 * std::f32::consts::TAU).map(|a| (r * a.cos() + dx, r * a.sin())).collect()
        };
        let mut p = practice();
        p.shape(&circle(500.0, 0.0));
        assert_eq!(p.saved.shapes.len(), 1);
        assert!((p.track_length("nurburgring gp").unwrap() - 3141.0).abs() < 5.0);
        // A shape without a length (older version) gets one from the next lap that fits
        p.saved.shapes[0].length_m = 0.0;
        assert_eq!(p.track_length("Nürburgring GP"), None);
        p.shape(&circle(500.0, 1.0));
        assert!(p.track_length("Nürburgring GP").is_some());
        p.saved.track.clear();
        p.shape(&circle(500.0, 3.0)); // same layout, slightly different line
        assert_eq!(p.saved.track, "Nürburgring GP");
        p.saved.track.clear();
        p.shape(&circle(800.0, 0.0)); // another track: not recognised, nothing stored without a name
        assert_eq!((p.saved.track.as_str(), p.saved.shapes.len()), ("", 1));
    }

    #[test]
    fn life_is_kept_per_car_track_compound_and_wear() {
        let mut p = practice();
        p.set_life(7, "Nürburgring GP", "ss", 6.0, Some(9));
        let s = p.summary(7, "", "NURBURGRING GP", 6.0, 3.0, crate::strategy::degr::DEFAULT_FUEL_S);
        assert_eq!(s.compounds.len(), 1);
        assert_eq!((s.compounds[0].compound.as_str(), s.compounds[0].life), ("SS", Some(9)));
        assert!(p.summary(7, "", "Nürburgring GP", 1.0, 3.0, crate::strategy::degr::DEFAULT_FUEL_S).compounds.is_empty());
    }

    #[test]
    fn automatic_practice_follows_the_track_it_recognises() {
        let circle = |r: f32| -> Vec<(f32, f32)> {
            (0..1000).map(|i| i as f32 / 1000.0 * std::f32::consts::TAU).map(|a| (r * a.cos(), r * a.sin())).collect()
        };
        let square = |a: f32| -> Vec<(f32, f32)> {
            (0..1000)
                .map(|i| {
                    let t = i as f32 / 250.0;
                    match t as i32 {
                        0 => (a * t, 0.0),
                        1 => (a, a * (t - 1.0)),
                        2 => (a * (3.0 - t), a),
                        _ => (0.0, a * (4.0 - t)),
                    }
                })
                .collect()
        };
        let mut p = practice();
        p.saved.active = true;
        p.new_set(Some("RS"));
        p.set_track("Interlagos");
        p.shape(&circle(680.0));
        p.set_track("Seaside");
        p.shape(&square(1300.0));
        assert_eq!(p.saved.shapes.len(), 2);
        // Practice still on Seaside, the lap is on the stored Interlagos: practice goes there
        p.shape(&circle(680.0));
        assert_eq!(p.saved.track, "Interlagos");
        assert!(p.layout_warning.is_none());
        // A shape like none stored under a stored name: asked for, the answer becomes the track
        p.shape(&circle(300.0));
        assert!(p.question.as_ref().is_some_and(|q| q.for_name));
        assert!(p.layout_warning.as_deref().unwrap().contains("Nová trať"));
    }

    #[test]
    fn a_new_track_under_a_name_chosen_long_ago_is_asked_for() {
        let circle = |r: f32| -> Vec<(f32, f32)> {
            (0..1000).map(|i| i as f32 / 1000.0 * std::f32::consts::TAU).map(|a| (r * a.cos(), r * a.sin())).collect()
        };
        let mut p = practice();
        p.saved.active = true;
        p.new_set(Some("RS"));
        // "Dragon Trail" chosen days ago for a race; today an Interlagos time trial (~4.3 km)
        p.set_track("Dragon Trail");
        p.saved.track_set = "2026-12-01 20:00".into();
        p.shape(&circle(686.0));
        p.lap_done(1, "", 0.0, false, Some(94_337), true);
        assert!(p.saved.shapes.iter().all(|s| s.track != "Dragon Trail"), "not stored under the old name");
        assert!(p.layout_warning.as_deref().unwrap().contains("Nová trať"));
        assert!(!p.saved.laps.last().unwrap().clean);
        let q = p.question.as_ref().unwrap();
        assert!(q.for_name && q.candidates.contains(&152), "{:?}", q.candidates); // Interlagos offered
        assert_eq!(p.answer(152).unwrap(), "Autodromo de Interlagos");
        assert_eq!(p.saved.track, "Autodromo de Interlagos");
        p.shape(&circle(686.0));
        p.lap_done(1, "", 0.0, false, Some(94_000), true);
        assert!(p.layout_warning.is_none() && p.saved.laps.last().unwrap().clean);
        // A name chosen just now names the new track at once
        p.set_track("Fuji");
        p.shape(&circle(720.0));
        assert!(p.saved.shapes.iter().any(|s| s.track == "Fuji"));
    }

    #[test]
    fn a_personal_record_is_noticed() {
        let mut p = practice();
        p.new_set(Some("RS"));
        assert!(p.lap_done(1, "", 7.0, false, Some(122_000), true));
        assert!(p.record_candidate().is_none(), "the first lap is no record");
        p.lap_done(1, "", 7.0, false, Some(121_500), true);
        assert_eq!(p.record_candidate().map(|r| (r.1, r.2)), Some((121_500, 122_000)));
        // Another car: its own records
        p.lap_done(2, "", 7.0, false, Some(119_000), true);
        assert!(p.record_candidate().is_none());
        assert!(!p.lap_done(1, "", 7.0, false, None, true), "no time: nothing stored");
    }

    #[test]
    fn laps_on_a_wrong_compound_are_relabelled() {
        let mut p = practice();
        p.new_set(Some("RS"));
        p.lap_done(1, "", 8.0, false, Some(123_000), true);
        p.lap_done(1, "", 8.0, false, Some(122_000), true);
        assert_eq!(p.relabel("rs", "ss"), 2);
        assert!(p.saved.laps.iter().all(|l| l.compound == "SS"));
        assert_eq!(p.saved.compound.as_deref(), Some("SS"));
    }

    #[test]
    fn a_slow_first_lap_after_lap_zero_is_an_out_lap() {
        let mut p = practice();
        p.new_set(Some("RS"));
        p.lap_start(59.0, true); // from the pit exit, no stop detected
        p.lap_done(1, "", 26.7, false, Some(475_337), true);
        p.lap_start(150.0, false);
        p.lap_done(1, "", 26.0, false, Some(470_000), true);
        p.lap_start(242.0, true); // a flying start after lap 0 (time trial run-up)
        p.lap_done(1, "", 0.0, false, Some(95_000), true);
        let flags: Vec<(bool, bool)> = p.saved.laps.iter().map(|l| (l.out, l.clean)).collect();
        assert_eq!(flags, [(true, false), (false, true), (false, true)]);
    }

    #[test]
    fn a_pit_lap_far_off_the_stored_length_is_another_layout() {
        let circle = |r: f32| -> Vec<(f32, f32)> {
            (0..1000).map(|i| i as f32 / 1000.0 * std::f32::consts::TAU).map(|a| (r * a.cos(), r * a.sin())).collect()
        };
        let mut p = practice();
        p.new_set(Some("RS"));
        p.shape(&circle(670.0)); // 4.2 km layout stored
        p.lap_done(1, "", 7.0, false, Some(95_000), true);
        // Start from the pit on a 5.1 km layout: the pit lap and the next one are not compared
        // point by point, but their length gives them away
        p.pit();
        p.shape(&circle(815.0));
        p.lap_done(1, "", 7.7, false, Some(130_800), true);
        p.lap_start(173.0, false);
        p.shape(&circle(815.0));
        p.lap_done(1, "", 7.7, false, Some(125_400), true);
        assert!(p.layout_warning.as_deref().unwrap().contains("jiná varianta"));
        let flags: Vec<(bool, bool)> = p.saved.laps.iter().map(|l| (l.clean, l.wrong_layout)).collect();
        assert_eq!(flags, [(true, false), (false, true), (false, true)]);
        // A pit lap of the stored layout stays as it was
        p.pit();
        p.shape(&circle(675.0));
        p.lap_done(1, "", 7.0, false, Some(110_000), true);
        assert!(!p.saved.laps.last().unwrap().wrong_layout);
    }

    #[test]
    fn another_layout_under_the_same_name_is_not_mixed() {
        let circle = |r: f32| -> Vec<(f32, f32)> {
            (0..1000).map(|i| i as f32 / 1000.0 * std::f32::consts::TAU).map(|a| (r * a.cos(), r * a.sin())).collect()
        };
        let mut p = practice();
        p.saved.auto = false; // the driver names the tracks
        p.new_set(Some("SS"));
        p.shape(&circle(500.0)); // GP layout, stored
        p.lap_done(1, "", 7.0, false, Some(100_000), true);
        p.shape(&circle(900.0)); // other layout, same name
        p.lap_done(1, "", 7.0, false, Some(200_000), true);
        assert!(p.layout_warning.as_deref().unwrap().contains("jiný tvar"));
        let flags: Vec<(bool, bool)> = p.saved.laps.iter().map(|l| (l.clean, l.wrong_layout)).collect();
        assert_eq!(flags, [(true, false), (false, true)]);
        // Named as its own layout: stored separately, laps count again
        p.saved.track = "Nürburgring Nordschleife".into();
        p.shape(&circle(900.0));
        p.lap_done(1, "", 7.0, false, Some(200_000), true);
        assert_eq!(p.saved.shapes.len(), 2);
        assert!(p.layout_warning.is_none() && p.saved.laps[2].clean);
        // Back on GP but still named Nordschleife: the lap belongs to the other name
        p.shape(&circle(500.0));
        assert!(p.layout_warning.as_deref().unwrap().contains("„Nürburgring GP“"));
    }

    #[test]
    fn calendar_name_is_mapped_to_the_stored_layout() {
        let mut p = practice();
        p.saved.shapes.push(Shape { track: "Spa-Francorchamps".into(), pts: vec![], length_m: 7004.0, course: None });
        assert_eq!(loose_key("Circuit de Spa-Francorchamps"), loose_key("Spa-Francorchamps"));
        assert_eq!(p.canonical("Circuit de Spa-Francorchamps"), "Spa-Francorchamps");
        assert_eq!(p.canonical("  "), "");
        // Not stored and not like anything stored: kept as it is
        assert_eq!(p.canonical("Suzuka Circuit"), "Suzuka Circuit");
        // Laps from the calendar name, refused as "another layout": moved, near-best ones clean
        p.saved.track = "Circuit de Spa-Francorchamps".into();
        p.new_set(Some("RS"));
        for ms in [131_000, 132_000, 150_000] {
            p.lap_done(1, "", 12.0, false, Some(ms), true);
        }
        for l in p.saved.laps.iter_mut() {
            l.wrong_layout = true;
            l.clean = false;
        }
        assert!(p.adopt_names());
        assert_eq!(p.saved.track, "Spa-Francorchamps");
        let flags: Vec<(&str, bool, bool)> = p.saved.laps.iter().map(|l| (l.track.as_str(), l.clean, l.wrong_layout)).collect();
        assert_eq!(flags, [("Spa-Francorchamps", true, false), ("Spa-Francorchamps", true, false), ("Spa-Francorchamps", false, false)]);
        assert!(!p.adopt_names());
    }

    fn ring(r: f32, n: usize) -> Vec<[f32; 2]> {
        (0..n).map(|i| i as f32 / n as f32 * std::f32::consts::TAU).map(|a| [r * a.cos(), r * a.sin()]).collect()
    }

    #[test]
    fn a_reverse_layout_and_a_chicane_are_other_layouts() {
        let gp = ring(700.0, 400); // ~4.4 km, a point every 11 m
        assert!(shape_fit(&ring(704.0, 900), &gp).is_some(), "the same layout on another line");
        let reverse: Vec<[f32; 2]> = gp.iter().rev().copied().collect();
        assert!(shape_fit(&reverse, &gp).is_none(), "driven the other way round");
        // A chicane: 150 m of the lap 35 m off the line
        let chicane: Vec<[f32; 2]> = ring(700.0, 400)
            .into_iter()
            .enumerate()
            .map(|(i, p)| if (100..114).contains(&i) { [p[0] * 1.05, p[1] * 1.05] } else { p })
            .collect();
        assert!(shape_fit(&chicane, &gp).is_none() && shape_fit(&gp, &chicane).is_none());
        // An excursion of a spin (40 m off for 60 m) is still the layout
        let spin: Vec<[f32; 2]> = ring(700.0, 400)
            .into_iter()
            .enumerate()
            .map(|(i, p)| if (200..205).contains(&i) { [p[0] * 1.06, p[1] * 1.06] } else { p })
            .collect();
        assert!(shape_fit(&spin, &gp).is_some());
    }

    #[test]
    fn an_unknown_lap_asks_for_its_track() {
        let mut p = Practice::load(None);
        p.saved.active = true;
        // ~4.57 km, the length of a Barcelona lap
        let lap: Vec<(f32, f32)> = ring(728.0, 4000).iter().map(|q| (q[0], q[1])).collect();
        p.shape(&lap);
        let q = p.question.clone().expect("asked");
        assert!(q.candidates.contains(&874) && q.candidates.contains(&1249), "{:?}", q.candidates);
        assert_eq!(p.answer(874).unwrap(), "Circuit de Barcelona-Catalunya Grand Prix Layout");
        assert!(p.question.is_none());
        assert_eq!(p.saved.track, "Circuit de Barcelona-Catalunya Grand Prix Layout");
        // A race named by the base track only (the championship website) fits that layout...
        assert_eq!(p.layout_check("Circuit de Barcelona-Catalunya", &lap), LayoutCheck::Fits);
        // ...a race on the other layout does not
        assert!(matches!(p.layout_check("Circuit de Barcelona-Catalunya GP Layout No Chicane", &lap), LayoutCheck::Other(_)));
        // Answered twice for one layout: refused
        p.shape(&ring(300.0, 2000).iter().map(|q| (q[0], q[1])).collect::<Vec<_>>());
        assert!(p.answer(874).is_err());
    }

    #[test]
    fn a_race_named_by_its_base_track_finds_the_stored_layout() {
        let mut p = Practice::load(None);
        let bcn = "Circuit de Barcelona-Catalunya – GP bez šikany";
        p.saved.shapes.push(Shape { track: bcn.into(), pts: vec![], length_m: 4574.0, course: Some(1249) });
        p.saved.shapes.push(Shape { track: "Nürburgring".into(), pts: vec![], length_m: 5083.0, course: Some(349) });
        assert_eq!(p.stored_name("Circuit de Barcelona-Catalunya").as_deref(), Some(bcn));
        assert_eq!(p.stored_name("Circuit de Barcelona-Catalunya GP Layout No Chicane").as_deref(), Some(bcn));
        assert_eq!(p.stored_name("Circuit de Barcelona-Catalunya Grand Prix Layout"), None, "another layout");
        assert_eq!(p.stored_name("Nürburgring GP").as_deref(), Some("Nürburgring"));
        assert_eq!(p.stored_name(bcn).as_deref(), Some(bcn));
        assert_eq!(p.stored_name("Suzuka Circuit"), None);
    }

    #[test]
    fn stored_layouts_get_their_catalogue_layout() {
        assert_eq!(guess_course("Nürburgring", 5083.0), Some(349));
        assert_eq!(guess_course("Yas Marina Circuit", 5219.0), Some(2003));
        assert_eq!(guess_course("Circuit de Barcelona-Catalunya – GP bez šikany", 4573.7), Some(1249));
        assert_eq!(guess_course("Circuit de Barcelona-Catalunya", 4573.7), Some(874), "with the chicane unless said");
        // Horse Thief Mile or its reverse: the driver says which
        assert_eq!(guess_course("Willow Springs International Raceway", 1511.0), None);
    }
}
