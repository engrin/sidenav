//! Live traffic on real data: Oberbayern `.snr`, and made-up answers in the format of the Autobahn GmbH's traffic
//! service in `tests/autobahn/` (invented records whose lines follow the region's motorways); skipped when the region
//! is missing.

use serde_json::{json, Value};
use sidenav_bridge::Engine;
use std::path::PathBuf;

fn engine() -> Option<Engine> {
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data");
    let (snr, idx) = (data.join("oberbayern.snr"), data.join("oberbayern.idx"));
    if !snr.exists() || !idx.exists() {
        eprintln!("skipping: Oberbayern data not found");
        return None;
    }
    Some(Engine::open(&snr, &idx, None).unwrap())
}

fn fixture(name: &str) -> Value {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/autobahn").join(name);
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

fn set(e: &Engine, answers: Value) -> Value {
    serde_json::from_str(&e.set_traffic(&answers.to_string())).unwrap()
}

/// (distance m, duration s, traffic s)
fn route(e: &Engine, from: [f64; 2], to: [f64; 2]) -> (f64, f64, f64) {
    let req = json!({"from": from, "to": to, "side": "any", "optimize": "time"});
    let r: Value = serde_json::from_str(&e.route(&req.to_string())).unwrap();
    assert_eq!(r["ok"], true, "{r}");
    let r = &r["route"];
    (r["distance_m"].as_f64().unwrap(), r["duration_s"].as_f64().unwrap(), r["traffic_s"].as_f64().unwrap())
}

#[test]
fn motorways_come_from_the_region() {
    let Some(e) = engine() else { return };
    let m: Vec<String> = serde_json::from_str(&e.motorways()).unwrap();
    assert_eq!(m, ["A8", "A9", "A92", "A93", "A94", "A95", "A96", "A99", "A952", "A995"]); // not Austria's A1, A12
}

#[test]
fn a_closure_blocks_only_its_own_carriageway() {
    let Some(e) = engine() else { return };
    // the westbound A99 jam in the north of München, as if the road were closed there
    let mut a = fixture("A99_warning.json");
    a["warning"] = json!([a["warning"][0].clone()]);
    a["warning"][0]["isBlocked"] = json!("true");
    let (east, west) = ([48.2330, 11.6050], [48.1950, 11.4500]);
    let (west0, east0) = (route(&e, east, west), route(&e, west, east));

    let s = set(&e, json!([a]));
    assert_eq!(s["events"].as_array().unwrap().len(), 1, "{s}");
    assert_eq!(s["events"][0]["kind"], "closure");
    let (west1, east1) = (route(&e, east, west), route(&e, west, east));
    assert!(west1.1 > west0.1 + 300.0, "westbound must leave the A99: {west0:?} → {west1:?}");
    assert_eq!(east1, east0, "eastbound carriageway stays open");

    set(&e, json!([]));
    assert_eq!(route(&e, east, west), west0, "cleared");
}

#[test]
fn a_ramp_closure_leaves_the_motorway_open() {
    let Some(e) = engine() else { return };
    // the entry ramp Traunstein/Siegsdorf-Ost towards München; its line goes on along the A8
    let s = set(&e, json!([fixture("A8_closure.json")]));
    assert_eq!(s["records"], 2);
    assert_eq!(s["outside"], 1, "Pforzheim: {s}");
    assert_eq!(s["events"][0]["kind"], "closure");
    // from Siegsdorf the route took that ramp; now it finds another way
    let (siegsdorf, traunstein) = ([47.8130, 12.6950], [47.8600, 12.5700]);
    let ramp1 = route(&e, siegsdorf, traunstein);
    // from Teisendorf along the A8 westbound past the ramp to the Chiemsee: unchanged
    let (teisendorf, chiemsee) = ([47.8500, 12.8200], [47.8650, 12.3500]);
    let through1 = route(&e, teisendorf, chiemsee);
    set(&e, json!([]));
    let ramp0 = route(&e, siegsdorf, traunstein);
    assert!(ramp1.1 > ramp0.1 + 60.0, "{ramp0:?} → {ramp1:?}");
    assert_eq!(route(&e, teisendorf, chiemsee), through1);
}

#[test]
fn a_jam_adds_its_delay_to_the_travel_time() {
    let Some(e) = engine() else { return };
    // a short jam on the A99 between Germering-Nord and Aubing (northbound), 2 minutes lost
    let a = fixture("A99_warning_short.json");
    let (south, north) = ([48.1300, 11.3900], [48.1800, 11.4200]);
    let (n0, s0) = (route(&e, south, north), route(&e, north, south));
    assert_eq!(n0.2, 0.0);
    let s = set(&e, json!([a]));
    assert_eq!(s["events"][0]["kind"], "jam", "{s}");
    assert_eq!(s["events"][0]["delay_s"], 120.0);
    let n1 = route(&e, south, north);
    assert_eq!(n1.0, n0.0, "same route");
    assert!((n1.2 - 120.0).abs() < 1e-6, "{n1:?}");
    assert!((n1.1 - n0.1 - 120.0).abs() < 1e-6, "{n0:?} → {n1:?}");
    assert_eq!(route(&e, north, south), s0, "the other direction has no jam");
}

#[test]
fn a_jam_costs_the_part_of_it_driven() {
    let Some(e) = engine() else { return };
    // the westbound A99 jam (6.6 km) with a delay small enough to stay on the A99; an entry ramp joins it 2.85 km
    // after its start
    let mut a = fixture("A99_warning.json");
    a["warning"] = json!([a["warning"][0].clone()]);
    a["warning"][0]["delayTimeValue"] = json!("3");
    let (east, west, ramp) = ([48.2330, 11.6050], [48.1950, 11.4500], [48.2274, 11.5416]);
    let (full0, part0) = (route(&e, east, west), route(&e, ramp, west));
    let s = set(&e, json!([a]));
    assert_eq!(s["events"][0]["kind"], "jam", "{s}");
    let (full1, part1) = (route(&e, east, west), route(&e, ramp, west));
    // through the whole jam: the whole delay
    assert_eq!(full1.0, full0.0, "same route");
    assert!((full1.2 - 180.0).abs() < 1.0, "{full1:?}");
    assert!((full1.1 - full0.1 - full1.2).abs() < 1e-6);
    // joining at the ramp: the rest, (6630 - 2851) / 6630 of it
    assert_eq!(part1.0, part0.0, "same route");
    assert!((part1.2 - 180.0 * 3779.0 / 6630.0).abs() < 10.0, "{part1:?}");
    set(&e, json!([]));
}

#[test]
fn records_outside_the_region_are_dropped() {
    let Some(e) = engine() else { return };
    // A9: jams near München-Freimann and Ingolstadt-Nord, a warning without delay, one near Nürnberg
    let s = set(&e, json!([fixture("A9_warning.json"), fixture("A99_warning.json")]));
    assert_eq!(s["records"], 6, "{s}");
    assert_eq!(s["outside"], 1);
    assert_eq!(s["ignored"], 1);
    assert_eq!(s["unmatched"], 0);
    let titles: Vec<&str> = s["events"].as_array().unwrap().iter().map(|v| v["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["A9 | Beispiel-Freimann - Beispiel-Stadt", "A9 | Beispiel-Nord - Beispiel-Denkendorf", "A99 | Beispiel-Nord - Beispiel-West", "| Beispiel-Ost - Beispiel-Süd"]);
    let delays: Vec<f64> = s["events"].as_array().unwrap().iter().map(|v| v["delay_s"].as_f64().unwrap()).collect();
    assert_eq!(delays, [360.0, 1500.0, 900.0, 480.0]);
}

#[test]
fn bad_answers_clear_the_traffic() {
    let Some(e) = engine() else { return };
    set(&e, json!([fixture("A99_warning_short.json")]));
    let r: Value = serde_json::from_str(&e.set_traffic("<html>")).unwrap();
    assert_eq!(r["ok"], false);
    let (south, north) = ([48.1300, 11.3900], [48.1800, 11.4200]);
    assert_eq!(route(&e, south, north).2, 0.0);
}
