//! Car names from the community database (github.com/ddm999/gt7info).

use std::collections::HashMap;
use std::sync::OnceLock;

static CARS: OnceLock<HashMap<i32, String>> = OnceLock::new();

/// Mistakes of the database, fixed here until it has them right (the file is replaced as a whole
/// on an update): 3660 is a Yangwang (BYD), listed under Xiaomi in 1.73.
const FIXES: &[(i32, &str)] = &[(3660, "Yangwang U9 Xtreme '26")];

fn load() -> HashMap<i32, String> {
    let makers: HashMap<&str, &str> = include_str!("../../data/maker.csv")
        .lines()
        .skip(1)
        .filter_map(|l| {
            let mut f = l.split(',');
            Some((f.next()?, f.next()?))
        })
        .collect();
    include_str!("../../data/cars.csv")
        .lines()
        .skip(1)
        .filter_map(|l| {
            let mut f = l.split(',');
            let id = f.next()?.parse().ok()?;
            let name = f.next()?;
            let maker = f.next().and_then(|m| makers.get(m)).copied().unwrap_or("");
            // Many names already start with the maker ("Ford GT '06", "Xiaomi VGT"): no "Ford Ford GT"
            let has_maker = !maker.is_empty() && name.to_lowercase().starts_with(&maker.to_lowercase());
            Some((id, if has_maker { name.to_string() } else { format!("{maker} {name}").trim().to_string() }))
        })
        .chain(FIXES.iter().map(|(id, n)| (*id, n.to_string())))
        .collect()
}

pub fn name(code: i32) -> Option<&'static str> {
    CARS.get_or_init(load).get(&code).map(String::as_str)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_maker_is_not_repeated() {
        assert_eq!(super::name(3656), Some("Xiaomi VGT"));
        assert_eq!(super::name(3660), Some("Yangwang U9 Xtreme '26"));
        assert_eq!(super::name(1426), Some("Ford GT '06"));
        assert_eq!(super::name(3657), Some("HRC Prelude Gr.3"));
        assert_eq!(super::name(3531), Some("AMG GT3 '20"));
    }
}
