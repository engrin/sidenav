//! SideNav's Android layer. The app talks to router and search through a few JNI calls (open, search, reverse,
//! route, checkCorrections, motorways, setTraffic, close) that exchange JSON strings, so new route options or result fields need no new
//! JNI signatures.
//!
//! All logic is in [`Engine`], plain Rust that the tests run on the host; the `Java_*` functions only convert
//! arguments, catch panics and turn errors into Java exceptions. The Kotlin side is `net.sidenav.app.core.Native`.

use jni::objects::{JClass, JString};
use jni::sys::{jdouble, jint, jlong, jstring};
use jni::JNIEnv;
use serde_json::{json, Value};
use sidenav_router::corrections::{self, Correction, Kind as Fix};
use sidenav_router::route::RouteError;
use sidenav_router::{plan, Graph, Lang, Optimize, Options, Side, P};
use sidenav_search::{Index, Kind, Place};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::sync::RwLock;

pub mod traffic;

/// One region's routing file and search index, open for the life of the app.
pub struct Engine {
    graph: Graph,
    index: Index,
    corrections: Vec<Correction>,
    /// Live traffic as corrections ([`traffic`]), kept until replaced by [`Engine::set_traffic`].
    traffic: RwLock<Vec<Correction>>,
}

// The app calls search and route from different threads at once.
const _: () = {
    const fn sync<T: Sync + Send>() {}
    sync::<Engine>();
};

impl Engine {
    /// Opens `.snr` and `.idx`; `corrections` is the user's TOML file, ignored when it does not exist.
    pub fn open(snr: &Path, idx: &Path, corrections: Option<&Path>) -> Result<Engine, String> {
        let graph = Graph::open(snr).map_err(|e| format!("{}: {e}", snr.display()))?;
        let index = Index::open(idx).map_err(|e| format!("{}: {e}", idx.display()))?;
        let corrections = match corrections.filter(|p| p.exists()) {
            Some(p) => {
                let text = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
                corrections::parse(&text).map_err(|e| format!("{}: {e}", p.display()))?
            }
            None => Vec::new(),
        };
        Ok(Engine { graph, index, corrections, traffic: RwLock::new(Vec::new()) })
    }

    /// Checks a corrections file (TOML) against this region before it is saved:
    /// `{"ok":true,"count":n,"unmatched":[{"index":i,"kind":"stop","at":[lat,lon],"note":"…"|null}]}` (entries that
    /// lie on no road, `index` counted from 1), or `{"ok":false,"message":"…"}` when the text does not parse.
    pub fn check_corrections(&self, text: &str) -> String {
        let list = match corrections::parse(text) {
            Ok(l) => l,
            Err(m) => return json!({"ok": false, "message": m}).to_string(),
        };
        let fix = corrections::resolve(&self.graph, &list);
        let unmatched: Vec<Value> = fix
            .unmatched
            .iter()
            .map(|&i| {
                let c = &list[i];
                let kind = match c.kind {
                    Fix::Stop => "stop",
                    Fix::GiveWay => "give_way",
                    Fix::Signals => "signals",
                    Fix::None => "none",
                    Fix::Delay => "delay",
                    Fix::Avoid => "avoid",
                };
                json!({"index": i + 1, "kind": kind, "at": c.at, "note": c.note})
            })
            .collect();
        json!({"ok": true, "count": list.len(), "unmatched": unmatched}).to_string()
    }

    /// The region's motorways as the traffic service names them: a JSON array, `["A8","A9","A99",…]`.
    pub fn motorways(&self) -> String {
        json!(traffic::motorways(&self.graph)).to_string()
    }

    /// Replaces the live traffic used by every route from now on with the jams and closures in `answers` (a JSON
    /// array of the traffic service's answers; `[]` clears it). Answers
    /// `{"ok":true,"records":n,"outside":n,"ignored":n,"unmatched":n,"events":[{"id","kind":"jam|closure","title",
    /// "subtitle","delay_s","line":[[lat,lon],…]}]}` (the events in use), or `{"ok":false,"message":"…"}` and clears it.
    pub fn set_traffic(&self, answers: &str) -> String {
        let r = traffic::read(&self.graph, answers);
        let mut t = self.traffic.write().unwrap_or_else(|e| e.into_inner());
        match r {
            Ok(o) => {
                *t = o.corrections.clone();
                o.summary().to_string()
            }
            Err(m) => {
                t.clear();
                json!({"ok": false, "message": m}).to_string()
            }
        }
    }

    /// Search as the user types: a JSON array of places, nearest to `near` first when given. A postcode alone
    /// ("86929", from three digits on as typed) gives its towns, which the search index cannot find.
    pub fn search(&self, text: &str, near: Option<(f64, f64)>, limit: usize) -> String {
        let mut places = self.postcode_towns(text.trim(), limit);
        places.extend(self.index.search(text, near, limit, "de"));
        places.truncate(limit.max(1));
        Value::Array(places.iter().map(place_json).collect()).to_string()
    }

    /// The towns of the postcodes that begin with `digits` (3 to 5 of them), as localities.
    fn postcode_towns(&self, digits: &str, limit: usize) -> Vec<Place> {
        if !(3..=5).contains(&digits.len()) || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return Vec::new();
        }
        let towns = self.graph.postcodes(digits);
        towns
            .into_iter()
            .take(limit.max(1))
            .map(|(code, town, at)| Place {
                kind: Kind::Locality,
                lat: at.lat,
                lon: at.lon,
                name: town.to_string(),
                street: None,
                housenumber: None,
                postcode: Some(code.to_string()),
                city: None,
                osm_tag: "boundary=postal_code".to_string(),
                fallback: None,
            })
            .collect()
    }

    /// What lies at a point (a tap on the map): a JSON array of places, nearest first.
    pub fn reverse(&self, lat: f64, lon: f64, limit: usize) -> String {
        let places: Vec<Value> = self.index.reverse(lat, lon, limit, "de").iter().map(place_json).collect();
        Value::Array(places).to_string()
    }

    /// A route from a JSON request:
    /// `{"from":[lat,lon], "to":[lat,lon], "side":"right|left|any", "target_street":"…"|null,
    ///   "optimize":"time|distance", "heading":deg|null}`.
    /// Answers `{"ok":true,"route":{…}}` (fields of `sidenav_router::Route`, instructions in German) or
    /// `{"ok":false,"error":"no_road_near_start|no_road_near_target|no_route|bad_request","message":"…"}`.
    pub fn route(&self, request: &str) -> String {
        match self.route_value(request) {
            Ok(v) => v,
            Err((code, msg)) => json!({"ok": false, "error": code, "message": msg}),
        }
        .to_string()
    }

    fn route_value(&self, request: &str) -> Result<Value, (&'static str, String)> {
        let bad = |m: String| ("bad_request", m);
        let r: Value = serde_json::from_str(request).map_err(|e| bad(e.to_string()))?;
        let point = |k: &str| -> Result<P, (&'static str, String)> {
            let a = r[k].as_array().filter(|a| a.len() == 2).ok_or_else(|| bad(format!("{k}: [lat, lon] expected")))?;
            match (a[0].as_f64(), a[1].as_f64()) {
                (Some(lat), Some(lon)) => Ok(P::new(lat, lon)),
                _ => Err(bad(format!("{k}: numbers expected"))),
            }
        };
        let (from, to) = (point("from")?, point("to")?);
        let side: Side = r["side"].as_str().unwrap_or("any").parse().map_err(bad)?;
        let optimize: Optimize = r["optimize"].as_str().unwrap_or("time").parse().map_err(bad)?;
        let opts = Options {
            side,
            optimize,
            target_street: r["target_street"].as_str().map(str::to_string),
            start_heading: r["heading"].as_f64(),
            corrections: self.corrections.clone(),
            traffic: self.traffic.read().unwrap_or_else(|e| e.into_inner()).clone(),
            ..Options::default()
        };
        match plan(&self.graph, from, to, &opts, Lang::De) {
            Ok(route) => Ok(json!({"ok": true, "route": route})),
            Err(e) => Err((
                match e {
                    RouteError::NoRoadNearStart => "no_road_near_start",
                    RouteError::NoRoadNearTarget => "no_road_near_target",
                    RouteError::NoRoute => "no_route",
                },
                e.to_string(),
            )),
        }
    }
}

fn place_json(p: &Place) -> Value {
    let kind = match p.kind {
        Kind::Address => "address",
        Kind::Street => "street",
        Kind::Locality => "locality",
        Kind::Poi => "poi",
    };
    json!({
        "kind": kind,
        "label": p.label(),
        "lat": p.lat,
        "lon": p.lon,
        "name": p.name,
        "street": p.street,
        "housenumber": p.housenumber,
        "postcode": p.postcode,
        "city": p.city,
        "osm_tag": p.osm_tag,
        // what to pass to route() as target_street
        "target_street": p.destination().target_street,
        // false: route with side "any" (the point is on the street or a town's centre)
        "side_matters": p.destination().side_matters,
        // set when this stands in for what was typed: "Hausnummer 37 nicht gefunden – Straße"
        "hint": p.hint(),
    })
}

// ---------------------------------------------------------------- JNI

fn throw(env: &mut JNIEnv, msg: &str) {
    let _ = env.throw_new("java/io/IOException", msg);
}

fn string(env: &mut JNIEnv, s: &JString) -> Option<String> {
    if s.is_null() {
        return None;
    }
    env.get_string(s).ok().map(Into::into)
}

/// Runs `f` and returns its string to Java; panics and errors become an IOException and null.
fn answer(env: &mut JNIEnv, f: impl FnOnce(&mut JNIEnv) -> Result<String, String>) -> jstring {
    let r = catch_unwind(AssertUnwindSafe(|| f(env))).unwrap_or_else(|_| Err("internal error (panic)".into()));
    match r.and_then(|s| env.new_string(s).map_err(|e| e.to_string())) {
        Ok(s) => s.into_raw(),
        Err(m) => {
            throw(env, &m);
            std::ptr::null_mut()
        }
    }
}

/// # Safety
/// `h` must be 0 or a handle from `open` that was not closed.
unsafe fn engine<'a>(h: jlong) -> Result<&'a Engine, String> {
    (h as *const Engine).as_ref().ok_or_else(|| "engine is closed".to_string())
}

#[no_mangle]
pub extern "system" fn Java_net_sidenav_app_core_Native_open(
    mut env: JNIEnv,
    _: JClass,
    snr: JString,
    idx: JString,
    corrections: JString,
) -> jlong {
    let r = catch_unwind(AssertUnwindSafe(|| {
        let snr = string(&mut env, &snr).ok_or("snr path is null")?;
        let idx = string(&mut env, &idx).ok_or("idx path is null")?;
        let corr = string(&mut env, &corrections);
        Engine::open(Path::new(&snr), Path::new(&idx), corr.as_deref().map(Path::new))
    }))
    .unwrap_or_else(|_| Err("internal error (panic)".into()));
    match r {
        Ok(e) => Box::into_raw(Box::new(e)) as jlong,
        Err(m) => {
            throw(&mut env, &m);
            0
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_net_sidenav_app_core_Native_search(
    mut env: JNIEnv,
    _: JClass,
    h: jlong,
    text: JString,
    lat: jdouble,
    lon: jdouble,
    limit: jint,
) -> jstring {
    answer(&mut env, |env| {
        let e = unsafe { engine(h) }?;
        let text = string(env, &text).unwrap_or_default();
        let near = (lat.is_finite() && lon.is_finite()).then_some((lat, lon));
        Ok(e.search(&text, near, limit.max(1) as usize))
    })
}

#[no_mangle]
pub extern "system" fn Java_net_sidenav_app_core_Native_reverse(
    mut env: JNIEnv,
    _: JClass,
    h: jlong,
    lat: jdouble,
    lon: jdouble,
    limit: jint,
) -> jstring {
    answer(&mut env, |_| Ok(unsafe { engine(h) }?.reverse(lat, lon, limit.max(1) as usize)))
}

#[no_mangle]
pub extern "system" fn Java_net_sidenav_app_core_Native_route(mut env: JNIEnv, _: JClass, h: jlong, request: JString) -> jstring {
    answer(&mut env, |env| {
        let e = unsafe { engine(h) }?;
        let req = string(env, &request).ok_or("request is null")?;
        Ok(e.route(&req))
    })
}

#[no_mangle]
pub extern "system" fn Java_net_sidenav_app_core_Native_checkCorrections(
    mut env: JNIEnv,
    _: JClass,
    h: jlong,
    text: JString,
) -> jstring {
    answer(&mut env, |env| {
        let e = unsafe { engine(h) }?;
        Ok(e.check_corrections(&string(env, &text).unwrap_or_default()))
    })
}

#[no_mangle]
pub extern "system" fn Java_net_sidenav_app_core_Native_motorways(mut env: JNIEnv, _: JClass, h: jlong) -> jstring {
    answer(&mut env, |_| Ok(unsafe { engine(h) }?.motorways()))
}

#[no_mangle]
pub extern "system" fn Java_net_sidenav_app_core_Native_setTraffic(mut env: JNIEnv, _: JClass, h: jlong, answers: JString) -> jstring {
    answer(&mut env, |env| {
        let e = unsafe { engine(h) }?;
        Ok(e.set_traffic(&string(env, &answers).unwrap_or_default()))
    })
}

#[no_mangle]
pub extern "system" fn Java_net_sidenav_app_core_Native_close(_: JNIEnv, _: JClass, h: jlong) {
    if h != 0 {
        // Safety: the Kotlin side hands over each handle from open() once and never uses it again.
        drop(unsafe { Box::from_raw(h as *mut Engine) });
    }
}
