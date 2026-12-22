//! SideNav address search: a thin layer over [tachyon](https://github.com/marselnenaj/tachyon).
//!
//! One read-only, memory-mapped index file per region (`.idx`, built by `tachyon build --pbf`) next to the router's
//! `.snr`. A search returns [`Place`]s; [`Place::destination`] gives what the router needs: the point to drive to
//! and the street the route must end on (`sidenav_router::Options::target_street`).
//!
//! Why tachyon's points suit side-of-street routing: for a house number it returns the address node when there is
//! one (it sits at the entrance or the front of the building), not the building's centre, which is often closer to a
//! driveway or a back street than to the street of the address.
use serde::Deserialize;
use std::path::Path;
use tachyon::search::Query;
use tachyon::world::World;

/// What a search result is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A house number on a street.
    Address,
    /// A street (the point is a node on it).
    Street,
    /// A town, village, district or other place.
    Locality,
    /// Anything else: a shop, school, station, park.
    Poi,
}

#[derive(Clone, Debug)]
pub struct Place {
    pub kind: Kind,
    pub lat: f64,
    pub lon: f64,
    /// Name of the place or POI; for an address or a street, the street.
    pub name: String,
    /// The street the place is on: the address's street, a POI's `addr:street`, or the street itself.
    pub street: Option<String>,
    pub housenumber: Option<String>,
    pub postcode: Option<String>,
    pub city: Option<String>,
    /// OpenStreetMap key=value of the object (e.g. `highway=primary`, `amenity=school`).
    pub osm_tag: String,
    /// Set when this is not exactly what was typed (the house number or the street is not in the map).
    pub fallback: Option<Fallback>,
}

/// Why a result stands in for what was typed. The app shows [`Place::hint`] with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fallback {
    /// The house number `wanted` is not in the map; this is the nearest one on the same side of the street (same
    /// parity, at most 10 numbers away).
    NearNumber { wanted: String },
    /// The house number `wanted` is not in the map, nor one near it on the same side: the street.
    Street { wanted: String },
    /// The typed street is not in the map in this town: the town.
    Town { street: String },
}

impl Place {
    /// One line for a list: "Plinganserstraße 134, 81369 München".
    pub fn label(&self) -> String {
        let first = match (&self.street, &self.housenumber) {
            (Some(s), Some(n)) if self.kind == Kind::Address => format!("{s} {n}"),
            _ => self.name.clone(),
        };
        let town: Vec<&str> = [self.postcode.as_deref(), self.city.as_deref()].into_iter().flatten().collect();
        if town.is_empty() {
            first
        } else {
            format!("{first}, {}", town.join(" "))
        }
    }

    /// What the app shows when this stands in for what was typed, short and in German:
    /// "Hausnummer 37 nicht gefunden – Straße".
    pub fn hint(&self) -> Option<String> {
        Some(match self.fallback.as_ref()? {
            Fallback::NearNumber { wanted } => {
                format!("Hausnummer {wanted} nicht gefunden – nächste: {}", self.housenumber.as_deref().unwrap_or("?"))
            }
            Fallback::Street { wanted } => format!("Hausnummer {wanted} nicht gefunden – Straße"),
            Fallback::Town { .. } => "Straße nicht gefunden – Ort".to_string(),
        })
    }

    /// The router's destination: the point, and the street to arrive on. Localities have no street (the route ends
    /// wherever the point is nearest).
    pub fn destination(&self) -> Destination {
        let street = match self.kind {
            Kind::Locality => None,
            _ => self.street.clone(),
        };
        Destination {
            lat: self.lat,
            lon: self.lon,
            target_street: street,
            side_matters: matches!(self.kind, Kind::Address | Kind::Poi),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Destination {
    pub lat: f64,
    pub lon: f64,
    pub target_street: Option<String>,
    /// Whether the point says which side of the street the destination is on (an address, a POI). A street's point
    /// is a node somewhere on it (or on a footway beside it) and a town's is its centre: route those with any side.
    pub side_matters: bool,
}

pub struct Index {
    world: World,
}

impl Index {
    /// Opens one `.idx` file, or every `*.idx` in a directory (several regions).
    pub fn open(path: &Path) -> Result<Index, String> {
        Ok(Index { world: World::open(path)? })
    }

    /// Searches as the user types. `near` (lat, lon), usually the current position, ranks nearby results first.
    /// `lang` picks name translations ("de", "en"; "" for the local names).
    ///
    /// When the exact thing is not in the map, a stand-in comes back with [`Place::fallback`] set: for a missing
    /// house number the nearest one on the same side of the street, and the street; for a street the town does
    /// not have, the town (and the street in other towns). Streets whose name is not the typed one are left out.
    pub fn search(&self, text: &str, near: Option<(f64, f64)>, limit: usize, lang: &str) -> Vec<Place> {
        let typed = Typed::of(text);
        // more than asked for, so that reordering can bring one up (the town's own results can come late)
        let mut places = self.tachyon(text, near, limit.max(1) + 20, lang);
        let street = typed.street(&places).cloned();
        if let Some(t) = &street {
            // tachyon also answers with any "…straße" of the town (and stops named after them) when the typed name
            // is not there at all: such streets go, and when nothing carries the name, everything goes
            places.retain(|p| !is_street(p) || street_matches(p.street.as_deref(), t));
            if !places.iter().any(|p| street_matches(p.street.as_deref(), t) || street_matches(Some(&p.name), t)) {
                places.clear();
            }
        }
        if let Some(n) = &typed.number {
            self.missing_number(&mut places, n, lang);
        }
        // a town was typed: its results first. tachyon also takes the word as the county ("Hauptstraße 1 Dachau":
        // Hauptstraßen of the county's villages); when the town itself has none of the typed street, say so
        if let Some((town, _, _)) = self.town_of(&typed, near, lang).filter(|_| !places.is_empty()) {
            let own = fold(town.city.as_deref().unwrap_or(&town.name));
            let in_town = |p: &Place| p.city.as_deref().is_some_and(|c| fold(c) == own);
            if places.iter().any(in_town) {
                places.sort_by_key(|p| !in_town(p));
            } else if street.is_some() && town.city.is_none() {
                places.clear();
            }
        }
        if places.is_empty() {
            places = self.missing_street(&typed, street.as_deref(), near, lang);
        }
        rank(&mut places, &typed);
        places.truncate(limit.max(1));
        places
    }

    fn tachyon(&self, text: &str, near: Option<(f64, f64)>, limit: usize, lang: &str) -> Vec<Place> {
        let q = Query {
            q: text.to_string(),
            lat: near.map(|p| p.0),
            lon: near.map(|p| p.1),
            limit: limit.max(1),
            typos: true,
            ..Default::default()
        };
        let hits = self.world.search(&q);
        places_from_json(&self.world.photon_json(&hits, lang))
    }

    /// A house number was typed, and tachyon answered with streets that do not have it (tachyon gives the street
    /// when the number is missing). Marks them, and puts the nearest number on the same side before the first.
    fn missing_number(&self, places: &mut Vec<Place>, wanted: &str, lang: &str) {
        let found = |p: &Place, q: &Place| p.kind == Kind::Address && p.street == q.street && p.city == q.city;
        let missing: Vec<usize> = (0..places.len())
            .filter(|&i| {
                let p = &places[i];
                p.kind == Kind::Street
                    && !words(&p.name).iter().any(|w| w == &fold(wanted))
                    && !places.iter().any(|a| found(a, p))
            })
            .collect();
        for &i in &missing {
            places[i].fallback = Some(Fallback::Street { wanted: wanted.to_string() });
        }
        if let Some(&i) = missing.first() {
            if let Some(mut near) = self.near_number(&places[i], wanted, lang) {
                near.fallback = Some(Fallback::NearNumber { wanted: wanted.to_string() });
                places.insert(i, near);
            }
        }
    }

    /// The known house number nearest to `wanted` on the same side of `street` (same parity, at most 10 away; the
    /// plain number first for "37a"), the lower one first on a tie.
    fn near_number(&self, street: &Place, wanted: &str, lang: &str) -> Option<Place> {
        let name = street.street.as_deref()?;
        let digits: String = wanted.chars().take_while(|c| c.is_ascii_digit()).collect();
        let n: u32 = digits.parse().ok()?;
        let mut tries = Vec::new();
        if digits.len() < wanted.len() {
            tries.push(n);
        }
        for d in (2..=10).step_by(2) {
            tries.extend(n.checked_sub(d).filter(|&m| m > 0));
            tries.push(n + d);
        }
        let town = street.city.as_deref().or(street.postcode.as_deref()).unwrap_or("");
        tries.into_iter().find_map(|m| {
            let m = m.to_string();
            self.tachyon(&format!("{name} {m} {town}"), Some((street.lat, street.lon)), 3, lang).into_iter().find(|p| {
                p.kind == Kind::Address
                    && p.street.as_deref() == Some(name)
                    && p.city == street.city
                    && p.housenumber.as_deref().is_some_and(|h| h.eq_ignore_ascii_case(&m))
                    && metres(p.lat, p.lon, street.lat, street.lon) < 5000.0
            })
        })
    }

    /// The town named by the last words typed (or the first ones): the town, its words and the other words.
    fn town_of<'a>(
        &self,
        typed: &'a Typed,
        near: Option<(f64, f64)>,
        lang: &str,
    ) -> Option<(Place, &'a [String], &'a [String])> {
        let w = &typed.words;
        let n = w.len();
        let splits = (1..n).map(|k| (&w[k..], &w[..k])).chain((1..n).rev().map(|k| (&w[..k], &w[k..])));
        for (town, rest) in splits {
            let found = self.tachyon(&town.join(" "), near, 5, lang).into_iter().find(|p| {
                p.kind == Kind::Locality && p.osm_tag.starts_with("place=") && names_town(p, town)
            });
            if let Some(place) = found {
                return Some((place, town, rest));
            }
        }
        None
    }

    /// Nothing found: when the words after (or before) the street name a town, the town, and the street with its
    /// number in other towns.
    fn missing_street(&self, typed: &Typed, t: Option<&str>, near: Option<(f64, f64)>, lang: &str) -> Vec<Place> {
        let Some((mut place, _, street)) = self.town_of(typed, near, lang) else { return Vec::new() };
        place.fallback = Some(Fallback::Town { street: street.join(" ") });
        let mut out = vec![place];
        if let Some(t) = t {
            let q = street.iter().map(String::as_str).chain(typed.number.as_deref()).collect::<Vec<_>>().join(" ");
            let elsewhere = self.tachyon(&q, near, 5, lang).into_iter();
            out.extend(elsewhere.filter(|p| is_street(p) && street_matches(p.street.as_deref(), t)).take(3));
        }
        out
    }

    /// What is at a point (for "drive to where I tapped on the map"), nearest first.
    pub fn reverse(&self, lat: f64, lon: f64, limit: usize, lang: &str) -> Vec<Place> {
        let hits = self.world.reverse(lon, lat, limit.max(1), 0.5);
        places_from_json(&self.world.photon_json(&hits, lang))
    }
}

// tachyon's public answer format is Photon's GeoJSON; reading it keeps this crate off tachyon's internals.
#[derive(Deserialize)]
struct Collection {
    features: Vec<Feature>,
}
#[derive(Deserialize)]
struct Feature {
    geometry: Geometry,
    properties: Props,
}
#[derive(Deserialize)]
struct Geometry {
    coordinates: [f64; 2],
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct Props {
    name: Option<String>,
    street: Option<String>,
    housenumber: Option<String>,
    postcode: Option<String>,
    city: Option<String>,
    osm_key: String,
    osm_value: String,
    #[serde(rename = "type")]
    kind: String,
}

fn places_from_json(json: &str) -> Vec<Place> {
    let Ok(c) = serde_json::from_str::<Collection>(json) else { return Vec::new() };
    c.features.into_iter().map(place_of).collect()
}

fn place_of(f: Feature) -> Place {
    let p = f.properties;
    let kind = match p.kind.as_str() {
        "house" if p.housenumber.is_some() && p.name.is_none() => Kind::Address,
        "street" => Kind::Street,
        "city" | "district" | "locality" | "county" | "state" | "country" => Kind::Locality,
        _ => Kind::Poi,
    };
    let street = match kind {
        Kind::Street => p.name.clone(),
        _ => p.street.clone(),
    };
    let name = p.name.or_else(|| street.clone()).unwrap_or_default();
    Place {
        kind,
        lon: f.geometry.coordinates[0],
        lat: f.geometry.coordinates[1],
        name,
        street,
        housenumber: p.housenumber,
        postcode: p.postcode,
        city: p.city,
        osm_tag: format!("{}={}", p.osm_key, p.osm_value),
        fallback: None,
    }
}

// ---------------------------------------------------------------- reading what was typed

/// The parts of a query this layer checks tachyon's answers against.
#[derive(Debug, Default, PartialEq)]
struct Typed {
    /// The words as typed, without the house number.
    words: Vec<String>,
    /// A house number ("37", "8a"); never a postcode (five digits).
    number: Option<String>,
    /// Words that look like a street name, folded and without spaces ([`canonical`]): "plinganserstrasse" for
    /// "Plinganser Str". Towns can look so too ("Kaufering"): see [`Typed::street`].
    streets: Vec<String>,
    /// Folded words of everything typed.
    folded: Vec<String>,
}

/// Endings that make a word a street name.
const STREET_ENDS: [&str; 7] = ["strasse", "weg", "gasse", "allee", "platz", "ring", "damm"];
/// Words with such an ending that name a kind of place, not a street.
const NOT_STREETS: [&str; 7] =
    ["parkplatz", "spielplatz", "sportplatz", "campingplatz", "flugplatz", "golfplatz", "stellplatz"];

impl Typed {
    fn of(text: &str) -> Typed {
        let tokens: Vec<&str> = text.split(|c: char| c.is_whitespace() || c == ',').filter(|t| !t.is_empty()).collect();
        let is_number = |t: &str| {
            let d = t.chars().take_while(char::is_ascii_digit).count();
            (1..=4).contains(&d) && t.len() - d <= 1 && t[d..].chars().all(|c| c.is_ascii_alphabetic())
        };
        let mut typed = Typed { folded: tokens.iter().flat_map(|t| words(t)).collect(), ..Typed::default() };
        for (i, t) in tokens.iter().enumerate() {
            if typed.number.is_none() && i > 0 && is_number(t) {
                typed.number = Some(t.to_string());
                continue;
            }
            typed.words.push(t.to_string());
            let c = canonical(t);
            if NOT_STREETS.contains(&c.as_str()) {
                continue;
            }
            if STREET_ENDS.contains(&c.as_str()) {
                // "Plinganser Str": the word before belongs to it
                let before = i.checked_sub(1).map(|j| tokens[j]).filter(|b| !is_number(b)).map(canonical);
                typed.streets.push(before.unwrap_or_default() + &c);
            } else if STREET_ENDS.iter().any(|e| c.len() > e.len() && c.ends_with(e)) {
                typed.streets.push(c);
            }
        }
        typed
    }

    /// The typed street: the first word that looks like one and is not the town of an answer.
    fn street(&self, places: &[Place]) -> Option<&String> {
        let is_town = |t: &str| places.iter().any(|p| p.city.as_deref().is_some_and(|c| canonical(c).starts_with(t)));
        self.streets.iter().find(|t| !is_town(t))
    }
}

/// Lower case, umlauts and ß folded as tachyon does ("Münchner Straße" → "munchner strasse").
fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars().flat_map(char::to_lowercase) {
        match c {
            'ä' => out.push('a'),
            'ö' => out.push('o'),
            'ü' => out.push('u'),
            'ß' => out.push_str("ss"),
            c => out.push(c),
        }
    }
    out
}

/// The folded words of a text, split at anything that is not a letter or digit.
fn words(s: &str) -> Vec<String> {
    fold(s).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

/// A street name as one folded word, abbreviations spelled one way: "St.-Martin-Str." and "Sankt-Martin-Straße"
/// both give "stmartinstrasse".
fn canonical(s: &str) -> String {
    words(s)
        .into_iter()
        .map(|w| match w.as_str() {
            "sankt" => "st".to_string(),
            "burgermeister" => "bgm".to_string(),
            "doktor" => "dr".to_string(),
            "professor" => "prof".to_string(),
            _ if w.ends_with("str") => w + "asse",
            _ => w,
        })
        .collect()
}

/// An address or a street: what carries a street name.
fn is_street(p: &Place) -> bool {
    matches!(p.kind, Kind::Street | Kind::Address)
}

/// Whether a result's street is the typed one: the typed name occurs in it with at most a typo or two (as tachyon
/// allows), so "Plinganserstrase" finds "Plinganserstraße" and "Landstr" "Tegernseer Landstraße".
fn street_matches(street: Option<&str>, typed: &str) -> bool {
    let Some(street) = street else { return false };
    let t: Vec<char> = typed.chars().collect();
    let allowed = match t.len() {
        0..=4 => 0,
        5..=8 => 1,
        _ => 2,
    };
    occurs(&t, &canonical(street).chars().collect::<Vec<_>>()) <= allowed
}

/// The fewest edits that turn `t` into some part of `s` (Sellers' approximate substring match).
fn occurs(t: &[char], s: &[char]) -> usize {
    let mut row = vec![0; s.len() + 1];
    for (i, &a) in t.iter().enumerate() {
        let mut next = vec![i + 1; s.len() + 1];
        for (j, &b) in s.iter().enumerate() {
            next[j + 1] = (row[j] + usize::from(a != b)).min(row[j + 1] + 1).min(next[j] + 1);
        }
        row = next;
    }
    row.into_iter().min().unwrap_or(0)
}

/// Whether a town is the one these words name: each word begins one of its name ("Landsberg" for "Landsberg am
/// Lech"), a postcode is its postcode.
fn names_town(p: &Place, town: &[String]) -> bool {
    let name = words(&p.name);
    town.iter().flat_map(|t| words(t)).all(|w| {
        if w.len() == 5 && w.chars().all(|c| c.is_ascii_digit()) {
            p.postcode.as_deref() == Some(w.as_str())
        } else {
            name.iter().any(|n| n.starts_with(&w))
        }
    })
}

fn metres(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let x = (lon2 - lon1).to_radians() * ((lat1 + lat2) / 2.0).to_radians().cos();
    let y = (lat2 - lat1).to_radians();
    (x * x + y * y).sqrt() * 6_371_000.0
}

// ---------------------------------------------------------------- order

/// Things named after a place rather than the place: stops, platforms, railway installations. Driving there is
/// rarely meant, so they come after the rest unless a stop is asked for.
const NAMED_AFTER: [&str; 15] = [
    "highway=bus_stop",
    "highway=platform",
    "railway=platform",
    "railway=tram_stop",
    "railway=stop",
    "railway=subway_entrance",
    "railway=signal_box",
    "railway=yard",
    "railway=switch",
    "railway=signal",
    "railway=buffer_stop",
    "railway=crossing",
    "public_transport=platform",
    "public_transport=stop_position",
    "amenity=taxi",
];
const STOP_WORDS: [&str; 6] = ["haltestelle", "bushaltestelle", "bus", "tram", "bahnsteig", "gleis"];
const STATION_WORDS: [&str; 4] = ["bahnhof", "bhf", "hbf", "hauptbahnhof"];
const STATIONS: [&str; 3] = ["railway=station", "railway=halt", "building=train_station"];

/// Reorders tachyon's answers, keeping its order within each group: a station first when a station is asked for
/// with a name ("Landsberg Bahnhof": the station "Landsberg (Lech)" before Bahnhofstraße) and it carries the other
/// words in its name or town; stops and platforms last ("Allianz Arena": not the bus stop first).
fn rank(places: &mut [Place], typed: &Typed) {
    let has = |list: &[&str]| typed.folded.iter().any(|w| list.contains(&w.as_str()));
    let (station_asked, stop_asked) = (has(&STATION_WORDS), has(&STOP_WORDS));
    let others: Vec<&String> = typed.folded.iter().filter(|w| !STATION_WORDS.contains(&w.as_str())).collect();
    places.sort_by_key(|p| {
        let tag = p.osm_tag.as_str();
        if station_asked && STATIONS.contains(&tag) {
            let mine: Vec<String> = words(&p.name).into_iter().chain(p.city.iter().flat_map(|c| words(c))).collect();
            if !others.is_empty() && others.iter().all(|w| mine.iter().any(|m| m.starts_with(w.as_str()))) {
                return 0;
            }
        }
        if !stop_asked && NAMED_AFTER.contains(&tag) {
            2
        } else {
            1
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn address_and_street_give_a_target_street() {
        let json = r#"{"features":[
          {"geometry":{"coordinates":[11.54045,48.1028],"type":"Point"},"properties":{"city":"München","housenumber":"134",
           "osm_key":"place","osm_value":"house","postcode":"81369","street":"Plinganserstraße","type":"house"}},
          {"geometry":{"coordinates":[11.54007,48.10714],"type":"Point"},"properties":{"name":"Plinganserstraße",
           "osm_key":"highway","osm_value":"primary","type":"street"}},
          {"geometry":{"coordinates":[10.87,48.05],"type":"Point"},"properties":{"name":"Landsberg am Lech","osm_key":"place",
           "osm_value":"town","type":"city"}}],"type":"FeatureCollection"}"#;
        let p = places_from_json(json);
        assert_eq!(p[0].kind, Kind::Address);
        assert_eq!(p[0].label(), "Plinganserstraße 134, 81369 München");
        assert_eq!(
            p[0].destination(),
            Destination { lat: 48.1028, lon: 11.54045, target_street: Some("Plinganserstraße".into()), side_matters: true }
        );
        assert_eq!(p[1].kind, Kind::Street);
        assert_eq!(p[1].destination().target_street.as_deref(), Some("Plinganserstraße"));
        assert_eq!(p[2].kind, Kind::Locality);
        assert_eq!(p[2].destination().target_street, None);
    }

    fn poi(name: &str, tag: &str, city: &str) -> Place {
        Place {
            kind: Kind::Poi,
            lat: 48.0,
            lon: 11.0,
            name: name.into(),
            street: None,
            housenumber: None,
            postcode: None,
            city: Some(city.into()),
            osm_tag: tag.into(),
            fallback: None,
        }
    }

    #[test]
    fn reads_number_and_street_from_the_query() {
        let t = Typed::of("Plinganser Str 134 München");
        assert_eq!(t.number.as_deref(), Some("134"));
        assert_eq!(t.streets, ["plinganserstrasse"]);
        assert_eq!(t.words, ["Plinganser", "Str", "München"]);
        let t = Typed::of("St.-Martin-Str. 8a, Landsberg");
        assert_eq!((t.number.as_deref(), t.streets.as_slice()), (Some("8a"), &["stmartinstrasse".to_string()][..]));
        // a postcode is no house number, a parking place no street
        let t = Typed::of("Parkplatz 86899 Landsberg");
        assert_eq!((t.number, t.streets.len()), (None, 0));
    }

    #[test]
    fn street_names_match_loosely() {
        assert!(street_matches(Some("Sankt-Martin-Straße"), &canonical("St.-Martin-Str.")));
        assert!(street_matches(Some("Plinganserstraße"), "plinganserstrase"));
        assert!(street_matches(Some("Tegernseer Landstraße"), "landstrasse"));
        assert!(!street_matches(Some("Engildeostraße"), "nichtexistierendestrasse"));
        assert!(!street_matches(Some("Rosenheimer Landstraße"), "rosenheimerstrasse"));
        assert!(!street_matches(None, "weg"));
    }

    #[test]
    fn hints_are_short_german() {
        let mut p = poi("Penzing", "place=village", "");
        p.kind = Kind::Locality;
        assert_eq!(p.hint(), None);
        p.fallback = Some(Fallback::Town { street: "Nichtexistierendestraße".into() });
        assert_eq!(p.hint().as_deref(), Some("Straße nicht gefunden – Ort"));
        assert!(!p.destination().side_matters);
    }

    #[test]
    fn stops_go_last_and_a_named_station_first() {
        let mut p = vec![
            poi("Allianz Arena", "highway=bus_stop", "München"),
            poi("Allianz Arena Gästeparkhaus", "amenity=parking", "München"),
        ];
        rank(&mut p, &Typed::of("Allianz Arena"));
        assert_eq!(p[0].osm_tag, "amenity=parking");
        // unless a stop is asked for
        rank(&mut p, &Typed::of("Haltestelle Allianz Arena"));
        assert_eq!(p[0].osm_tag, "amenity=parking", "kept in tachyon's order");
        let mut p = vec![
            poi("Bahnhofstraße", "highway=residential", "Landsberg am Lech"),
            poi("Bahnhof", "building=train_station", "Schondorf am Ammersee"),
            poi("Landsberg (Lech)", "railway=station", "Landsberg am Lech"),
        ];
        rank(&mut p, &Typed::of("Landsberg Bahnhof"));
        assert_eq!(p[0].name, "Landsberg (Lech)");
        assert_eq!(p[1].name, "Bahnhofstraße", "a station elsewhere is not moved up");
    }
}
