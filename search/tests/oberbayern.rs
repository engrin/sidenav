//! Search on real data (Oberbayern `.idx`): fallbacks when the exact thing is not in the map, and the order. Skipped
//! when the index is missing.

use sidenav_search::{Fallback, Index, Kind, Place};
use std::path::PathBuf;

const MUNICH: (f64, f64) = (48.10, 11.54);
const LANDSBERG: (f64, f64) = (48.0498, 10.8776);

fn index() -> Option<Index> {
    let idx = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data/oberbayern.idx");
    if !idx.exists() {
        eprintln!("skipping: {} not found", idx.display());
        return None;
    }
    Some(Index::open(&idx).unwrap())
}

fn find(i: &Index, q: &str, near: (f64, f64)) -> Vec<Place> {
    i.search(q, Some(near), 5, "de")
}

#[test]
fn a_house_number_that_exists_has_no_hint() {
    let Some(i) = index() else { return };
    let p = find(&i, "Staffelseestr 8 München", MUNICH);
    assert_eq!((p[0].kind, p[0].housenumber.as_deref()), (Kind::Address, Some("8")));
    assert!(p.iter().all(|p| p.fallback.is_none()), "{p:?}");
    assert!(p[0].destination().side_matters);
}

#[test]
fn a_missing_house_number_gives_the_nearest_on_the_same_side_then_the_street() {
    let Some(i) = index() else { return };
    // Plinganserstraße has 132, 134, 138 but not 136
    let p = find(&i, "Plinganserstraße 136 München", MUNICH);
    assert_eq!(p[0].kind, Kind::Address);
    assert_eq!(p[0].housenumber.as_deref(), Some("134"));
    assert_eq!(p[0].fallback, Some(Fallback::NearNumber { wanted: "136".into() }));
    assert_eq!(p[0].hint().as_deref(), Some("Hausnummer 136 nicht gefunden – nächste: 134"));
    assert!(p[0].destination().side_matters, "a real house: its side counts");
    assert_eq!(p[1].kind, Kind::Street);
    assert_eq!(p[1].fallback, Some(Fallback::Street { wanted: "136".into() }));
    let d = p[1].destination();
    assert_eq!(d.target_street.as_deref(), Some("Plinganserstraße"));
    assert!(!d.side_matters, "a point on the street has no side");
}

#[test]
fn a_house_number_far_from_any_known_one_gives_the_street() {
    let Some(i) = index() else { return };
    // Saarburgstraße in Landsberg am Lech has 1 to 12
    let p = find(&i, "Saarburgstraße 37 Landsberg", LANDSBERG);
    assert_eq!(p[0].kind, Kind::Street, "{p:?}");
    assert_eq!(p[0].city.as_deref(), Some("Landsberg am Lech"));
    assert_eq!(p[0].hint().as_deref(), Some("Hausnummer 37 nicht gefunden – Straße"));
    // odd numbers only: 133 has no odd neighbour within 10
    let p = find(&i, "Plinganserstraße 133 München", MUNICH);
    assert_eq!(p[0].fallback, Some(Fallback::Street { wanted: "133".into() }), "{p:?}");
}

#[test]
fn a_street_the_town_does_not_have_gives_the_town() {
    let Some(i) = index() else { return };
    // tachyon answers with other "…straße" of Penzing: those are not what was typed
    let p = find(&i, "Nichtexistierendestraße Penzing", LANDSBERG);
    assert_eq!(p.len(), 1, "{p:?}");
    assert_eq!((p[0].kind, p[0].name.as_str()), (Kind::Locality, "Penzing"));
    assert_eq!(p[0].hint().as_deref(), Some("Straße nicht gefunden – Ort"));
    assert!(!p[0].destination().side_matters);
    // tachyon finds nothing; the street is in München, so that comes after the town
    let p = find(&i, "Plinganserstraße 134 Landsberg", LANDSBERG);
    assert_eq!((p[0].kind, p[0].name.as_str()), (Kind::Locality, "Landsberg am Lech"), "{p:?}");
    assert_eq!(p[0].fallback, Some(Fallback::Town { street: "Plinganserstraße".into() }));
    assert_eq!(p[1].label(), "Plinganserstraße 134, 81369 München");
}

#[test]
fn a_town_that_looks_like_a_street_is_still_a_town() {
    let Some(i) = index() else { return };
    // "Kaufering" ends like "…ring"
    let p = find(&i, "Aldi Kaufering", LANDSBERG);
    assert_eq!((p[0].name.as_str(), p[0].city.as_deref()), ("ALDI Süd", Some("Kaufering")), "{p:?}");
    let p = find(&i, "Kaufering Bahnhofstraße", LANDSBERG);
    assert_eq!((p[0].kind, p[0].name.as_str()), (Kind::Street, "Bahnhofstraße"), "{p:?}");
    assert!(p[0].fallback.is_none());
}

#[test]
fn abbreviations_and_typos_still_find_the_street() {
    let Some(i) = index() else { return };
    let typed = ["Plinganserstr 134 München", "Plinganserstr. 134 München", "Plinganser Str 134 München", "Plinganserstrase 134 München"];
    for q in typed {
        let p = find(&i, q, MUNICH);
        assert_eq!(p[0].label(), "Plinganserstraße 134, 81369 München", "{q}");
    }
}

#[test]
fn the_place_comes_before_stops_named_after_it() {
    let Some(i) = index() else { return };
    // the stadium itself is a multipolygon relation, which tachyon does not index; the bus stop came first
    let p = find(&i, "Allianz Arena", MUNICH);
    assert_eq!(p[0].name, "Allianz Arena Gästeparkhaus", "{p:?}");
    let stop = p.iter().position(|p| p.osm_tag == "highway=bus_stop");
    assert!(stop.is_none_or(|s| s == p.len() - 1), "the bus stop last: {p:?}");
    // the station before Bahnhofstraße, and not the station of another town
    let p = find(&i, "Landsberg Bahnhof", MUNICH);
    assert_eq!((p[0].name.as_str(), p[0].osm_tag.as_str()), ("Landsberg (Lech)", "railway=station"), "{p:?}");
}

#[test]
fn a_town_that_is_also_a_county_means_the_town() {
    let Some(i) = index() else { return };
    // tachyon takes "Dachau" as the county too and answers with the Hauptstraßen of its villages; the town has none
    let p = find(&i, "Hauptstraße 1 Dachau", LANDSBERG);
    assert_eq!((p[0].kind, p[0].name.as_str()), (Kind::Locality, "Dachau"), "{p:?}");
    assert_eq!(p[0].fallback, Some(Fallback::Town { street: "Hauptstraße".into() }));
    // the town's own results come first: its town halls before those of the county's villages
    let p = find(&i, "Rathaus Landsberg", LANDSBERG);
    assert!(p[..3].iter().all(|p| p.city.as_deref() == Some("Landsberg am Lech")), "{p:?}");
    // a district belongs to its town: Pasing's streets are in München
    let p = find(&i, "Landsberger Straße Pasing", MUNICH);
    assert_eq!((p[0].kind, p[0].label().as_str()), (Kind::Street, "Landsberger Straße, 81241 München"), "{p:?}");
    // an address the town has stays first
    let p = find(&i, "Konrad-Adenauer-Straße 1 Dachau", LANDSBERG);
    assert_eq!(p[0].label(), "Konrad-Adenauer-Straße 1, 85221 Dachau", "{p:?}");
}
