//! Signposts on real data (`data/oberbayern.snr`, format 7; skipped when it is missing): exit numbers and names
//! from the `motorway_junction` nodes, destinations from the ways' `destination*` tags. The tag values were checked
//! with `cargo run --release --example waytags -- ../data/oberbayern-latest.osm.pbf LAT LON 300 highway ref
//! destination` (extract of 2026-12-09).

use sidenav_router::guide::{Kind, Step};
use sidenav_router::{plan, Graph, Lang, Options, Route, Side, P};
use std::path::PathBuf;

fn graph() -> Option<Graph> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data/oberbayern.snr");
    if !p.exists() {
        eprintln!("skipping: {} not found", p.display());
        return None;
    }
    Some(Graph::open(&p).unwrap())
}

/// From Plinganserstraße 134, München (the address point).
fn from_plinganserstrasse(g: &Graph, to: P, street: Option<&str>) -> Route {
    let opts = Options { side: Side::Any, target_street: street.map(String::from), ..Options::default() };
    plan(g, P::new(48.1028040, 11.5404511), to, &opts, Lang::De).unwrap()
}

fn near<'a>(r: &'a Route, lat: f64, lon: f64) -> &'a Step {
    r.steps
        .iter()
        .find(|s| sidenav_router::geo::dist(s.location, P::new(lat, lon)) < 15.0)
        .unwrap_or_else(|| panic!("no step at {lat},{lon}"))
}

#[test]
fn a96_to_landsberg() {
    let Some(g) = graph() else { return };
    let r = from_plinganserstrasse(&g, P::new(48.049810, 10.877640), Some("Hauptplatz"));

    // the ramp from the Luise-Kiesselbach-Tunnel onto the A 96 (way 79395068: destination=Lindau,
    // destination:ref=A 96, destination:symbol=motorway)
    let s = near(&r, 48.1201161, 11.5181459);
    assert_eq!((s.kind, s.destinations.as_slice(), s.destination_refs.as_slice()), (Kind::Turn, &["Lindau".to_string()][..], &["A 96".to_string()][..]));
    assert_eq!(s.text, "Leicht rechts abbiegen auf A 96 Richtung Lindau");
    assert_eq!(s.say, "leicht rechts abbiegen auf die A sechsundneunzig Richtung Lindau");
    let m = r.steps.iter().find(|x| x.kind == Kind::Merge && x.road == "A 96").expect("merge onto the A 96");
    assert_eq!(m.text, "Auffahren auf A 96 Richtung Lindau");

    // Dreieck München-Süd-West (node 1099538529: ref=35), keeping to the A 96 (way 205696726:
    // destination=Lindau;Memmingen;Germering-Süd)
    let s = near(&r, 48.1286219, 11.4084756);
    assert_eq!(s.kind, Kind::Fork);
    assert_eq!((s.exit_ref.as_deref(), s.junction.as_deref()), (Some("35"), Some("Dreieck München-Süd-West")));
    assert_eq!(s.destinations, ["Lindau", "Memmingen", "Germering-Süd"]);
    assert_eq!(s.text, "Am Dreieck München-Süd-West links halten, weiter auf A 96 Richtung Lindau, Memmingen, Germering-Süd");
    assert_eq!(s.say, "am Dreieck München-Süd-West links halten, A sechsundneunzig Richtung Lindau und Memmingen");
    assert_eq!(s.say_short, "links halten");

    // Gilching-West: the A 96 goes on without destination tags; the approach's destination:lanes (way 103394452,
    // Lindau;Memmingen;Wörthsee on the two left lanes) for the lanes the step takes. Driving past an exit: no number.
    let s = near(&r, 48.0930304, 11.2870373);
    assert_eq!((s.kind, s.exit_ref.as_deref()), (Kind::Fork, None));
    assert_eq!(s.destinations, ["Lindau", "Memmingen", "Wörthsee"]);

    // the exit Landsberg-Ost (motorway_junction ref=26; the ramp's destination=Landsberg am Lech-Ost only repeats
    // the junction's name, so it is not spoken)
    let s = r.steps.iter().find(|x| x.kind == Kind::OffRamp).expect("exit");
    assert_eq!((s.exit_ref.as_deref(), s.junction.as_deref()), (Some("26"), Some("Landsberg-Ost")));
    assert_eq!(s.destinations, ["Landsberg am Lech-Ost"]);
    assert!(s.signs.is_empty(), "{:?}", s.signs);
    assert_eq!(s.text, "Ausfahrt 26 Landsberg-Ost nehmen");
    assert_eq!((s.say.as_str(), s.say_short.as_str()), ("Ausfahrt sechsundzwanzig, Landsberg-Ost", "Ausfahrt sechsundzwanzig"));
}

#[test]
fn a96_onto_the_a99() {
    let Some(g) = graph() else { return };
    // to Fürstenfeldbruck: at Dreieck München-Süd-West onto the A 99 (way 146070309: destination=Nürnberg;Stuttgart;
    // München-West;Fürstenfeldbruck, destination:ref=A 99), then the exit Germering-Nord (ref=6)
    let r = from_plinganserstrasse(&g, P::new(48.1800, 11.2550), None);
    let s = near(&r, 48.1286219, 11.4084756);
    assert_eq!(s.kind, Kind::OffRamp);
    assert_eq!(s.destination_refs, ["A 99"]);
    assert_eq!(&s.destinations[..2], ["Nürnberg", "Stuttgart"]);
    assert_eq!(s.text, "Am Dreieck München-Süd-West rechts halten auf A 99 Richtung Nürnberg, Stuttgart, München-West");
    assert_eq!(s.say, "am Dreieck München-Süd-West rechts halten, A neunundneunzig Richtung Nürnberg und Stuttgart");
    // no "Auffahren … Richtung" after an interchange: those signs were for the ramp
    let m = r.steps.iter().find(|x| x.kind == Kind::Merge && x.road == "A 99").expect("merge onto the A 99");
    assert!(m.destinations.is_empty());
    let s = r.steps.iter().find(|x| x.kind == Kind::OffRamp && x.exit_ref.as_deref() == Some("6")).expect("exit 6");
    assert_eq!(s.junction.as_deref(), Some("Germering-Nord"));
    // the ramp's destination=Germering-Nord;Fürstenfeldbruck;… : the first only repeats the exit's name
    assert_eq!(s.signs.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["Fürstenfeldbruck", "Puchheim", "Eichenau"]);
    assert_eq!(s.say, "Ausfahrt sechs, Germering-Nord, Richtung Fürstenfeldbruck und Puchheim");
}

#[test]
fn a9_and_a92_to_the_airport() {
    let Some(g) = graph() else { return };
    let sym = |s: &Step| s.signs.iter().map(|x| format!("{}{}", x.name, x.symbol.as_deref().map(|y| format!(" [{y}]")).unwrap_or_default())).collect::<Vec<_>>();
    // to the airport (Terminal 2 forecourt): Kreuz München-Nord (ref=72) keeping to the A 9; the symbol "airport",
    // fourth in destination:symbol, stays with the fourth destination
    let r = from_plinganserstrasse(&g, P::new(48.3538, 11.7861), None);
    let s = near(&r, 48.2128537, 11.6252593);
    assert_eq!((s.kind, s.exit_ref.as_deref(), s.junction.as_deref()), (Kind::Fork, Some("72"), Some("Kreuz München-Nord")));
    assert_eq!(sym(s), ["Berlin", "Nürnberg", "Deggendorf", "München-Franz Josef Strauß [airport]"]);
    assert_eq!(s.say, "am Kreuz München-Nord links halten, A neun Richtung Berlin und Nürnberg");
    // Kreuz Neufahrn onto the A 92: the ramp is labelled by the motorway it leads to
    let s = near(&r, 48.3096418, 11.6251919);
    assert_eq!(s.say, "am Kreuz Neufahrn rechts halten, A zweiundneunzig Richtung Stuttgart und Deggendorf");
    // Dreieck München-Flughafen: the airport is signposted as "München-Franz Josef Strauß" with its symbol
    let s = near(&r, 48.3471582, 11.7215534);
    assert_eq!(sym(s), ["Hallbergmoos", "München-Franz Josef Strauß [airport]"]);
    assert_eq!(s.say, "am Dreieck München-Flughafen rechts halten Richtung Hallbergmoos und München-Franz Josef Strauß");

    // to Freising: the exit Freising-Mitte (ref=7; the ramp's destinations Freising-Mitte, Freising): both only repeat its name
    let r = from_plinganserstrasse(&g, P::new(48.4010, 11.7420), None);
    let s = r.steps.iter().find(|x| x.kind == Kind::OffRamp && x.exit_ref.as_deref() == Some("7")).expect("exit 7");
    assert_eq!(s.junction.as_deref(), Some("Freising-Mitte"));
    assert!(s.signs.is_empty(), "{:?}", s.signs);
    assert_eq!(s.say, "Ausfahrt sieben, Freising-Mitte");
    assert_eq!(s.text, "Ausfahrt 7 Freising-Mitte nehmen");
}
