use jiff::{
    Timestamp, Zoned,
    tz::{self, TimeZone},
};
use std::sync::OnceLock;
#[derive(Debug)]
pub struct Place {
    pub id: String,
    pub city: String,
    keywords: String,
}
pub fn city(id: &str) -> String {
    if id == "Etc/UTC" {
        "UTC".into()
    } else {
        id.rsplit('/').next().unwrap_or(id).replace('_', " ")
    }
}
pub fn normalize(s: &str) -> String {
    s.to_lowercase()
        .replace(['_', '/', '-'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
/// Keep distinct IANA cities even if their current rules agree. Old spellings
/// and synthetic names are search terms, not duplicate rows.
pub fn local_id(zone: &TimeZone) -> Option<&str> {
    let name = zone.iana_name()?;
    // zone.tab IDs take precedence over historical links.
    if canonical(name) {
        return Some(name);
    }
    include_str!("../assets/zone-links.tsv")
        .lines()
        .filter_map(|s| s.split_once('\t'))
        .find_map(|(id, alias)| (name == alias).then_some(id))
        .or(Some(name))
}

fn canonical(id: &str) -> bool {
    id == "Etc/UTC"
        || include_str!("../assets/zone-cities.txt")
            .lines()
            .any(|city| city == id)
}
pub fn known(id: &str) -> bool {
    // The bundle always contains zone.tab. Require an actual rule as well;
    // fallback handles newer installations and non-city names in the picker.
    if canonical(id) && zone(id).is_some() {
        return true;
    }
    catalog().iter().any(|p| p.id == id)
}
pub fn catalog() -> &'static [Place] {
    static DATA: OnceLock<Vec<Place>> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut aliases = std::collections::HashMap::<&str, Vec<&str>>::new();
        let mut linked = std::collections::HashSet::new();
        let cities: std::collections::HashSet<_> =
            include_str!("../assets/zone-cities.txt").lines().collect();
        for row in include_str!("../assets/zone-links.tsv").lines() {
            if let Some((zone, alias)) = row.split_once('\t')
                && !cities.contains(alias)
            {
                linked.insert(alias);
                aliases.entry(zone).or_default().push(alias);
            }
        }
        let mut out = vec![];
        // Restore historical links missing on some distributions.
        let mut seen = std::collections::HashSet::new();
        for name in tz::db().available().chain(bundle().available()) {
            let id = name.as_str();
            if !seen.insert(id.to_owned()) {
                continue;
            }
            if linked.contains(id)
                || !id.contains('/')
                || id.starts_with("posix/")
                || id.starts_with("right/")
                || id.starts_with("SystemV/")
                || id.starts_with("Etc/GMT")
            {
                continue;
            }
            let extras = match id {
                "America/New_York" => "nyc boston washington dc eastern",
                "America/Los_Angeles" => "la seattle san francisco pacific",
                "America/Chicago" => "dallas houston central",
                "America/Denver" => "mountain",
                "Asia/Tokyo" => "japan osaka",
                "Asia/Kolkata" => "india delhi new delhi mumbai bengaluru",
                "Asia/Shanghai" => "beijing china",
                "Asia/Dubai" => "uae abu dhabi",
                "Asia/Kathmandu" => "nepal",
                "Europe/London" => "britain england uk united kingdom",
                "Europe/Paris" => "france",
                "Europe/Berlin" => "germany munich",
                "Europe/Rome" => "italy milan",
                "Australia/Sydney" => "canberra",
                "Pacific/Auckland" => "new zealand wellington",
                "America/Sao_Paulo" => "são paulo brasil brazil rio de janeiro",
                "Etc/UTC" => "zulu coordinated universal time",
                _ => "",
            };
            let other = aliases.get(id).map(|a| a.join(" ")).unwrap_or_default();
            out.push(Place {
                id: id.to_owned(),
                city: city(id),
                keywords: normalize(&format!("{id} {extras} {other}")),
            });
        }
        out.sort_by_cached_key(|a| a.city.to_lowercase());
        out
    })
}
pub fn results(query: &str) -> Vec<&'static Place> {
    let pattern = normalize(query);
    if pattern.is_empty() {
        return catalog().iter().collect();
    }
    // Catalogue order breaks ties within each match class.
    let parts: Vec<_> = pattern.split_whitespace().collect();
    let (mut hits, mut prefix, mut other) = (Vec::new(), Vec::new(), Vec::new());
    for p in catalog()
        .iter()
        .filter(|p| parts.iter().all(|part| p.keywords.contains(part)))
    {
        let name = p.city.to_lowercase();
        if name == pattern || normalize(&p.id) == pattern {
            hits.push(p)
        } else if name.starts_with(&pattern) {
            prefix.push(p)
        } else {
            other.push(p)
        }
    }
    hits.extend(prefix);
    hits.extend(other);
    hits
}
/// Never add an arbitrary city from an empty query or ambiguous substring.
/// A single alias match or an exact city/IANA ID is a safe inline commit.
pub fn commit_target<'a>(query: &str, hits: &[&'a Place]) -> Option<&'a Place> {
    let pattern = normalize(query);
    if pattern.is_empty() {
        return None;
    }
    if let [only] = hits {
        return Some(*only);
    }
    let mut exact = hits
        .iter()
        .copied()
        .filter(|p| normalize(&p.city) == pattern || normalize(&p.id) == pattern);
    let first = exact.next()?;
    exact.next().is_none().then_some(first)
}
pub fn clock(z: &Zoned, twelve: bool) -> String {
    if twelve {
        format!(
            "{}:{:02} {}",
            (z.hour() + 11) % 12 + 1,
            z.minute(),
            if z.hour() < 12 { "AM" } else { "PM" }
        )
    } else {
        format!("{:02}:{:02}", z.hour(), z.minute())
    }
}
pub fn offset(z: &Zoned) -> String {
    let n = z.offset().seconds() / 60;
    if n == 0 {
        return "UTC".into();
    }
    format!(
        "UTC{}{:02}:{:02}",
        if n < 0 { "−" } else { "+" },
        n.abs() / 60,
        n.abs() % 60
    )
}
pub fn relation(here: &Zoned, there: &Zoned) -> String {
    let date = here.date();
    if date == there.date() {
        "Today".into()
    } else if date.tomorrow().ok() == Some(there.date()) {
        "Tomorrow".into()
    } else if date.yesterday().ok() == Some(there.date()) {
        "Yesterday".into()
    } else {
        there.strftime("%a %d %b").to_string()
    }
}
fn bundle() -> &'static tz::TimeZoneDatabase {
    static TZ: OnceLock<tz::TimeZoneDatabase> = OnceLock::new();
    TZ.get_or_init(tz::TimeZoneDatabase::bundled)
}
pub fn zone(id: &str) -> Option<TimeZone> {
    TimeZone::get(id).or_else(|_| bundle().get(id)).ok()
}
pub fn at(t: Timestamp, id: &str) -> Option<Zoned> {
    Some(t.to_zoned(zone(id)?))
}
