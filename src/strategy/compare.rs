//! Which car for the race: the cars driven in practice on the selected race's track, side by
//! side – pace, consistency, fuel, how long a set was driven and what the race would cost with
//! each (the plan of the race filled from that car's practice). Only laps with the race's
//! multipliers count where the race has them, so the fuel and the wear are those of the race.

use super::practice::{burning_only, track_key, PracticeLap};
use super::{fill_from_practice, pit_loss_of, plan, planner, planner_input, Live, Race, Saved, Strategy};
use serde::Serialize;

/// A lap this much slower than the car's median is a mistake: out of the pace figures
const MISTAKE_S: f32 = 1.5;
/// Fewer clean laps than this: the figures are a first impression
const FEW_LAPS: usize = 5;
/// A set driven for fewer laps than this says little about the wear
const SHORT_RUN: u32 = 8;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Car {
    pub car: i32,
    pub name: String,
    /// Clean laps counted
    pub laps: usize,
    pub best_ms: i32,
    pub median_ms: i32,
    /// Spread of the laps without mistakes (standard deviation), s
    pub spread_s: f32,
    /// Laps more than 1.5 s off the median
    pub mistakes: usize,
    /// Litres per lap (laps with consumption only)
    pub fuel_per_lap: Option<f32>,
    /// Most laps driven on one set
    pub longest_run: u32,
    /// Lap time change per lap over the last laps (negative: still getting faster), s
    pub trend_s: Option<f32>,
    /// The race with this car: estimated time (laps × typical lap + what the plan costs), s
    pub race_s: Option<f32>,
    /// Stops of the best plan and how it goes ("SS×12 → SS×11")
    pub stops: usize,
    pub plan: String,
    /// Behind the fastest car over the race, s
    pub behind_s: Option<f32>,
    /// What to keep in mind ("málo kol", "výdrž gum neověřená", "ještě se zrychluješ")
    pub notes: Vec<String>,
    pub last: String,
}

#[derive(Serialize, Clone, Debug, PartialEq, Default)]
pub struct Comparison {
    pub race: String,
    pub track: String,
    pub laps: Option<u32>,
    /// The multipliers the laps were taken with (None: any)
    pub wear_mult: Option<f32>,
    pub fuel_mult: Option<f32>,
    pub cars: Vec<Car>,
}

fn median(v: &mut [i32]) -> i32 {
    v.sort_unstable();
    let m = v.len() / 2;
    if v.len().is_multiple_of(2) {
        (v[m - 1] + v[m]) / 2
    } else {
        v[m]
    }
}

impl Strategy {
    pub fn compare_cars(&self) -> Comparison {
        let Some(race) = self.saved.race.clone() else { return Comparison::default() };
        let key = track_key(&race.track);
        let same = |a: Option<f32>, b: f32| a.is_none_or(|a| (a - b).abs() < 0.01);
        let wear = (!race.no_wear).then_some(race.tyre_wear).flatten();
        let fuel = (!race.no_fuel).then_some(race.fuel_mult).flatten();
        let laps: Vec<&PracticeLap> = self
            .practice
            .saved
            .laps
            .iter()
            .filter(|l| l.clean && l.counted && !l.wrong_layout && l.ms > 0 && track_key(&l.track) == key)
            .filter(|l| same(wear, l.wear_mult) && same(fuel, l.fuel_mult))
            .collect();
        let mut cars: Vec<i32> = laps.iter().map(|l| l.car).collect();
        cars.sort_unstable();
        cars.dedup();
        let mut out: Vec<Car> = cars.into_iter().filter_map(|c| self.car_figures(&race, c, &laps)).collect();
        let best = out.iter().filter_map(|c| c.race_s).min_by(f32::total_cmp);
        for c in &mut out {
            c.behind_s = c.race_s.zip(best).map(|(a, b)| a - b);
        }
        out.sort_by(|a, b| match (a.race_s, b.race_s) {
            (Some(x), Some(y)) => x.total_cmp(&y),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            _ => a.median_ms.cmp(&b.median_ms),
        });
        Comparison { race: race.name.clone(), track: race.track.clone(), laps: race.laps, wear_mult: wear, fuel_mult: fuel, cars: out }
    }

    fn car_figures(&self, race: &Race, car: i32, all: &[&PracticeLap]) -> Option<Car> {
        let mut mine: Vec<&PracticeLap> = all.iter().copied().filter(|l| l.car == car).collect();
        burning_only(&mut mine);
        if mine.is_empty() {
            return None;
        }
        let mut ms: Vec<i32> = mine.iter().map(|l| l.ms).collect();
        let med = median(&mut ms);
        let good: Vec<f32> = mine.iter().map(|l| l.ms as f32 / 1000.0).filter(|s| *s <= med as f32 / 1000.0 + MISTAKE_S).collect();
        let mean = good.iter().sum::<f32>() / good.len().max(1) as f32;
        let spread = (good.iter().map(|s| (s - mean).powi(2)).sum::<f32>() / good.len().max(1) as f32).sqrt();
        let fuel: Vec<f32> = mine.iter().map(|l| l.fuel).filter(|f| *f > 0.0).collect();
        let fpl = (!fuel.is_empty()).then(|| fuel.iter().sum::<f32>() / fuel.len() as f32);
        let longest = mine.iter().map(|l| l.age + 1).max().unwrap_or(0);
        // Trend: slope over the last 6 laps without mistakes, oldest first
        let recent: Vec<f32> = mine.iter().map(|l| l.ms as f32 / 1000.0).filter(|s| *s <= med as f32 / 1000.0 + MISTAKE_S).collect();
        let recent = &recent[recent.len().saturating_sub(6)..];
        let trend = (recent.len() >= 4).then(|| {
            let n = recent.len() as f32;
            let mx = (n - 1.0) / 2.0;
            let my = recent.iter().sum::<f32>() / n;
            let num: f32 = recent.iter().enumerate().map(|(i, y)| (i as f32 - mx) * (y - my)).sum();
            let den: f32 = (0..recent.len()).map(|i| (i as f32 - mx).powi(2)).sum();
            num / den
        });
        // The race with this car: its practice fills the race, the plan says what it costs
        let setup = self.setups.active_id(car);
        let (filled, _) = fill_from_practice(&self.practice, &self.saved.calibration, race, Some(car), &setup);
        let saved = Saved {
            race: Some(filled.clone()),
            calibration: self.saved.calibration.clone(),
            pit_samples: self.saved.pit_samples.clone(),
            ..Default::default()
        };
        let cap = if self.live.capacity > 0.0 { self.live.capacity } else { 100.0 };
        let live = Live { fuel: cap, capacity: cap, car_code: car, standing: true, ..Default::default() };
        let race_fpl = if race.no_fuel { None } else { filled.fuel_per_lap.or(fpl) };
        let p = plan(&saved, &live, race_fpl, None);
        let (pit_loss, _) = pit_loss_of(&saved);
        let best = planner_input(&saved, &live, &p, pit_loss).and_then(|i| planner::plan(&i).best);
        let race_s = race.laps.zip(best.as_ref()).map(|(n, b)| n as f32 * med as f32 / 1000.0 + b.cost);
        let plan_text = best
            .as_ref()
            .map(|b| b.stints.iter().map(|s| format!("{}×{}", s.compound, s.laps)).collect::<Vec<_>>().join(" → "))
            .unwrap_or_default();
        let mut notes = vec![];
        if mine.len() < FEW_LAPS {
            notes.push(format!("málo kol ({})", mine.len()));
        }
        if !race.no_wear && longest < SHORT_RUN {
            notes.push(format!("výdrž gum neověřená (nejdelší stint {longest} kol)"));
        }
        if trend.is_some_and(|t| t < -0.15) {
            notes.push("ještě se zrychluješ – tempo bude lepší".into());
        }
        if !race.no_fuel && fpl.is_none() {
            notes.push("spotřeba nezměřená".into());
        }
        Some(Car {
            car,
            name: crate::telemetry::cars::name(car).map(str::to_string).unwrap_or_else(|| format!("auto {car}")),
            laps: mine.len(),
            best_ms: mine.iter().map(|l| l.ms).min().unwrap_or(0),
            median_ms: med,
            spread_s: spread,
            mistakes: mine.len() - good.len(),
            fuel_per_lap: fpl,
            longest_run: longest,
            trend_s: trend,
            race_s,
            stops: best.as_ref().map_or(0, |b| b.stops.len()),
            plan: plan_text,
            behind_s: None,
            notes,
            last: mine.iter().map(|l| l.at.clone()).max().unwrap_or_default(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::practice::PracticeLap;

    fn lap(car: i32, age: u32, ms: i32, fuel: f32) -> PracticeLap {
        PracticeLap {
            at: format!("2026-12-16 14:{age:02}"),
            car,
            setup: String::new(),
            track: "Dragon Trail - Seaside".into(),
            compound: "SS".into(),
            age,
            ms,
            fuel,
            fuel_start: Some(100.0 - fuel * age as f32),
            wear_mult: 6.0,
            fuel_mult: 3.0,
            clean: true,
            counted: true,
            wrong_layout: false,
            pit: false,
            refuel_l: 0.0,
            out: false,
        }
    }

    #[test]
    fn cars_side_by_side_for_the_race() {
        let mut s = Strategy::load(None);
        s.saved.race = Some(Race {
            name: "Chorvatsko".into(),
            track: "Dragon Trail - Seaside".into(),
            laps: Some(23),
            tyre_wear: Some(6.0),
            fuel_mult: Some(3.0),
            refuel_rate: Some(3.0),
            pit_required: true,
            ..Default::default()
        });
        // BMW (16 Dec): 6 laps, ~2:02, 7.5 l; Audi: 13 laps, ~2:03, 7.25 l, one a mistake
        let bmw = [122_467, 121_641, 122_490, 122_706, 121_420, 121_097];
        for (i, ms) in bmw.iter().enumerate() {
            s.practice.saved.laps.push(lap(3551, i as u32, *ms, 7.5));
        }
        let audi = [123_150, 151_318, 127_343, 126_516, 122_242, 122_234, 122_383, 124_968, 122_439, 128_569, 122_288, 121_580, 123_000];
        for (i, ms) in audi.iter().enumerate() {
            s.practice.saved.laps.push(lap(1541, i as u32, *ms, 7.25));
        }
        // Another track and other multipliers: not counted
        let mut other = lap(3551, 0, 90_000, 7.0);
        other.track = "Spa-Francorchamps".into();
        s.practice.saved.laps.push(other);
        let mut weak = lap(3551, 0, 100_000, 7.0);
        weak.wear_mult = 1.0;
        s.practice.saved.laps.push(weak);

        let c = s.compare_cars();
        assert_eq!(c.cars.len(), 2);
        let (first, second) = (&c.cars[0], &c.cars[1]);
        assert_eq!(first.car, 3551, "{:?}", c.cars);
        assert_eq!((first.laps, first.best_ms), (6, 121_097));
        assert_eq!(second.mistakes, 5);
        assert!((second.fuel_per_lap.unwrap() - 7.25).abs() < 1e-4);
        assert!(first.notes.iter().any(|n| n.contains("výdrž gum neověřená")), "{:?}", first.notes);
        assert!(second.notes.iter().all(|n| !n.contains("výdrž")), "13 laps on a set: {:?}", second.notes);
        assert!(first.behind_s == Some(0.0) && second.behind_s.unwrap() > 10.0, "{:?}", c.cars);
        assert!(first.stops >= 1 && !first.plan.is_empty());
    }
}
