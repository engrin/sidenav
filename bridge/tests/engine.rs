//! The bridge on real data: Oberbayern `.snr` and `.idx`; skipped when they are missing.

use serde_json::Value;
use sidenav_bridge::Engine;
use std::path::PathBuf;

fn engine() -> Option<Engine> {
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data");
    let (snr, idx) = (data.join("oberbayern.snr"), data.join("oberbayern.idx"));
    if !snr.exists() || !idx.exists() {
        eprintln!("skipping: Oberbayern data not found");
        return None;
    }
    Some(Engine::open(&snr, &idx, Some(&data.join("corrections.toml"))).unwrap())
}

#[test]
fn search_then_route_to_the_requested_side() {
    let Some(e) = engine() else { return };
    let places: Value = serde_json::from_str(&e.search("Plinganserstr 134 München", Some((48.10, 11.54)), 5)).unwrap();
    let p = &places[0];
    assert_eq!(p["kind"], "address");
    assert_eq!(p["target_street"], "Plinganserstraße");

    let req = serde_json::json!({
        "from": [48.049810, 10.877640], "to": [p["lat"], p["lon"]],
        "side": "right", "target_street": p["target_street"], "optimize": "time",
    });
    let r: Value = serde_json::from_str(&e.route(&req.to_string())).unwrap();
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["route"]["arrive_side"], "right");
    let last = r["route"]["steps"].as_array().unwrap().last().unwrap();
    assert!(last["text"].as_str().unwrap().contains("rechts"), "{last}");
}

#[test]
fn missing_house_number_falls_back_with_a_hint() {
    let Some(e) = engine() else { return };
    let places: Value = serde_json::from_str(&e.search("Plinganserstraße 136 München", Some((48.10, 11.54)), 5)).unwrap();
    // 136 is not in the map; 134 is, on the same side
    assert_eq!(places[0]["kind"], "address", "{places}");
    assert_eq!(places[0]["housenumber"], "134");
    assert_eq!(places[0]["hint"], "Hausnummer 136 nicht gefunden – nächste: 134");
    assert_eq!(places[0]["side_matters"], true);
    assert_eq!(places[1]["kind"], "street");
    assert_eq!(places[1]["hint"], "Hausnummer 136 nicht gefunden – Straße");
    assert_eq!(places[1]["side_matters"], false);
    assert_eq!(places[1]["target_street"], "Plinganserstraße");

    let exact: Value = serde_json::from_str(&e.search("Plinganserstraße 134 München", Some((48.10, 11.54)), 5)).unwrap();
    assert!(exact[0]["hint"].is_null(), "{exact}");
    assert!(exact[1]["hint"].is_null(), "the street beside the address found is no stand-in: {exact}");
}

#[test]
fn errors_come_back_as_codes() {
    let Some(e) = engine() else { return };
    let r: Value = serde_json::from_str(&e.route(r#"{"from":[48.1,11.5]}"#)).unwrap();
    assert_eq!(r["ok"], false);
    assert_eq!(r["error"], "bad_request");
    // middle of the Ammersee: no road within reach
    let r: Value = serde_json::from_str(&e.route(r#"{"from":[48.1,11.5],"to":[48.0,11.12]}"#)).unwrap();
    assert_eq!(r["error"], "no_road_near_target", "{r}");
}

#[test]
fn reverse_finds_the_address() {
    let Some(e) = engine() else { return };
    let places: Value = serde_json::from_str(&e.reverse(48.1028, 11.54045, 3)).unwrap();
    assert!(places.as_array().unwrap().iter().any(|p| p["street"] == "Plinganserstraße"), "{places}");
}

#[test]
fn corrections_are_checked_against_the_roads() {
    let Some(e) = engine() else { return };
    let ok: Value = serde_json::from_str(&e.check_corrections(
        "[[correction]]\nkind = \"stop\"\nat = [48.05375, 10.87182]\nheading = 180\n\n\
         [[correction]]\nkind = \"give_way\"\nat = [47.0, 10.0]\nnote = \"far off\"\n",
    ))
    .unwrap();
    assert_eq!(ok["ok"], true, "{ok}");
    assert_eq!(ok["count"], 2);
    let un = ok["unmatched"].as_array().unwrap();
    assert_eq!(un.len(), 1, "{ok}");
    assert_eq!(un[0]["index"], 2);
    assert_eq!(un[0]["kind"], "give_way");
    assert_eq!(un[0]["note"], "far off");

    let bad: Value = serde_json::from_str(&e.check_corrections("[[correction]]\nkind = \"stopp\"\n")).unwrap();
    assert_eq!(bad["ok"], false);
    assert!(bad["message"].as_str().unwrap().contains("stopp"), "{bad}");
}

#[test]
fn route_carries_the_posted_limits() {
    let Some(e) = engine() else { return };
    let req = r#"{"from":[48.04981,10.87764],"to":[48.09204,11.50776],"side":"any","optimize":"time"}"#;
    let r: Value = serde_json::from_str(&e.route(req)).unwrap();
    let l = r["route"]["limits"].as_array().unwrap();
    // [[from_m, kmh], …] from 0 m; the A 96 has stretches without a limit (255)
    assert_eq!(l[0][0], 0.0, "{l:?}");
    assert!(l.iter().all(|x| x.as_array().unwrap().len() == 2));
    assert!(l.iter().any(|x| x[1] == 255) && l.iter().any(|x| x[1] == 30), "{l:?}");
}

#[test]
fn route_carries_the_street_names() {
    let Some(e) = engine() else { return };
    let req = r#"{"from":[48.13743,11.57549],"to":[48.102804,11.5404511],"side":"right","target_street":"Plinganserstraße","optimize":"time"}"#;
    let r: Value = serde_json::from_str(&e.route(req)).unwrap();
    let n = r["route"]["names"].as_array().unwrap();
    // [[from_m, name], …] from 0 m, with the name changes the steps leave out
    assert_eq!(n[0][0], 0.0, "{n:?}");
    assert!(n.iter().all(|x| x.as_array().unwrap().len() == 2 && x[1].is_string()));
    for s in ["Oberanger", "Lindwurmstraße", "Plinganserstraße"] {
        assert!(n.iter().any(|x| x[1] == s), "{s} missing in {n:?}");
    }
}

#[test]
fn route_carries_the_signposts() {
    let Some(e) = engine() else { return };
    // Plinganserstraße 134 → Landsberg am Lech, Hauptplatz: the exit Landsberg-Ost (26); steps without signposts
    // carry none of the fields
    let req = r#"{"from":[48.102804,11.5404511],"to":[48.049810,10.877640],"side":"any","target_street":"Hauptplatz","optimize":"time"}"#;
    let r: Value = serde_json::from_str(&e.route(req)).unwrap();
    let steps = r["route"]["steps"].as_array().unwrap();
    let exit = steps.iter().find(|s| s["kind"] == "off_ramp").expect("exit");
    assert_eq!((&exit["exit_ref"], &exit["junction"]), (&Value::from("26"), &Value::from("Landsberg-Ost")), "{exit}");
    assert_eq!(exit["destinations"][0], "Landsberg am Lech-Ost");
    // shown nowhere: it only repeats the exit's name
    assert!(exit.get("signs").is_none(), "{exit}");
    let a96 = steps.iter().find(|s| s["kind"] == "merge" && s["road"] == "A 96").expect("merge onto the A 96");
    assert_eq!(a96["signs"], serde_json::json!([{"name": "Lindau", "symbol": "motorway"}]), "{a96}");
    let first = &steps[0];
    assert!(first.get("exit_ref").is_none() && first.get("destinations").is_none(), "{first}");
}

#[test]
fn a_postcode_alone_gives_its_towns() {
    let Some(e) = engine() else { return };
    let places: Value = serde_json::from_str(&e.search("86929", None, 5)).unwrap();
    eprintln!("{places:#}");
    assert_eq!(places[0]["kind"], "locality", "{places}");
    assert_eq!(places[0]["name"], "Penzing");
    assert_eq!(places[0]["postcode"], "86929");
    assert_eq!(places[0]["label"], "Penzing, 86929");
    assert_eq!(places[0]["side_matters"], false);
    assert!(places[0]["target_street"].is_null());
    // the middle of Penzing's addresses, within the parish
    let (lat, lon) = (places[0]["lat"].as_f64().unwrap(), places[0]["lon"].as_f64().unwrap());
    assert!((48.0..48.12).contains(&lat) && (10.88..10.98).contains(&lon), "{lat},{lon}");

    // while typing: every postcode beginning so
    let typing: Value = serde_json::from_str(&e.search("869", None, 10)).unwrap();
    assert!(typing.as_array().unwrap().len() > 1, "{typing}");
    assert!(typing.as_array().unwrap().iter().all(|p| p["postcode"].as_str().unwrap().starts_with("869")), "{typing}");
    // a house number or a street with a number is no postcode search
    let street: Value = serde_json::from_str(&e.search("Hauptstraße 86929", None, 5)).unwrap();
    assert_eq!(street[0]["kind"], "street", "{street}");
}
