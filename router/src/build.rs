//! Builds a `.snr` routing file from an OpenStreetMap `.osm.pbf` extract (car profile, Germany defaults).

use crate::format::{class, Control, EdgeInfo, GridSpec, Sections, ONLY_BIT};
use crate::format::*;
use crate::geo::{dist, P};
use osmpbf::{Element, ElementReader, RelMemberType};
use std::collections::HashMap;
use std::path::Path;
use std::time::Instant;

/// Grid cell size for the snapping index, in degrees * 1e7 (0.005 deg, about 550 m north-south).
const CELL: i32 = 50_000;
/// Connected parts of the network with fewer nodes than this are never snapped to.
const MIN_COMPONENT: usize = 500;

#[derive(Clone, Copy)]
struct WayAttr {
    class: u8,
    link: bool,
    roundabout: bool,
    driveway: bool,
    destination: bool,
    speed_fwd: u8,
    speed_bwd: u8,
    tunnel: bool,
    track: bool,
    /// posted limits (km/h, 0 = unknown, LIMIT_NONE = none)
    limit_fwd: u8,
    limit_bwd: u8,
}

struct WayRec {
    id: i64,
    attr: WayAttr,
    /// lane pattern (`LanePatterns`, with `NO_ARROWS`) forward and backward; u32::MAX = none
    lanes: [u32; 2],
    /// signpost tags (index into the sign list) forward and backward; u32::MAX = none
    signs: [u32; 2],
    name: u32,
    refn: u32,
    first: usize,
    last: usize,
}

struct Restriction {
    from_way: i64,
    via: i64,
    to_way: i64,
    only: bool,
}

/// Which way along the OSM way a sign applies to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CtrlDir {
    Forward,
    Backward,
    Both,
    /// not tagged: a stop or give-way sign then applies towards the nearer junction
    Unknown,
}

/// A stop sign, give-way sign or traffic lights on a node (`highway=stop|give_way|traffic_signals`).
fn node_control<'a>(tags: impl Iterator<Item = (&'a str, &'a str)>) -> Option<(Control, CtrlDir)> {
    let mut kind = None;
    let mut dir = CtrlDir::Unknown;
    for (k, v) in tags {
        match (k, v) {
            ("highway", "stop") => kind = Some(Control::Stop),
            ("highway", "give_way") => kind = Some(Control::GiveWay),
            ("highway", "traffic_signals") => kind = Some(Control::Signals),
            ("direction" | "traffic_signals:direction", d) => {
                dir = match d {
                    "forward" => CtrlDir::Forward,
                    "backward" => CtrlDir::Backward,
                    "both" => CtrlDir::Both,
                    _ => CtrlDir::Unknown,
                }
            }
            _ => {}
        }
    }
    kind.map(|k| (k, dir))
}

/// When two controls end up on one directed edge, keep the one that costs the most time.
fn control_rank(c: Control) -> u8 {
    match c {
        Control::Signals => 0,
        Control::Stop => 1,
        Control::GiveWay => 2,
    }
}

pub struct BuildStats {
    pub ways: usize,
    pub nodes: usize,
    pub edges: usize,
    pub island_edges: usize,
    pub restrictions: usize,
    pub restrictions_used: usize,
    pub controls: usize,
    /// directed edges with lane arrows, and distinct lane patterns
    pub lane_dedges: usize,
    pub lane_patterns: usize,
    /// (postcode, town) pairs from the address nodes
    pub postcodes: usize,
    /// motorway junction nodes in the graph, and directed edges with signpost tags
    pub junctions: usize,
    pub sign_dedges: usize,
}

fn parse_maxspeed(v: &str) -> Option<f64> {
    let v = v.trim();
    match v {
        "DE:urban" | "AT:urban" | "CH:urban" => return Some(50.0),
        "DE:rural" | "AT:rural" | "CH:rural" => return Some(100.0),
        "DE:motorway" | "none" | "signals" => return Some(130.0),
        "DE:living_street" | "walk" => return Some(7.0),
        "DE:bicycle_road" => return Some(30.0),
        _ => {}
    }
    if v.starts_with("DE:zone") {
        return v.trim_start_matches("DE:zone").trim_start_matches(':').parse().ok();
    }
    let (num, mph) = match v.strip_suffix("mph") {
        Some(n) => (n.trim(), true),
        None => (v, false),
    };
    let n: f64 = num.parse().ok()?;
    Some(if mph { n * 1.609 } else { n })
}

/// The limit as the sign shows it: km/h, LIMIT_NONE for no limit, None when unknown or variable.
fn posted_limit(v: &str) -> Option<u8> {
    match v.trim() {
        "none" | "DE:motorway" => Some(LIMIT_NONE),
        "signals" | "variable" => None,
        v => parse_maxspeed(v).map(|l| l.round().clamp(1.0, 250.0) as u8),
    }
}

/// Expected driving speed for a posted limit: traffic, junctions and curves keep you below it.
fn drive_speed(limit: f64, class: u8) -> f64 {
    if class == class::MOTORWAY && limit >= 130.0 {
        return 120.0;
    }
    (limit * 0.85).max(5.0)
}

fn way_attr(t: &HashMap<&str, &str>) -> Option<WayAttr> {
    let hw = *t.get("highway")?;
    let (cls, link, default) = match hw {
        "motorway" => (class::MOTORWAY, false, 120.0),
        "motorway_link" => (class::MOTORWAY, true, 60.0),
        "trunk" => (class::TRUNK, false, 90.0),
        "trunk_link" => (class::TRUNK, true, 50.0),
        "primary" => (class::PRIMARY, false, 65.0),
        "primary_link" => (class::PRIMARY, true, 45.0),
        "secondary" => (class::SECONDARY, false, 60.0),
        "secondary_link" => (class::SECONDARY, true, 40.0),
        "tertiary" => (class::TERTIARY, false, 50.0),
        "tertiary_link" => (class::TERTIARY, true, 35.0),
        "unclassified" | "road" => (class::UNCLASSIFIED, false, 45.0),
        "residential" => (class::RESIDENTIAL, false, 30.0),
        "living_street" => (class::LIVING_STREET, false, 7.0),
        "service" => (class::SERVICE, false, 15.0),
        // farm and field tracks: often the only way to a farmstead; used like driveways, see `driveway` below
        "track" => (class::SERVICE, false, 10.0),
        _ => return None,
    };
    if t.get("area") == Some(&"yes") {
        return None;
    }
    if matches!(t.get("service").copied(), Some("emergency_access")) {
        return None;
    }
    // the most specific access tag wins
    let access = ["motorcar", "motor_vehicle", "vehicle", "access"].iter().find_map(|k| t.get(k)).copied();
    if matches!(
        access,
        Some("no" | "private" | "agricultural" | "forestry" | "delivery" | "emergency" | "bus" | "psv")
    ) {
        return None;
    }
    let roundabout = matches!(t.get("junction").copied(), Some("roundabout" | "circular"));
    let (mut fwd, mut bwd) = (true, true);
    match t.get("oneway").copied() {
        Some("yes" | "true" | "1") => bwd = false,
        Some("-1" | "reverse") => fwd = false,
        Some("reversible" | "alternating") => return None,
        Some("no") => {}
        _ => {
            if roundabout || (cls == class::MOTORWAY) {
                bwd = false;
            }
        }
    }
    let limit = |k: &str| t.get(k).and_then(|v| parse_maxspeed(v));
    let base = limit("maxspeed").map(|l| drive_speed(l, cls)).unwrap_or(default);
    let sf = limit("maxspeed:forward").map(|l| drive_speed(l, cls)).unwrap_or(base);
    let sb = limit("maxspeed:backward").map(|l| drive_speed(l, cls)).unwrap_or(base);
    let to_u8 = |s: f64| s.round().clamp(1.0, 250.0) as u8;
    let posted = |k: &str| t.get(k).and_then(|v| posted_limit(v));
    let pbase = posted("maxspeed");
    Some(WayAttr {
        class: cls,
        link,
        roundabout,
        track: hw == "track",
        driveway: hw == "track" || (cls == class::SERVICE && t.get("service") == Some(&"driveway")),
        destination: cls == class::SERVICE
            && (matches!(access, Some("destination" | "customers"))
                || matches!(t.get("service").copied(), Some("parking_aisle" | "drive-through"))),
        speed_fwd: if fwd { to_u8(sf) } else { 0 },
        speed_bwd: if bwd { to_u8(sb) } else { 0 },
        tunnel: matches!(t.get("tunnel").copied(), Some("yes" | "building_passage" | "avalanche_protector")),
        limit_fwd: posted("maxspeed:forward").or(pbase).unwrap_or(0),
        limit_bwd: posted("maxspeed:backward").or(pbase).unwrap_or(0),
    })
}

/// One lane of `turn:lanes` ("left;through", "none", "") as `lane` bits. Rare values (`slide_left`, `next_right`)
/// add nothing.
fn lane_arrows(v: &str) -> u32 {
    v.split(';')
        .map(|x| match x.trim() {
            "through" => lane::THROUGH,
            "left" => lane::LEFT,
            "slight_left" => lane::SLIGHT_LEFT,
            "sharp_left" => lane::SHARP_LEFT,
            "right" => lane::RIGHT,
            "slight_right" => lane::SLIGHT_RIGHT,
            "sharp_right" => lane::SHARP_RIGHT,
            "reverse" => lane::REVERSE,
            "merge_to_left" => lane::MERGE_TO_LEFT,
            "merge_to_right" => lane::MERGE_TO_RIGHT,
            _ => 0,
        })
        .fold(0, |a, b| a | b)
}

/// The lanes of a way in one driving direction (`fwd`: along the way), left to right as the driver sees them, and
/// whether they carry arrows. `turn:lanes:forward|backward`, or plain `turn:lanes` when the way is one-way (in
/// either direction); without arrows the number from `lanes:forward|backward` or `lanes` (a two-way road's even
/// `lanes` split in half, as the wiki says). Lanes not for cars (`psv:lanes=designated`, `motor_vehicle:lanes=no`)
/// get `NO_CAR`. None for a single lane.
fn way_lanes(t: &HashMap<&str, &str>, fwd: bool, oneway: bool) -> Option<(Vec<u32>, bool)> {
    let dir = if fwd { ":forward" } else { ":backward" };
    let get = |k: &str| t.get(format!("{k}{dir}").as_str()).or(if oneway { t.get(k) } else { None }).copied();
    if let Some(v) = get("turn:lanes") {
        let mut lanes: Vec<u32> = v.split('|').map(lane_arrows).collect();
        let per = |k: &str| get(k).map(|v| v.split('|').map(str::trim).collect::<Vec<_>>()).filter(|v| v.len() == lanes.len());
        let car = ["motorcar:lanes", "motor_vehicle:lanes", "vehicle:lanes", "access:lanes"].map(per);
        let bus = ["psv:lanes", "bus:lanes"].map(per);
        for (i, l) in lanes.iter_mut().enumerate() {
            let no_car = match car.iter().flatten().map(|v| v[i]).find(|x| !x.is_empty()) {
                Some(x) => matches!(x, "no" | "private" | "agricultural" | "forestry" | "delivery" | "emergency" | "bus" | "psv"),
                None => bus.iter().flatten().any(|v| matches!(v[i], "designated" | "only")),
            };
            if no_car {
                *l |= lane::NO_CAR;
            }
        }
        return (lanes.len() >= 2 && lanes.len() <= 16).then_some((lanes, true));
    }
    let n: usize = match get("lanes") {
        Some(v) => v.trim().parse().ok()?,
        None if !oneway => t.get("lanes")?.trim().parse::<usize>().ok().filter(|n| n % 2 == 0)? / 2,
        None => return None,
    };
    (n >= 2 && n <= 16).then(|| (vec![0; n], false))
}

/// The signpost keys stored per directed edge, in the order of the `S_SIGN_*` sections after `S_SIGN_DEDGE`.
const SIGN_KEYS: [&str; 6] =
    ["destination", "destination:ref", "destination:symbol", "junction:ref", "destination:lanes", "destination:ref:lanes"];

/// The signpost tags of a way in one driving direction (`fwd`: along the way): `KEY:forward|backward`, or the plain
/// key on a one-way way and, on a two-way way, forward (as the wiki reads it). None without any.
fn way_sign(t: &HashMap<&str, &str>, fwd: bool, oneway: bool, names: &mut Names) -> Option<[u32; 6]> {
    let dir = if fwd { ":forward" } else { ":backward" };
    let v = SIGN_KEYS.map(|k| {
        let v = t.get(format!("{k}{dir}").as_str()).or(if oneway || fwd { t.get(k) } else { None });
        names.get(v.map_or("", |v| v.trim()))
    });
    v.iter().any(|&x| x != 0).then_some(v)
}

/// Lane patterns, each stored once (`S_LANE_FIRST`, `S_LANE_MASK`).
struct LanePatterns {
    index: HashMap<Vec<u32>, u32>,
    first: Vec<u32>,
    masks: Vec<u32>,
}

impl LanePatterns {
    fn get(&mut self, lanes: Option<(Vec<u32>, bool)>) -> u32 {
        let Some((v, arrows)) = lanes else { return u32::MAX };
        let k = match self.index.get(&v) {
            Some(&k) => k,
            None => {
                let k = self.first.len() as u32 - 1;
                self.masks.extend_from_slice(&v);
                self.first.push(self.masks.len() as u32);
                self.index.insert(v, k);
                k
            }
        };
        if arrows { k } else { k | NO_ARROWS }
    }
}

fn restriction(r: &osmpbf::Relation) -> Option<Restriction> {
    let tags: HashMap<&str, &str> = r.tags().collect();
    if tags.get("type") != Some(&"restriction") {
        return None;
    }
    let value = tags.get("restriction:motorcar").or(tags.get("restriction"))?;
    if let Some(except) = tags.get("except") {
        if except.split(';').any(|x| matches!(x.trim(), "motorcar" | "motor_vehicle")) {
            return None;
        }
    }
    let only = if value.starts_with("only_") {
        true
    } else if value.starts_with("no_") {
        false
    } else {
        return None;
    };
    let (mut from, mut via, mut to) = (None, None, None);
    for m in r.members() {
        match (m.role().unwrap_or(""), &m.member_type) {
            ("from", RelMemberType::Way) if from.is_none() => from = Some(m.member_id),
            ("via", RelMemberType::Node) if via.is_none() => via = Some(m.member_id),
            ("to", RelMemberType::Way) if to.is_none() => to = Some(m.member_id),
            ("from" | "via" | "to", _) => return None, // via-way and multi-member restrictions: not yet supported
            _ => {}
        }
    }
    Some(Restriction { from_way: from?, via: via?, to_way: to?, only })
}

struct Names {
    list: Vec<String>,
    index: HashMap<String, u32>,
}

impl Names {
    fn new() -> Names {
        Names { list: vec![String::new()], index: HashMap::from([(String::new(), 0)]) }
    }
    fn get(&mut self, s: &str) -> u32 {
        if let Some(&i) = self.index.get(s) {
            return i;
        }
        let i = self.list.len() as u32;
        self.list.push(s.to_string());
        self.index.insert(s.to_string(), i);
        i
    }
}

/// Strongly connected components of a directed graph on `n` nodes (Kosaraju, iterative): the component of each
/// node, and the size of each component.
fn scc(n: usize, arcs: &[(u32, u32)]) -> (Vec<u32>, Vec<usize>) {
    let csr = |rev: bool| {
        let mut first = vec![0u32; n + 1];
        for &(a, b) in arcs {
            first[if rev { b } else { a } as usize + 1] += 1;
        }
        for v in 0..n {
            first[v + 1] += first[v];
        }
        let mut fill = first.clone();
        let mut to = vec![0u32; arcs.len()];
        for &(a, b) in arcs {
            let (a, b) = if rev { (b, a) } else { (a, b) };
            to[fill[a as usize] as usize] = b;
            fill[a as usize] += 1;
        }
        (first, to)
    };
    let (ff, ft) = csr(false);
    let (rf, rt) = csr(true);
    // pass 1: nodes in order of finishing a depth-first search
    let mut order = Vec::with_capacity(n);
    let mut seen = vec![false; n];
    let mut stack: Vec<(u32, u32)> = Vec::new();
    for s in 0..n as u32 {
        if seen[s as usize] {
            continue;
        }
        seen[s as usize] = true;
        stack.push((s, ff[s as usize]));
        while let Some(top) = stack.last_mut() {
            let (v, i) = *top;
            if i < ff[v as usize + 1] {
                top.1 += 1;
                let w = ft[i as usize];
                if !seen[w as usize] {
                    seen[w as usize] = true;
                    stack.push((w, ff[w as usize]));
                }
            } else {
                order.push(v);
                stack.pop();
            }
        }
    }
    // pass 2: on the reversed graph, latest finished first
    let mut comp = vec![u32::MAX; n];
    let mut size = Vec::new();
    let mut todo = Vec::new();
    for &s in order.iter().rev() {
        if comp[s as usize] != u32::MAX {
            continue;
        }
        let c = size.len() as u32;
        comp[s as usize] = c;
        let mut k = 1;
        todo.push(s);
        while let Some(v) = todo.pop() {
            for &w in &rt[rf[v as usize] as usize..rf[v as usize + 1] as usize] {
                if comp[w as usize] == u32::MAX {
                    comp[w as usize] = c;
                    k += 1;
                    todo.push(w);
                }
            }
        }
        size.push(k);
    }
    (comp, size)
}

pub fn build(pbf: &Path, out: &Path, log: &mut dyn FnMut(&str)) -> Result<BuildStats, Box<dyn std::error::Error>> {
    let t0 = Instant::now();

    // ---- pass 1: ways and turn restrictions
    let mut ways: Vec<WayRec> = Vec::new();
    let mut refs: Vec<i64> = Vec::new();
    let mut restrictions: Vec<Restriction> = Vec::new();
    let mut names = Names::new();
    let mut pats = LanePatterns { index: HashMap::new(), first: vec![0], masks: Vec::new() };
    let mut signs: Vec<[u32; 6]> = Vec::new();
    ElementReader::from_path(pbf)?.for_each(|el| match el {
        Element::Way(w) => {
            let tags: HashMap<&str, &str> = w.tags().collect();
            if let Some(attr) = way_attr(&tags) {
                let first = refs.len();
                refs.extend(w.refs());
                if refs.len() - first < 2 {
                    refs.truncate(first);
                    return;
                }
                let name = names.get(tags.get("name").copied().unwrap_or(""));
                let refn = names.get(tags.get("ref").copied().unwrap_or(""));
                let (f, b) = (attr.speed_fwd > 0, attr.speed_bwd > 0);
                let lanes = [
                    if f { pats.get(way_lanes(&tags, true, !b)) } else { u32::MAX },
                    if b { pats.get(way_lanes(&tags, false, !f)) } else { u32::MAX },
                ];
                let mut sign = |dir: bool, oneway: bool| {
                    if !(attr.link || attr.class <= class::TRUNK) {
                        return u32::MAX;
                    }
                    match way_sign(&tags, dir, oneway, &mut names) {
                        Some(v) => {
                            signs.push(v);
                            signs.len() as u32 - 1
                        }
                        None => u32::MAX,
                    }
                };
                let signs = [if f { sign(true, !b) } else { u32::MAX }, if b { sign(false, !f) } else { u32::MAX }];
                ways.push(WayRec { id: w.id(), attr, lanes, signs, name, refn, first, last: refs.len() });
            }
        }
        Element::Relation(r) => {
            if let Some(x) = restriction(&r) {
                restrictions.push(x);
            }
        }
        _ => {}
    })?;
    log(&format!("pass 1: {} car ways, {} way nodes, {} turn restrictions ({:.1?})", ways.len(), refs.len(), restrictions.len(), t0.elapsed()));

    // ---- which way nodes become graph nodes: shared by ways, way ends, restriction via nodes
    let mut ids = refs.clone();
    ids.sort_unstable();
    ids.dedup();
    let mut uses = vec![0u8; ids.len()];
    let pos = |ids: &[i64], id: i64| ids.binary_search(&id).ok();
    for &r in &refs {
        let i = pos(&ids, r).unwrap();
        uses[i] = uses[i].saturating_add(1);
    }
    let mut is_graph: Vec<bool> = uses.iter().map(|&u| u >= 2).collect();
    for w in &ways {
        is_graph[pos(&ids, refs[w.first]).unwrap()] = true;
        is_graph[pos(&ids, refs[w.last - 1]).unwrap()] = true;
    }
    for r in &restrictions {
        if let Some(i) = pos(&ids, r.via) {
            is_graph[i] = true;
        }
    }
    drop(uses);

    // ---- pass 2: coordinates
    let mut coord: Vec<(i32, i32)> = vec![(i32::MIN, i32::MIN); ids.len()];
    let mut node_ctrl: HashMap<usize, (Control, CtrlDir)> = HashMap::new();
    // motorway junction nodes: (exit number, name)
    let mut node_junc: HashMap<usize, (String, String)> = HashMap::new();
    let junction = |tags: &mut dyn Iterator<Item = (&str, &str)>| {
        let (mut is, mut r, mut name) = (false, "", "");
        for (k, v) in tags {
            match k {
                "highway" => is = v == "motorway_junction",
                "ref" => r = v,
                "name" => name = v,
                _ => {}
            }
        }
        (is && !(r.is_empty() && name.is_empty())).then(|| (r.trim().to_string(), name.trim().to_string()))
    };
    // address nodes by (postcode, town): count and sum of coordinates, for the postcode search
    let mut post: HashMap<(String, String), (i64, i64, i64)> = HashMap::new();
    let mut add_post = |tags: &mut dyn Iterator<Item = (&str, &str)>, lat: i32, lon: i32| {
        let (mut code, mut town) = (None, None);
        for (k, v) in tags {
            match k {
                "addr:postcode" => code = Some(v),
                "addr:city" => town = Some(v),
                _ => {}
            }
        }
        if let (Some(c), Some(t)) = (code, town) {
            let e = post.entry((c.to_string(), t.to_string())).or_default();
            *e = (e.0 + 1, e.1 + lat as i64, e.2 + lon as i64);
        }
    };
    ElementReader::from_path(pbf)?.for_each(|el| match el {
        Element::Node(n) => {
            if let Ok(i) = ids.binary_search(&n.id()) {
                coord[i] = (n.decimicro_lat(), n.decimicro_lon());
                if let Some(c) = node_control(n.tags()) {
                    node_ctrl.insert(i, c);
                }
                if let Some(j) = junction(&mut n.tags()) {
                    node_junc.insert(i, j);
                }
            }
            add_post(&mut n.tags(), n.decimicro_lat(), n.decimicro_lon());
        }
        Element::DenseNode(n) => {
            if let Ok(i) = ids.binary_search(&n.id()) {
                coord[i] = (n.decimicro_lat(), n.decimicro_lon());
                if let Some(c) = node_control(n.tags()) {
                    node_ctrl.insert(i, c);
                }
                if let Some(j) = junction(&mut n.tags()) {
                    node_junc.insert(i, j);
                }
            }
            add_post(&mut n.tags(), n.decimicro_lat(), n.decimicro_lon());
        }
        _ => {}
    })?;
    log(&format!("pass 2: coordinates of {} nodes, {} traffic controls ({:.1?})", ids.len(), node_ctrl.len(), t0.elapsed()));

    // ---- graph nodes
    let mut gid = vec![u32::MAX; ids.len()];
    let (mut node_lat, mut node_lon) = (Vec::new(), Vec::new());
    for i in 0..ids.len() {
        if is_graph[i] && coord[i].0 != i32::MIN {
            gid[i] = node_lat.len() as u32;
            node_lat.push(coord[i].0);
            node_lon.push(coord[i].1);
        }
    }
    let n = node_lat.len();
    let mut junc: Vec<(u32, u32, u32)> = node_junc
        .iter()
        .filter(|(&i, _)| gid[i] != u32::MAX)
        .map(|(&i, (r, name))| (gid[i], names.get(r), names.get(name)))
        .collect();
    junc.sort_unstable();
    drop(node_junc);

    // ---- edges: split ways at graph nodes
    let mut e_from = Vec::new();
    let mut e_to = Vec::new();
    let mut e_len = Vec::new();
    let mut e_info = Vec::new();
    let mut e_limit: Vec<u32> = Vec::new();
    let mut e_name = Vec::new();
    let mut e_ref = Vec::new();
    let mut e_way = Vec::new();
    let mut e_lanes: Vec<(u32, u32)> = Vec::new(); // (directed edge, lane pattern)
    let mut e_signs: Vec<(u32, u32)> = Vec::new(); // (directed edge, index into signs)
    let mut geom_first = vec![0u32];
    let (mut geom_lat, mut geom_lon) = (Vec::new(), Vec::new());
    let mut pending: Vec<(i32, i32)> = Vec::new();
    // controls on the edge being built: (metres from its start, kind, direction)
    let mut pending_ctrl: Vec<(f64, Control, CtrlDir)> = Vec::new();
    // (directed edge, control) for signs between junctions; (graph node, control) for signs on a junction node
    let mut ctrl: Vec<(u32, Control)> = Vec::new();
    let mut junction_ctrl: HashMap<u32, Control> = HashMap::new();
    for w in &ways {
        let mut start: Option<u32> = None;
        let mut len = 0.0;
        let mut prev: Option<P> = None;
        pending.clear();
        pending_ctrl.clear();
        for &r in &refs[w.first..w.last] {
            let i = pos(&ids, r).unwrap();
            let (la, lo) = coord[i];
            if la == i32::MIN {
                // node outside the extract: drop the edge in progress
                start = None;
                prev = None;
                pending.clear();
                pending_ctrl.clear();
                continue;
            }
            let p = P::from_e7(la, lo);
            if let Some(q) = prev {
                len += dist(q, p);
            }
            prev = Some(p);
            if gid[i] != u32::MAX {
                if let Some(s) = start {
                    if s != gid[i] || len > 0.0 {
                        e_from.push(s);
                        e_to.push(gid[i]);
                        e_len.push((len * 10.0).round().max(1.0) as u32);
                        e_info.push(EdgeInfo {
                            speed_fwd: w.attr.speed_fwd,
                            speed_bwd: w.attr.speed_bwd,
                            class: w.attr.class,
                            roundabout: w.attr.roundabout,
                            link: w.attr.link,
                            island: false,
                            driveway: w.attr.driveway,
                            destination: w.attr.destination,
                            tunnel: w.attr.tunnel,
                            track: w.attr.track,
                        });
                        e_limit.push(w.attr.limit_fwd as u32 | (w.attr.limit_bwd as u32) << 8);
                        e_name.push(w.name);
                        e_ref.push(w.refn);
                        e_way.push(w.id);
                        for &(a, b) in &pending {
                            geom_lat.push(a);
                            geom_lon.push(b);
                        }
                        geom_first.push(geom_lat.len() as u32);
                        let e = (e_from.len() - 1) as u32;
                        for d in 0..2 {
                            if w.lanes[d] != u32::MAX {
                                e_lanes.push((e * 2 + d as u32, w.lanes[d]));
                            }
                            if w.signs[d] != u32::MAX {
                                e_signs.push((e * 2 + d as u32, w.signs[d]));
                            }
                        }
                        for &(at, kind, dir) in &pending_ctrl {
                            let dirs: &[u32] = match dir {
                                CtrlDir::Forward => &[0],
                                CtrlDir::Backward => &[1],
                                CtrlDir::Both => &[0, 1],
                                // lights between junctions (a pedestrian crossing) stop both directions
                                CtrlDir::Unknown if kind == Control::Signals => &[0, 1],
                                // a sign is put up just before the junction it belongs to
                                CtrlDir::Unknown => if at * 2.0 < len { &[1] } else { &[0] },
                            };
                            ctrl.extend(dirs.iter().map(|&d| (e * 2 + d, kind)));
                        }
                    }
                }
                if let Some(&(kind, _)) = node_ctrl.get(&i) {
                    junction_ctrl.insert(gid[i], kind);
                }
                start = Some(gid[i]);
                len = 0.0;
                pending.clear();
                pending_ctrl.clear();
            } else if start.is_some() {
                pending.push((la, lo));
                if let Some(&(kind, dir)) = node_ctrl.get(&i) {
                    pending_ctrl.push((len, kind, dir));
                }
            }
        }
    }
    let m = e_from.len();
    drop(coord);
    drop(node_ctrl);
    log(&format!("graph: {} nodes, {} edges", n, m));

    // ---- islands: edges not in a large strongly connected part of the network are never snapped to. Directed, so
    // a pocket that can only be entered (one way in, the way out closed for construction) is an island too: a start
    // there could not leave it. Small parts (a car park, a private estate cut off by access tags) are islands; large
    // ones stay: an extract can split a region into big separate parts (Bremen and Bremerhaven). Tracks do not
    // connect (they are only the first or last piece of a route); a track is usable when one end touches the network.
    let mut arcs = Vec::new();
    for e in 0..m {
        let i = e_info[e];
        if !i.track {
            if i.speed_fwd > 0 {
                arcs.push((e_from[e], e_to[e]));
            }
            if i.speed_bwd > 0 {
                arcs.push((e_to[e], e_from[e]));
            }
        }
    }
    let (comp, size) = scc(n, &arcs);
    drop(arcs);
    let big = |v: u32| size[comp[v as usize] as usize] >= MIN_COMPONENT;
    let mut island_edges = 0;
    for e in 0..m {
        let (a, b) = (e_from[e], e_to[e]);
        let ok = if e_info[e].track { big(a) || big(b) } else { big(a) && comp[a as usize] == comp[b as usize] };
        if !ok {
            e_info[e].island = true;
            island_edges += 1;
        }
    }

    // ---- adjacency (CSR over allowed directed edges). Islands are left out: never snapped to, and a route through
    // one could not come back (that is what makes it an island), so searches never spend time in them.
    let mut deg = vec![0u32; n + 1];
    for e in 0..m {
        if e_info[e].island {
            continue;
        }
        if e_info[e].speed_fwd > 0 {
            deg[e_from[e] as usize] += 1;
        }
        if e_info[e].speed_bwd > 0 {
            deg[e_to[e] as usize] += 1;
        }
    }
    let mut first_out = vec![0u32; n + 1];
    for v in 0..n {
        first_out[v + 1] = first_out[v] + deg[v];
    }
    let mut fill = first_out.clone();
    let mut out_d = vec![0u32; first_out[n] as usize];
    for e in 0..m {
        if e_info[e].island {
            continue;
        }
        if e_info[e].speed_fwd > 0 {
            let v = e_from[e] as usize;
            out_d[fill[v] as usize] = (e as u32) * 2;
            fill[v] += 1;
        }
        if e_info[e].speed_bwd > 0 {
            let v = e_to[e] as usize;
            out_d[fill[v] as usize] = (e as u32) * 2 + 1;
            fill[v] += 1;
        }
    }

    // ---- signs on a junction node: they apply to the roads entering it that do not have priority. Lights, and
    // signs on a junction of equal roads, apply to every road entering it.
    if !junction_ctrl.is_empty() {
        let mut incoming: HashMap<u32, Vec<(u32, u8)>> = HashMap::new();
        let mut top: HashMap<u32, u8> = HashMap::new();
        for e in 0..m {
            let i = e_info[e];
            for (node, d, allowed) in [(e_to[e], e as u32 * 2, i.speed_fwd > 0), (e_from[e], e as u32 * 2 + 1, i.speed_bwd > 0)] {
                if junction_ctrl.contains_key(&node) {
                    let t = top.entry(node).or_insert(u8::MAX);
                    *t = (*t).min(i.class);
                    if allowed {
                        incoming.entry(node).or_default().push((d, i.class));
                    }
                }
            }
        }
        for (node, kind) in &junction_ctrl {
            let Some(inc) = incoming.get(node) else { continue };
            let t = top[node];
            let minor = inc.iter().any(|&(_, c)| c > t);
            for &(d, c) in inc {
                if *kind == Control::Signals || !minor || c > t {
                    ctrl.push((d, *kind));
                }
            }
        }
    }
    ctrl.sort_unstable_by_key(|&(d, k)| (d, control_rank(k)));
    ctrl.dedup_by_key(|x| x.0);

    // ---- turn restrictions on directed edges
    let mut way_edges: HashMap<i64, Vec<u32>> = HashMap::new();
    for r in &restrictions {
        way_edges.entry(r.from_way).or_default();
        way_edges.entry(r.to_way).or_default();
    }
    for e in 0..m {
        if let Some(v) = way_edges.get_mut(&e_way[e]) {
            v.push(e as u32);
        }
    }
    let mut pairs: Vec<(u32, u32)> = Vec::new();
    let mut used = 0;
    for r in &restrictions {
        let Some(g) = pos(&ids, r.via).map(|i| gid[i]).filter(|&g| g != u32::MAX) else { continue };
        let mut froms = Vec::new();
        for &e in &way_edges[&r.from_way] {
            let i = e_info[e as usize];
            if e_to[e as usize] == g && i.speed_fwd > 0 {
                froms.push(e * 2);
            }
            if e_from[e as usize] == g && i.speed_bwd > 0 {
                froms.push(e * 2 + 1);
            }
        }
        let mut tos = Vec::new();
        for &e in &way_edges[&r.to_way] {
            let i = e_info[e as usize];
            if e_from[e as usize] == g && i.speed_fwd > 0 {
                tos.push(e * 2);
            }
            if e_to[e as usize] == g && i.speed_bwd > 0 {
                tos.push(e * 2 + 1);
            }
        }
        if froms.is_empty() || tos.is_empty() {
            continue;
        }
        used += 1;
        for &f in &froms {
            for &t in &tos {
                pairs.push((f, if r.only { t | ONLY_BIT } else { t }));
            }
        }
    }
    pairs.sort_unstable();
    pairs.dedup();

    // ---- snapping grid over all non-island edges
    let (min_lat, max_lat) = (*node_lat.iter().min().unwrap_or(&0), *node_lat.iter().max().unwrap_or(&0));
    let (min_lon, max_lon) = (*node_lon.iter().min().unwrap_or(&0), *node_lon.iter().max().unwrap_or(&0));
    let all_lat = node_lat.iter().chain(&geom_lat);
    let min_lat = all_lat.clone().copied().min().unwrap_or(min_lat);
    let max_lat = all_lat.copied().max().unwrap_or(max_lat);
    let all_lon = node_lon.iter().chain(&geom_lon);
    let min_lon = all_lon.clone().copied().min().unwrap_or(min_lon);
    let max_lon = all_lon.copied().max().unwrap_or(max_lon);
    let grid = GridSpec {
        min_lat,
        min_lon,
        cell: CELL,
        nx: ((max_lon as i64 - min_lon as i64) / CELL as i64 + 1) as u32,
        ny: ((max_lat as i64 - min_lat as i64) / CELL as i64 + 1) as u32,
    };
    let mut cell_edge: Vec<(u32, u32)> = Vec::new();
    for e in 0..m {
        if e_info[e].island {
            continue;
        }
        let mut pts = vec![(node_lat[e_from[e] as usize], node_lon[e_from[e] as usize])];
        for k in geom_first[e] as usize..geom_first[e + 1] as usize {
            pts.push((geom_lat[k], geom_lon[k]));
        }
        pts.push((node_lat[e_to[e] as usize], node_lon[e_to[e] as usize]));
        for s in pts.windows(2) {
            let cy0 = (s[0].0.min(s[1].0) - min_lat) / CELL;
            let cy1 = (s[0].0.max(s[1].0) - min_lat) / CELL;
            let cx0 = (s[0].1.min(s[1].1) - min_lon) / CELL;
            let cx1 = (s[0].1.max(s[1].1) - min_lon) / CELL;
            for cy in cy0..=cy1 {
                for cx in cx0..=cx1 {
                    cell_edge.push((cy as u32 * grid.nx + cx as u32, e as u32));
                }
            }
        }
    }
    cell_edge.sort_unstable();
    cell_edge.dedup();
    let cells = (grid.nx * grid.ny) as usize;
    let mut grid_first = vec![0u32; cells + 1];
    for &(c, _) in &cell_edge {
        grid_first[c as usize + 1] += 1;
    }
    for c in 0..cells {
        grid_first[c + 1] += grid_first[c];
    }
    let grid_edge: Vec<u32> = cell_edge.iter().map(|&(_, e)| e).collect();

    // ---- postcodes: sorted by postcode, the town with the most addresses first
    let mut post: Vec<((String, String), (i64, i64, i64))> = post.into_iter().collect();
    post.sort_by(|a, b| a.0 .0.cmp(&b.0 .0).then(b.1 .0.cmp(&a.1 .0)).then(a.0 .1.cmp(&b.0 .1)));
    // a town with one or two addresses beside a bigger one is mostly a slip ("Pollnstr." as `addr:city`)
    let firsts: Vec<bool> = (0..post.len()).map(|i| i == 0 || post[i - 1].0 .0 != post[i].0 .0).collect();
    let mut keep = firsts.iter();
    post.retain(|p| *keep.next().unwrap() || p.1 .0 >= 3);
    let post_code: Vec<u32> = post.iter().map(|((c, _), _)| names.get(c)).collect();
    let post_town: Vec<u32> = post.iter().map(|((_, t), _)| names.get(t)).collect();
    let post_lat: Vec<i32> = post.iter().map(|(_, (n, la, _))| (la / n) as i32).collect();
    let post_lon: Vec<i32> = post.iter().map(|(_, (n, _, lo))| (lo / n) as i32).collect();

    // ---- names
    let mut name_off = vec![0u32];
    let mut name_bytes = Vec::new();
    for s in &names.list {
        name_bytes.extend_from_slice(s.as_bytes());
        name_off.push(name_bytes.len() as u32);
    }

    let mut s = Sections::new();
    s.set_i32(S_NODE_LAT, &node_lat);
    s.set_i32(S_NODE_LON, &node_lon);
    s.set_u32(S_FIRST_OUT, &first_out);
    s.set_u32(S_OUT, &out_d);
    s.set_u32(S_EDGE_FROM, &e_from);
    s.set_u32(S_EDGE_TO, &e_to);
    s.set_u32(S_EDGE_LEN, &e_len);
    s.set_u32(S_EDGE_INFO, &e_info.iter().map(|i| i.pack()).collect::<Vec<_>>());
    s.set_u32(S_EDGE_NAME, &e_name);
    s.set_u32(S_EDGE_LIMIT, &e_limit);
    s.set_u32(S_EDGE_REF, &e_ref);
    s.set_u32(S_GEOM_FIRST, &geom_first);
    s.set_i32(S_GEOM_LAT, &geom_lat);
    s.set_i32(S_GEOM_LON, &geom_lon);
    s.set_u32(S_NAME_OFF, &name_off);
    s.set_bytes(S_NAME_BYTES, name_bytes);
    s.set_u32(S_RESTR_FROM, &pairs.iter().map(|p| p.0).collect::<Vec<_>>());
    s.set_u32(S_RESTR_TO, &pairs.iter().map(|p| p.1).collect::<Vec<_>>());
    s.set_u32(S_GRID_FIRST, &grid_first);
    s.set_u32(S_GRID_EDGE, &grid_edge);
    s.set_u32(S_CTRL_DEDGE, &ctrl.iter().map(|c| c.0).collect::<Vec<_>>());
    s.set_u32(S_CTRL_KIND, &ctrl.iter().map(|c| c.1 as u32).collect::<Vec<_>>());
    s.set_u32(S_LANE_DEDGE, &e_lanes.iter().map(|c| c.0).collect::<Vec<_>>());
    s.set_u32(S_LANE_PAT, &e_lanes.iter().map(|c| c.1).collect::<Vec<_>>());
    s.set_u32(S_LANE_FIRST, &pats.first);
    s.set_u32(S_LANE_MASK, &pats.masks);
    s.set_u32(S_POST_CODE, &post_code);
    s.set_u32(S_POST_TOWN, &post_town);
    s.set_i32(S_POST_LAT, &post_lat);
    s.set_i32(S_POST_LON, &post_lon);
    s.set_u32(S_JUNC_NODE, &junc.iter().map(|j| j.0).collect::<Vec<_>>());
    s.set_u32(S_JUNC_REF, &junc.iter().map(|j| j.1).collect::<Vec<_>>());
    s.set_u32(S_JUNC_NAME, &junc.iter().map(|j| j.2).collect::<Vec<_>>());
    s.set_u32(S_SIGN_DEDGE, &e_signs.iter().map(|x| x.0).collect::<Vec<_>>());
    for (k, sec) in [S_SIGN_DEST, S_SIGN_REF, S_SIGN_SYMBOL, S_SIGN_JREF, S_SIGN_LANES, S_SIGN_REF_LANES].into_iter().enumerate() {
        s.set_u32(sec, &e_signs.iter().map(|x| signs[x.1 as usize][k]).collect::<Vec<_>>());
    }
    s.write(out, grid)?;
    log(&format!("wrote {} ({:.1?})", out.display(), t0.elapsed()));

    Ok(BuildStats {
        ways: ways.len(),
        nodes: n,
        edges: m,
        island_edges,
        restrictions: restrictions.len(),
        restrictions_used: used,
        controls: ctrl.len(),
        lane_dedges: e_lanes.iter().filter(|l| l.1 & NO_ARROWS == 0).count(),
        lane_patterns: pats.first.len() - 1,
        postcodes: post.len(),
        junctions: junc.len(),
        sign_dedges: e_signs.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maxspeed() {
        assert_eq!(parse_maxspeed("50"), Some(50.0));
        assert_eq!(parse_maxspeed("DE:urban"), Some(50.0));
        assert_eq!(parse_maxspeed("DE:zone30"), Some(30.0));
        assert_eq!(parse_maxspeed("DE:zone:30"), Some(30.0));
        assert!(parse_maxspeed("variable").is_none());
        assert_eq!(posted_limit("DE:urban"), Some(50));
        assert_eq!(posted_limit("none"), Some(LIMIT_NONE));
        assert_eq!(posted_limit("signals"), None);
        assert_eq!(posted_limit("80"), Some(80));
    }

    #[test]
    fn oneway_and_access() {
        let t = HashMap::from([("highway", "residential"), ("oneway", "yes")]);
        let a = way_attr(&t).unwrap();
        assert!(a.speed_fwd > 0 && a.speed_bwd == 0);
        let t = HashMap::from([("highway", "primary"), ("junction", "roundabout")]);
        let a = way_attr(&t).unwrap();
        assert!(a.roundabout && a.speed_bwd == 0);
        let t = HashMap::from([("highway", "service"), ("access", "private")]);
        assert!(way_attr(&t).is_none());
        let t = HashMap::from([("highway", "service"), ("access", "no"), ("motor_vehicle", "yes")]);
        assert!(way_attr(&t).is_some());
        let t = HashMap::from([("highway", "footway")]);
        assert!(way_attr(&t).is_none());
        let t = HashMap::from([("highway", "track")]);
        let a = way_attr(&t).unwrap();
        assert!(a.driveway && a.track);
        let t = HashMap::from([("highway", "service"), ("access", "destination"), ("oneway", "yes")]);
        assert!(way_attr(&t).unwrap().destination);
        let t = HashMap::from([("highway", "service"), ("service", "parking_aisle")]);
        assert!(way_attr(&t).unwrap().destination);
        let t = HashMap::from([("highway", "service"), ("access", "customers"), ("motor_vehicle", "yes")]);
        assert!(!way_attr(&t).unwrap().destination);
        // Anlieger roads lead to whole quarters; only service roads are kept to their own destinations
        let t = HashMap::from([("highway", "residential"), ("access", "destination")]);
        assert!(!way_attr(&t).unwrap().destination);
        let t = HashMap::from([("highway", "service"), ("service", "alley")]);
        assert!(!way_attr(&t).unwrap().destination);
        let t = HashMap::from([("highway", "track"), ("motor_vehicle", "agricultural")]);
        assert!(way_attr(&t).is_none());
    }

    #[test]
    fn turn_lanes_from_the_wiki() {
        use lane::*;
        let l = |tags: &[(&str, &str)], fwd, oneway| way_lanes(&tags.iter().copied().collect(), fwd, oneway);
        // Key:turn examples
        assert_eq!(l(&[("turn:lanes", "left|through|right")], true, true), Some((vec![LEFT, THROUGH, RIGHT], true)));
        let two_way = [("turn:lanes:forward", "left|through;right"), ("turn:lanes:backward", "through|through;right")];
        assert_eq!(l(&two_way, true, false), Some((vec![LEFT, THROUGH | RIGHT], true)));
        assert_eq!(l(&two_way, false, false), Some((vec![THROUGH, THROUGH | RIGHT], true)));
        assert_eq!(l(&[("turn:lanes", "none|none|through;slight_right")], true, true), Some((vec![0, 0, THROUGH | SLIGHT_RIGHT], true)));
        assert_eq!(l(&[("turn:lanes", "||right")], true, true), Some((vec![0, 0, RIGHT], true)));
        assert_eq!(l(&[("turn:lanes", "none|none|none|merge_to_left")], true, true), Some((vec![0, 0, 0, MERGE_TO_LEFT], true)));
        assert_eq!(l(&[("turn:lanes", "slight_left|slight_left;slide_right|slight_right")], true, true),
            Some((vec![SLIGHT_LEFT, SLIGHT_LEFT, SLIGHT_RIGHT], true)));
        // a two-way road's plain turn:lanes says nothing about which direction
        assert_eq!(l(&[("turn:lanes", "left|through")], true, false), None);
        // oneway=-1: the plain key belongs to the one driving direction
        assert_eq!(l(&[("turn:lanes", "left|through")], false, true), Some((vec![LEFT, THROUGH], true)));
        // a bus lane is a lane, but not for cars
        assert_eq!(l(&[("turn:lanes", "left|through|through"), ("psv:lanes", "||designated")], true, true),
            Some((vec![LEFT, THROUGH, THROUGH | NO_CAR], true)));
        assert_eq!(l(&[("turn:lanes", "left|through"), ("bus:lanes", "|designated"), ("motor_vehicle:lanes", "|yes")], true, true),
            Some((vec![LEFT, THROUGH], true)));
        // counts only
        assert_eq!(l(&[("lanes", "3")], true, true), Some((vec![0, 0, 0], false)));
        assert_eq!(l(&[("lanes", "4")], true, false), Some((vec![0, 0], false)));
        assert_eq!(l(&[("lanes", "3")], true, false), None);
        assert_eq!(l(&[("lanes", "3"), ("lanes:forward", "2")], true, false), Some((vec![0, 0], false)));
        assert_eq!(l(&[("lanes", "1")], true, true), None);
    }

    #[test]
    fn signpost_tags_per_direction() {
        let mut names = Names::new();
        let mut sign = |tags: &[(&str, &str)], fwd, oneway| {
            way_sign(&tags.iter().copied().collect(), fwd, oneway, &mut names).map(|v| v.map(|i| names.list[i as usize].clone()))
        };
        let ramp = [("destination", "Lindau"), ("destination:ref", "A 96"), ("destination:symbol", "motorway")];
        assert_eq!(sign(&ramp, true, true).unwrap()[..3], ["Lindau", "A 96", "motorway"]);
        // a two-way road: the plain key is for the way's direction, :backward for the other one
        let two_way = [("destination", "Starnberg"), ("destination:backward", "München")];
        assert_eq!(sign(&two_way, true, false).unwrap()[0], "Starnberg");
        assert_eq!(sign(&two_way, false, false).unwrap()[0], "München");
        assert_eq!(sign(&[("destination", "Starnberg")], false, false), None);
        let approach = [("destination:lanes", "Lindau|Lindau|Nürnberg"), ("destination:ref:lanes", "A 96|A 96|A 99")];
        assert_eq!(sign(&approach, true, true).unwrap()[4..], ["Lindau|Lindau|Nürnberg", "A 96|A 96|A 99"]);
        assert_eq!(sign(&[("junction:ref", "35")], true, true).unwrap()[3], "35");
        assert_eq!(sign(&[("ref", "A 96")], true, true), None);
    }

    #[test]
    fn one_way_pocket_is_its_own_component() {
        // 0 <-> 1 <-> 2, and 2 -> 3 -> 4 -> 3: the pocket {3, 4} can be entered but not left
        let (c, size) = scc(5, &[(0, 1), (1, 0), (1, 2), (2, 1), (2, 3), (3, 4), (4, 3)]);
        assert_eq!(c[0], c[2]);
        assert_eq!(c[3], c[4]);
        assert_ne!(c[2], c[3]);
        assert_eq!(size[c[0] as usize], 3);
    }
}
