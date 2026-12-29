//! Turns a path of directed edges into geometry and turn-by-turn instructions (German and English).

use crate::format::{class, Graph};
use crate::geo::{bearing, dist, turn_angle, P};
use crate::route::{Path, Side};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    De,
    En,
}

impl std::str::FromStr for Lang {
    type Err = String;
    fn from_str(s: &str) -> Result<Lang, String> {
        match s {
            "de" => Ok(Lang::De),
            "en" => Ok(Lang::En),
            _ => Err(format!("language must be de or en, not {s:?}")),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Depart,
    Turn,
    Continue,
    Fork,
    OffRamp,
    Merge,
    Roundabout,
    Uturn,
    Arrive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Modifier {
    Straight,
    SlightRight,
    Right,
    SharpRight,
    SlightLeft,
    Left,
    SharpLeft,
    Uturn,
}

fn modifier(angle: f64) -> Modifier {
    let a = angle.abs();
    let right = angle > 0.0;
    match a {
        x if x < 15.0 => Modifier::Straight,
        x if x < 55.0 => if right { Modifier::SlightRight } else { Modifier::SlightLeft },
        x if x < 130.0 => if right { Modifier::Right } else { Modifier::Left },
        x if x < 170.0 => if right { Modifier::SharpRight } else { Modifier::SharpLeft },
        _ => Modifier::Uturn,
    }
}

/// The modifier of a keep step (a fork, a motorway exit): the side the way taken leaves on relative to the other ways
/// nearly straight on (`near`, their turn angles), not its own bend, which at a motorway fork is often below that of
/// straight on (A 92 at Dreieck München-Flughafen). Between other ways the side of the one going straightest on.
fn keep_modifier(angle: f64, near: &[f64]) -> Modifier {
    let right = if near.is_empty() {
        angle >= 0.0
    } else if near.iter().all(|&x| x < angle) {
        true
    } else if near.iter().all(|&x| x > angle) {
        false
    } else {
        // between other ways: the side of the one going straightest on
        let straight = near.iter().copied().min_by(|x, y| x.abs().total_cmp(&y.abs())).unwrap();
        angle > straight
    };
    if right { Modifier::SlightRight } else { Modifier::SlightLeft }
}

#[derive(Clone, Debug, Serialize)]
pub struct Step {
    pub kind: Kind,
    pub modifier: Option<Modifier>,
    /// Street name (or road number) you are on after this step.
    pub road: String,
    /// Roundabout exit number.
    pub exit: Option<u32>,
    pub location: P,
    /// Metres from the start of the route to this step.
    pub at_m: f64,
    /// Metres driven after this step until the next one.
    pub distance_m: f64,
    pub bearing_before: f64,
    pub bearing_after: f64,
    pub text: String,
    /// German phrase to speak, lower case, without timing ("links abbiegen auf die Plinganserstraße, B elf"); the
    /// app puts "In 300 Metern" or "Jetzt" in front. Empty for the arrival. See [`crate::speech`].
    pub say: String,
    /// The same without the road, for "Danach …" ("links abbiegen").
    pub say_short: String,
    /// Lanes on the approach, left to right, with the ones to take; only where the map has lane arrows. See
    /// [`crate::lanes`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lanes: Option<Vec<crate::lanes::Lane>>,
    /// The lane advice to speak with the announcement before the manoeuvre ("die linke Spur benutzen", "beide
    /// Spuren"); empty without one.
    pub say_lanes: String,
    /// Motorway exit number ("26"): the junction node's `ref`, else the ramp's `junction:ref`. On exits, and on
    /// keep steps at a motorway interchange (Dreieck, Kreuz). See [`signposts`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_ref: Option<String>,
    /// The junction's name ("Landsberg-Ost", "Dreieck München-Süd-West"), with [`Step::exit_ref`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub junction: Option<String>,
    /// The signposted destinations of the way taken ("Lindau", "Memmingen"), from `destination` (or the approach's
    /// `destination:lanes`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub destinations: Vec<String>,
    /// The signposted road numbers ("A 99"), from `destination:ref`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub destination_refs: Vec<String>,
    /// `destination:symbol` ("airport", "centre"), one per destination ("" for none) when mapped.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub destination_symbols: Vec<String>,
    /// The destinations as the app shows them: [`Step::destinations`] without those repeating the junction's or the
    /// road's name ([`shown_destinations`]), with their symbols.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub signs: Vec<Signed>,
    /// Number of lanes on the approach when the map knows it (0: not mapped), and whether they have arrows.
    #[serde(skip)]
    pub approach_lanes: u8,
    #[serde(skip)]
    pub approach_arrows: bool,
    /// Speed after the manoeuvre (m/s), for the look-ahead.
    #[serde(skip)]
    pub lane_speed: f64,
    /// Road of the step before, the one the driver was told about last: tells "stay on the A 96" from "onto the A 96".
    #[serde(skip)]
    pub from_road: String,
    /// No decision here: the road bends (keeping its name, or only changing it when going nearly straight) and every
    /// other way leaves much more sharply.
    #[serde(skip)]
    pub bend: bool,
    /// A U-turn at the end of a dead end.
    #[serde(skip)]
    pub dead_end: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Route {
    pub distance_m: f64,
    pub duration_s: f64,
    pub geometry: Vec<P>,
    pub steps: Vec<Step>,
    pub arrive_side: Option<Side>,
    pub requested_side: Side,
    pub side_satisfied: bool,
    /// Whether the given target street was found near the destination (`None`: no street given).
    pub target_street_found: Option<bool>,
    /// Posted speed limits along the route, `[from_m, kmh]`: the limit from `from_m` metres on until the next entry.
    /// 0 = not mapped, 255 ([`crate::format::LIMIT_NONE`]) = no limit. Starts at 0; neighbours differ.
    pub limits: Vec<(f64, u8)>,
    /// The street driven on along the route, `[from_m, name]`: the street's name (its ref, "A 9", when it has no
    /// name; "→ A 9" on an unnamed ramp, as in [`Step::road`]) from `from_m` metres on until the next entry; "" =
    /// unnamed. Name changes are no steps (dropped as no manoeuvre), so this is the list to show the street from.
    /// Unnamed pieces shorter than [`UNNAMED_GAP_M`] keep the name before them. Starts at 0; neighbours differ.
    pub names: Vec<(f64, String)>,
    /// Seconds of `duration_s` lost in live traffic (jams on the route, [`crate::Options::traffic`]).
    pub traffic_s: f64,
}

/// Two decisions closer than this are one manoeuvre for the driver (crossing the gap of a dual carriageway).
const MERGE_STEPS_M: f64 = 35.0;

/// A turn where every other way leaves at least this much more sharply is a bend of the road, unless it is a turn
/// onto another street (see `Step::bend`).
const BEND_MARGIN_DEG: f64 = 45.0;

/// Joins steps that follow each other within `MERGE_STEPS_M`: "straight on into the 20 m gap between the
/// carriageways, then left" is one left turn, judged by the total angle from before the first to after the second.
/// When the total is nearly straight and the street stays the same, the second step is only a bend and is dropped.
/// Two different streets with a nearly straight total (right, then at once left) stay two steps.
fn merge_close_steps(steps: &mut Vec<Step>) {
    let joinable = |k: Kind| matches!(k, Kind::Turn | Kind::Continue | Kind::Fork);
    let mut i = 1; // steps[0] is the departure
    while i + 1 < steps.len() {
        let (a, b) = (&steps[i], &steps[i + 1]);
        if !joinable(a.kind) || !joinable(b.kind) || b.at_m - a.at_m > MERGE_STEPS_M {
            i += 1;
            continue;
        }
        let total = turn_angle(a.bearing_before, b.bearing_after);
        if total.abs() >= 35.0 {
            let m = modifier(total);
            let (road, ba) = (b.road.clone(), b.bearing_after);
            let s = &mut steps[i];
            s.kind = Kind::Turn;
            s.modifier = Some(m);
            s.road = road;
            s.bearing_after = ba;
            s.bend = false; // a turn in total, even when the first part was only a bend
            steps.remove(i + 1);
        } else if a.road == b.road {
            steps.remove(i + 1);
        } else {
            i += 1;
        }
    }
}

/// Drops steps that are no manoeuvre, so the previous step runs on until the next one (its distance adds up):
/// a name change straight on (OSRM's "new name") and a bend of the road at a junction (`Step::bend`; e.g.
/// right onto Lindenstraße, which bends at the next junction). Each later step still carries its own road.
fn drop_non_manoeuvres(steps: &mut Vec<Step>) {
    steps.retain(|s| !s.bend && !(s.kind == Kind::Continue && s.modifier == Some(Modifier::Straight)));
}

/// Ramps followed from a motorway at most this far to find the road they lead to.
const RAMP_M: f64 = 3000.0;

/// Whether ramp `d` leads onto a motorway other than `own_ref` (an interchange, not an exit): its ramps are followed,
/// every branch, up to [`RAMP_M`].
fn to_other_motorway(g: &Graph, d: u32, own_ref: &str) -> bool {
    let mut todo = vec![(d, 0.0)];
    let mut seen = std::collections::HashSet::new();
    while let Some((d, m)) = todo.pop() {
        let i = g.info(d >> 1);
        if !i.link {
            if i.class == class::MOTORWAY && g.edge_ref(d >> 1) != own_ref {
                return true;
            }
            continue;
        }
        let m = m + g.edge_len_m(d >> 1);
        if m > RAMP_M || !seen.insert(d) {
            continue;
        }
        todo.extend(g.out(g.d_head(d)).iter().filter(|&&o| o != d ^ 1).map(|&o| (o, m)));
    }
    false
}

/// Signposts are looked for along the route this far from a junction, while no other way leaves (a ramp mapped in
/// pieces, its tags on a later one), and back from it for the approach's `destination:lanes`.
const SIGN_M: f64 = 500.0;

/// Whether a junction's name is a motorway interchange ("Dreieck München-Süd-West", "Kreuz München-West",
/// "Autobahndreieck …"): there one keeps to a motorway, no exit is taken.
pub(crate) fn interchange(name: &str) -> bool {
    let first = name.split(' ').next().unwrap_or("");
    matches!(first, "Dreieck" | "Kreuz" | "Autobahndreieck" | "Autobahnkreuz" | "AD" | "AK")
}

/// The edges of `path` from index `j` on (forward) or back (`!forward`), while no other way joins or leaves, up to
/// [`SIGN_M`].
fn along(g: &Graph, path: &[u32], j: usize, forward: bool) -> Vec<u32> {
    let mut v = vec![path[j]];
    let mut m = g.edge_len_m(path[j] >> 1);
    let mut k = j;
    while m < SIGN_M {
        let (next, node) = if forward {
            if k + 1 >= path.len() { break }
            (k + 1, g.d_head(path[k]))
        } else {
            if k == 0 { break }
            (k - 1, g.d_tail(path[k]))
        };
        let (a, b) = if forward { (path[k], path[next]) } else { (path[next], path[k]) };
        if g.out(node).iter().any(|&o| o != b && o != a ^ 1) {
            break;
        }
        k = next;
        v.push(path[k]);
        m += g.edge_len_m(path[k] >> 1);
    }
    v
}

/// One of the junctions of a node tagged with several (`ref` and `name` lists): the interchange when `interchange_wanted`,
/// else the first other one.
fn pick_junction(r: &str, name: &str, interchange_wanted: bool) -> (String, String) {
    let (rs, ns): (Vec<&str>, Vec<&str>) = (r.split(';').map(str::trim).collect(), name.split(';').map(str::trim).collect());
    let k = if rs.len() == ns.len() { ns.iter().position(|n| interchange(n) == interchange_wanted).unwrap_or(0) } else { 0 };
    (rs.get(k).or(rs.first()).unwrap_or(&"").to_string(), ns.get(k).or(ns.first()).unwrap_or(&"").to_string())
}

/// Words that only say what kind of place a junction or destination is ("Rasthof Holledau", "Kreuz München-West"),
/// not where it is: left out when comparing names.
const PLACE_KINDS: [&str; 13] = [
    "rasthof", "raststätte", "rastanlage", "autohof", "parkplatz", "anschlussstelle", "as", "kreuz", "dreieck", "ak", "ad",
    "autobahnkreuz", "autobahndreieck",
];

/// The words of a sign's name for comparing: lower case, split at spaces, hyphens and slashes, without
/// [`PLACE_KINDS`] and without a town's "am Lech"-style suffix ("Landsberg am Lech-Ost" → landsberg, ost;
/// "Pfaffenhofen a.d. Ilm" → pfaffenhofen).
fn sign_words(s: &str) -> Vec<String> {
    let lower = s.to_lowercase();
    let w: Vec<&str> = lower.split([' ', '-', '/', ',', '(', ')']).filter(|w| !w.is_empty()).collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < w.len() {
        if PLACE_KINDS.contains(&w[i]) {
            i += 1;
        } else if !out.is_empty() && matches!(w[i], "am" | "an" | "a." | "a.d." | "im" | "in" | "i." | "i.d." | "ob" | "bei" | "b.") {
            // the preposition, an article, then the river or region
            i += 1;
            while i < w.len() && matches!(w[i], "der" | "dem" | "den" | "d.") {
                i += 1;
            }
            i += 1;
        } else {
            out.push(w[i].to_string());
            i += 1;
        }
    }
    out
}

/// Whether destination `dest` only repeats the name `other` (a junction's, a road's): every word of `other` is in
/// `dest` ("Landsberg am Lech-Ost" at the exit Landsberg-Ost), or with `both` also every word of `dest` in `other`
/// ("Holledau" at the Rasthof Holledau, "Freising" at the exit Freising-Mitte). Words as in [`sign_words`].
pub(crate) fn repeats(dest: &str, other: &str, both: bool) -> bool {
    let (d, o) = (sign_words(dest), sign_words(other));
    let within = |a: &[String], b: &[String]| !a.is_empty() && a.iter().all(|w| b.contains(w));
    within(&o, &d) || (both && within(&d, &o))
}

/// The destinations to put into words and on the screen, with their index in [`Step::destinations`]: without those
/// that only repeat the road's own name ("Richtung Ungererstraße (St 2350)" needs no ", Ungererstraße") or the name
/// of the exit taken ("Ausfahrt 26 Landsberg-Ost", not "… Richtung Landsberg am Lech-Ost"). An interchange's name
/// is repeated only by a destination naming the interchange itself ("Kreuz München-West"): "Starnberg" at the
/// Dreieck Starnberg is where the motorway goes. At a junction the words leave out (a fork onto an exit ramp of a
/// trunk road) only a destination containing its whole name is left out: the card shows that name ("Dachau-Süd").
pub(crate) fn shown_destinations(st: &Step) -> impl Iterator<Item = (usize, &String)> {
    let junction = st.junction.as_deref().unwrap_or("");
    let at_interchange = interchange(junction);
    let exit = st.kind == Kind::OffRamp && !at_interchange;
    let road = st.road.strip_prefix(TOWARD).unwrap_or(&st.road);
    let name = road.rsplit_once(" (").map_or(road, |x| x.0);
    st.destinations.iter().enumerate().filter(move |(_, d)| {
        let names_interchange = d.split([' ', '-']).next().is_some_and(|w| PLACE_KINDS.contains(&w.to_lowercase().as_str()));
        let of_junction = match () {
            _ if exit => repeats(d, junction, true),
            _ if at_interchange => names_interchange && repeats(d, junction, false),
            _ => repeats(d, junction, false),
        };
        !of_junction && !repeats(d, name, true)
    })
}

/// A destination as the app shows it: its name and the symbol of the sign (`destination:symbol`, "airport"; the
/// first of a comma list).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Signed {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbol: Option<String>,
}

/// The destinations and their symbols from a way's `destination` and `destination:symbol` (both `;` lists, one
/// symbol per destination, "none" or empty for none). Symbols are kept only when the two lists have the same length;
/// they come back aligned with the destinations, "" for none.
fn destinations_with_symbols(dest: &str, symbol: &str) -> (Vec<String>, Vec<String>) {
    let ds: Vec<&str> = dest.split(';').map(str::trim).collect();
    let ss: Vec<&str> = symbol.split(';').map(str::trim).collect();
    let aligned = !symbol.is_empty() && ss.len() == ds.len();
    let (mut d, mut s) = (Vec::new(), Vec::new());
    for (k, x) in ds.iter().enumerate() {
        if x.is_empty() || *x == "none" {
            continue;
        }
        d.push(x.to_string());
        s.push(if aligned && ss[k] != "none" { ss[k].to_string() } else { String::new() });
    }
    if s.iter().all(String::is_empty) {
        s.clear();
    }
    (d, s)
}

fn list(s: &str) -> Vec<String> {
    s.split(';').map(str::trim).filter(|x| !x.is_empty() && *x != "none").map(String::from).collect()
}

/// "A99" → "A 99", as the refs are written elsewhere.
fn spaced_ref(r: &str) -> String {
    match r.find(|c: char| c.is_ascii_digit()) {
        Some(i) if i > 0 && !r[..i].ends_with(' ') && r[..i].chars().all(|c| c.is_alphabetic()) => format!("{} {}", &r[..i], &r[i..]),
        _ => r.to_string(),
    }
}

/// Fills the signpost fields of the steps (exit number, junction name, destinations; [`Step::exit_ref`] and
/// following) from the map's `motorway_junction` nodes and the ways' `destination*` tags: on exits, on forks and keep
/// steps onto or along motorways and trunk roads, on turns onto a ramp and on the merge at its end. The tags of the
/// way taken are used; without them the approach's `destination:lanes` for the lanes the step takes (its
/// recommended lanes, else the lanes on its side).
fn signposts(g: &Graph, path: &[u32], cum: &[f64], steps: &mut [Step]) {
    for s in steps.iter_mut() {
        let i = cum.partition_point(|&c| c < s.at_m - 0.01);
        if i + 1 >= path.len() || (cum[i] - s.at_m).abs() > 0.01 {
            continue;
        }
        let (a, b) = (path[i], path[i + 1]);
        let (ia, ib) = (g.info(a >> 1), g.info(b >> 1));
        let main = ib.link || ib.class <= class::TRUNK;
        let wanted = match s.kind {
            Kind::OffRamp => true,
            Kind::Fork => main,
            Kind::Turn | Kind::Continue => ib.link,
            // the end of an entry ramp ("Auffahren auf A 96 Richtung Lindau"), not of one from another motorway or
            // trunk road: its signs were for the exit
            Kind::Merge => ia.link && path[..=i].iter().rev().find(|&&d| !g.info(d >> 1).link).is_some_and(|&d| g.info(d >> 1).class > class::TRUNK),
            _ => false,
        };
        if !wanted {
            continue;
        }
        // on a merge the ramp's signs, nearest first
        let edges = if s.kind == Kind::Merge { along(g, path, i, false) } else { along(g, path, i + 1, true) };
        let signs: Vec<_> = edges.iter().filter_map(|&d| g.sign(d)).collect();
        let sign = signs.iter().find(|x| !x.destination.is_empty()).or(signs.iter().find(|x| !x.dest_ref.is_empty()));
        if let Some(x) = sign {
            (s.destinations, s.destination_symbols) = destinations_with_symbols(x.destination, x.symbol);
            s.destination_refs = list(x.dest_ref).iter().map(|r| spaced_ref(r)).collect();
        } else if matches!(s.kind, Kind::Fork | Kind::OffRamp) {
            // the approach's signs per lane: those over the lanes the step takes
            let back = along(g, path, i, false);
            if let Some(x) = back.iter().filter_map(|&d| g.sign(d)).find(|x| !x.lanes.is_empty()) {
                let per: Vec<&str> = x.lanes.split('|').collect();
                let refs: Vec<&str> = x.ref_lanes.split('|').collect();
                let pick = |ok: &[bool]| -> Option<usize> {
                    let idx: Vec<usize> = (0..per.len()).filter(|&k| ok[k]).collect();
                    let first = *idx.first()?;
                    idx.iter().all(|&k| per[k] == per[first]).then_some(first)
                };
                let by_lanes = s.lanes.as_ref().filter(|l| l.len() == per.len()).and_then(|l| pick(&l.iter().map(|x| x.ok).collect::<Vec<_>>()));
                let left = matches!(s.modifier, Some(Modifier::SlightLeft | Modifier::Left | Modifier::SharpLeft));
                let k = by_lanes.unwrap_or(if left { 0 } else { per.len() - 1 });
                s.destinations = list(per[k]);
                if refs.len() == per.len() {
                    s.destination_refs = list(refs[k]).iter().map(|r| spaced_ref(r)).collect();
                }
            }
        }
        // the exit number: of the junction node, else the ramp's junction:ref; on a keep step only at an
        // interchange (driving past an exit takes no exit)
        if matches!(s.kind, Kind::OffRamp | Kind::Fork) && !ia.link {
            // a node can be two junctions at once ("7;8", "München-Lochhausen;Kreuz München-West"): an exit to a town
            // is the town's, a keep step or a ramp onto another motorway the interchange's
            let to_motorway = s.kind == Kind::Fork || s.destination_refs.iter().any(|r| r.starts_with("A "));
            let (mut r, mut name) = g.junction(g.d_head(a)).map(|(r, n)| pick_junction(r, n, to_motorway)).unwrap_or_default();
            if r.is_empty() && ib.link {
                r = edges.iter().filter_map(|&d| g.sign(d)).map(|x| x.junction_ref).find(|x| !x.is_empty()).unwrap_or("").to_string();
            }
            if s.kind == Kind::Fork && !ib.link && !interchange(&name) {
                (r, name) = (String::new(), String::new());
            }
            s.exit_ref = (!r.is_empty()).then_some(r);
            s.junction = (!name.is_empty()).then_some(name);
        }
    }
    // a merge whose ramp has no destination near its end: the one of the turn onto that ramp
    for k in 1..steps.len() {
        let (head, tail) = steps.split_at_mut(k);
        let (p, s) = (&head[k - 1], &mut tail[0]);
        let entry = matches!(p.kind, Kind::Turn | Kind::Continue | Kind::Fork) && p.road.starts_with(TOWARD) && p.junction.is_none();
        if s.kind == Kind::Merge && s.destinations.is_empty() && entry && !p.destinations.is_empty() {
            s.destinations = p.destinations.clone();
            s.destination_refs = p.destination_refs.clone();
            s.destination_symbols = p.destination_symbols.clone();
        }
    }
}

fn road_label(g: &Graph, d: u32) -> String {
    let e = d >> 1;
    let (name, r) = (g.edge_name(e), g.edge_ref(e));
    match (name.is_empty(), r.is_empty()) {
        (false, false) => format!("{name} ({r})"),
        (false, true) => name.to_string(),
        (true, false) => r.to_string(),
        (true, true) => String::new(),
    }
}

/// Points of directed edge `d` in driving order, cut to the start and/or end snap when given.
fn piece(g: &Graph, d: u32, from: Option<(usize, P)>, to: Option<(usize, P)>) -> Vec<P> {
    let pts = g.edge_points(d >> 1);
    let n = pts.len();
    // segment index in driving order
    let seg = |s: usize| if d & 1 == 0 { s } else { n - 2 - s };
    let drive: Vec<P> = if d & 1 == 0 { pts } else { pts.into_iter().rev().collect() };
    let (lo, first) = match from {
        Some((s, p)) => (seg(s) + 1, Some(p)),
        None => (0, None),
    };
    let (hi, last) = match to {
        Some((s, p)) => (seg(s) + 1, Some(p)),
        None => (n, None),
    };
    let mut v = Vec::new();
    v.extend(first);
    if lo < hi {
        v.extend_from_slice(&drive[lo..hi]);
    }
    v.extend(last);
    v
}

/// Marks a road label as "leading to" rather than "on".
pub(crate) const TOWARD: &str = "\u{2192} ";

/// Label for driving into path index `i`: its own name, or for an unnamed ramp the road it leads to.
fn label_at(g: &Graph, path: &[u32], i: usize) -> String {
    let own = road_label(g, path[i]);
    if !own.is_empty() || !g.info(path[i] >> 1).link {
        return own;
    }
    for &d in &path[i + 1..] {
        if !g.info(d >> 1).link {
            let l = road_label(g, d);
            return if l.is_empty() { l } else { format!("{TOWARD}{l}") };
        }
    }
    String::new()
}

fn compass(b: f64, lang: Lang) -> &'static str {
    let i = (((b + 22.5) % 360.0) / 45.0) as usize;
    match lang {
        Lang::De => ["Norden", "Nordosten", "Osten", "Südosten", "Süden", "Südwesten", "Westen", "Nordwesten"][i],
        Lang::En => ["north", "northeast", "east", "southeast", "south", "southwest", "west", "northwest"][i],
    }
}

/// The written instruction for a step; `side` is the destination side for the arrival.
fn text(st: &Step, side: Option<Side>, lang: Lang) -> String {
    use Modifier::*;
    let (kind, m, road) = (st.kind, st.modifier, st.road.as_str());
    let stays = matches!(kind, Kind::Turn | Kind::Fork) && crate::speech::stays_on(&st.from_road, road);
    let uturn = m == Some(Uturn);
    // a ramp has no name of its own: it is described by the road it leads to ("Richtung A 96")
    let toward = road.strip_prefix(TOWARD);
    // signposted destinations (up to three) and road numbers: "auf A 96 Richtung Lindau"
    let dests = shown_destinations(st).take(3).map(|x| x.1.as_str()).collect::<Vec<_>>().join(", ");
    let refs = st.destination_refs.join(", ");
    let (mut on_de, mut on_en) = match toward {
        Some(_) if !dests.is_empty() && !refs.is_empty() => (format!(" auf {refs}"), format!(" onto {refs}")),
        Some(t) => (format!(" Richtung {t}"), format!(" toward {t}")),
        None if road.is_empty() => (String::new(), String::new()),
        // "Am Anger", "Zum Moos": a name that starts with a preposition needs "Straße" in front
        None if crate::speech::starts_with_preposition(road) => (format!(" auf die Straße {road}"), format!(" onto {road}")),
        None => (format!(" auf {road}"), format!(" onto {road}")),
    };
    if !dests.is_empty() {
        let sep = if on_de.starts_with(" Richtung") { "," } else { " Richtung" };
        on_de = format!("{on_de}{sep} {dests}");
        on_en = format!("{on_en} toward {dests}");
    }
    // at a motorway interchange the driver keeps to a motorway: "Am Dreieck München-Süd-West links halten"
    let at_interchange = matches!(kind, Kind::Fork | Kind::OffRamp) && st.junction.as_deref().is_some_and(interchange);
    let keep_de = || match m {
        Some(SlightLeft | Left | SharpLeft) => "links halten",
        _ => "rechts halten",
    };
    let dir = compass(st.bearing_after, lang);
    match lang {
        Lang::De => {
            let verb = match kind {
                Kind::Depart if uturn => return format!("Wenn möglich bitte wenden, dann fahren Sie Richtung {dir}{on_de}"),
                Kind::Depart => return format!("Fahren Sie Richtung {dir}{on_de}"),
                Kind::Uturn if st.dead_end => return "Am Straßenende wenden".into(),
                Kind::Uturn => return "Bitte wenden".into(),
                Kind::Turn | Kind::Continue if uturn => return "Wenden".into(),
                Kind::OffRamp if at_interchange => {
                    return format!("Am {} {}{on_de}", st.junction.as_deref().unwrap_or(""), keep_de());
                }
                Kind::OffRamp => {
                    // "Ausfahrt 26 Landsberg-Ost Richtung Landsberg am Lech-Ost nehmen"
                    let head = ["Ausfahrt", st.exit_ref.as_deref().unwrap_or(""), st.junction.as_deref().unwrap_or("")]
                        .iter()
                        .filter(|x| !x.is_empty())
                        .copied()
                        .collect::<Vec<_>>()
                        .join(" ");
                    let signed = [refs.as_str(), dests.as_str()].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join(", ");
                    // destinations that only repeat the exit's name: none ("Ausfahrt 26 Landsberg-Ost nehmen")
                    let to = match signed.is_empty() {
                        false => signed,
                        true if st.destinations.is_empty() => toward.unwrap_or(road).to_string(),
                        true => String::new(),
                    };
                    return if to.is_empty() { format!("{head} nehmen") } else { format!("{head} Richtung {to} nehmen") };
                }
                Kind::Roundabout => return format!("Im Kreisverkehr die {}. Ausfahrt{on_de} nehmen", st.exit.unwrap_or(1)),
                Kind::Arrive => {
                    return match side {
                        Some(Side::Right) => "Sie haben Ihr Ziel erreicht. Es befindet sich rechts.".into(),
                        Some(Side::Left) => "Sie haben Ihr Ziel erreicht. Es befindet sich links.".into(),
                        _ => "Sie haben Ihr Ziel erreicht.".into(),
                    }
                }
                Kind::Turn | Kind::Continue => match m.unwrap_or(Straight) {
                    Straight => "Geradeaus weiterfahren",
                    SlightRight => "Leicht rechts abbiegen",
                    Right => "Rechts abbiegen",
                    SharpRight => "Scharf rechts abbiegen",
                    SlightLeft => "Leicht links abbiegen",
                    Left => "Links abbiegen",
                    SharpLeft => "Scharf links abbiegen",
                    Uturn => unreachable!(),
                },
                Kind::Fork => match m {
                    Some(SlightLeft | Left | SharpLeft) => "Links halten",
                    _ => "Rechts halten",
                },
                Kind::Merge => "Auffahren",
            };
            let t = if stays { format!("{verb}, weiter{on_de}") } else { format!("{verb}{on_de}") };
            match &st.junction {
                Some(j) if at_interchange => format!("Am {j} {}{}", keep_de(), &t[verb.len()..]),
                _ => t,
            }
        }
        Lang::En => {
            let verb = match kind {
                Kind::Depart => {
                    let on = if road.is_empty() { String::new() } else { format!(" on {road}") };
                    let then = if uturn { "Turn around, then head" } else { "Head" };
                    return format!("{then} {dir}{on}");
                }
                Kind::Uturn if st.dead_end => return "Make a U-turn at the end of the road".into(),
                Kind::Uturn => return "Make a U-turn".into(),
                Kind::Turn | Kind::Continue if uturn => return "Make a U-turn".into(),
                Kind::Roundabout => {
                    let n = st.exit.unwrap_or(1);
                    let sfx = match n { 1 => "st", 2 => "nd", 3 => "rd", _ => "th" };
                    return format!("At the roundabout, take the {n}{sfx} exit{on_en}");
                }
                Kind::Arrive => {
                    return match side {
                        Some(Side::Right) => "You have arrived. Your destination is on the right.".into(),
                        Some(Side::Left) => "You have arrived. Your destination is on the left.".into(),
                        _ => "You have arrived at your destination.".into(),
                    }
                }
                Kind::Turn | Kind::Continue => match m.unwrap_or(Straight) {
                    Straight => "Continue straight",
                    SlightRight => "Turn slightly right",
                    Right => "Turn right",
                    SharpRight => "Turn sharply right",
                    SlightLeft => "Turn slightly left",
                    Left => "Turn left",
                    SharpLeft => "Turn sharply left",
                    Uturn => unreachable!(),
                },
                Kind::Fork => match m {
                    Some(SlightLeft | Left | SharpLeft) => "Keep left",
                    _ => "Keep right",
                },
                Kind::OffRamp => match &st.exit_ref {
                    Some(r) => {
                        let signed = [refs.as_str(), dests.as_str()].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join(", ");
                        return if signed.is_empty() { format!("Take exit {r}") } else { format!("Take exit {r} toward {signed}") };
                    }
                    None => "Take the exit",
                },
                Kind::Merge => "Merge",
            };
            if stays {
                format!("{verb} to stay on {road}")
            } else {
                format!("{verb}{on_en}")
            }
        }
    }
}

pub fn describe(g: &Graph, path: &Path, side: Side, lang: Lang) -> Route {
    let k = path.dedges.len();
    let mut pieces: Vec<Vec<P>> = Vec::with_capacity(k);
    for (i, &d) in path.dedges.iter().enumerate() {
        let from = (i == 0).then(|| (path.start.seg, path.start.point));
        let to = (i == k - 1).then(|| (path.end.seg, path.end.point));
        pieces.push(piece(g, d, from, to));
    }
    let lens: Vec<f64> = pieces.iter().map(|p| crate::geo::polyline_len(p)).collect();
    let mut geometry: Vec<P> = Vec::new();
    for p in &pieces {
        for &q in p {
            if geometry.last() != Some(&q) {
                geometry.push(q);
            }
        }
    }
    let distance_m: f64 = lens.iter().sum();
    let duration_s: f64 = path
        .dedges
        .iter()
        .zip(&lens)
        .map(|(&d, &l)| l / (g.d_speed_kmh(d).max(1) as f64 / 3.6))
        .sum::<f64>()
        + path.delay_s;

    let first_bearing = geometry.windows(2).find(|w| dist(w[0], w[1]) > 0.5).map(|w| bearing(w[0], w[1])).unwrap_or(0.0);
    let mut steps: Vec<Step> = Vec::new();
    let mk = |kind, m, road: String, exit, loc, at, bb, ba| {
        Step {
            kind,
            modifier: m,
            road,
            exit,
            location: loc,
            at_m: at,
            distance_m: 0.0,
            bearing_before: bb,
            bearing_after: ba,
            text: String::new(),
            say: String::new(),
            say_short: String::new(),
            lanes: None,
            say_lanes: String::new(),
            exit_ref: None,
            junction: None,
            destinations: Vec::new(),
            destination_refs: Vec::new(),
            destination_symbols: Vec::new(),
            signs: Vec::new(),
            approach_lanes: 0,
            approach_arrows: false,
            lane_speed: 0.0,
            from_road: String::new(),
            bend: false,
            dead_end: false,
        }
    };
    // starting against the heading or on the wrong side of the road: "Wenn möglich bitte wenden, dann …"
    let start_m = path.start_turnaround.then_some(Modifier::Uturn);
    steps.push(mk(Kind::Depart, start_m, label_at(g, &path.dedges, 0), None, path.start.point, 0.0, 0.0, first_bearing));

    let mut at = 0.0;
    let mut roundabout: Option<(usize, u32)> = None; // (index of entry step, exits passed)
    for i in 0..k.saturating_sub(1) {
        at += lens[i];
        let (a, b) = (path.dedges[i], path.dedges[i + 1]);
        let node = g.d_head(a);
        let loc = g.node(node);
        let (ia, ib) = (g.info(a >> 1), g.info(b >> 1));
        let (bb, ba) = (g.d_end_bearing(a), g.d_start_bearing(b));
        let angle = turn_angle(bb, ba);
        let label = label_at(g, &path.dedges, i + 1);
        // other ways you could have gone here
        let others: Vec<u32> = g.out(node).iter().copied().filter(|&o| o != b && o != a ^ 1).collect();

        if ia.roundabout || ib.roundabout {
            match (ia.roundabout, ib.roundabout) {
                (false, true) => {
                    steps.push(mk(Kind::Roundabout, Some(modifier(angle)), String::new(), Some(0), loc, at, bb, ba));
                    roundabout = Some((steps.len() - 1, 0));
                }
                (true, true) => {
                    if others.iter().any(|&o| !g.info(o >> 1).roundabout) {
                        if let Some((_, n)) = roundabout.as_mut() {
                            *n += 1;
                        }
                    }
                }
                (true, false) => {
                    if let Some((idx, n)) = roundabout.take() {
                        let s = &mut steps[idx];
                        s.exit = Some(n + 1);
                        s.road = label.clone();
                        s.bearing_after = ba;
                    } else {
                        // the route started inside the roundabout
                        steps.push(mk(Kind::Turn, Some(modifier(angle)), label, None, loc, at, bb, ba));
                    }
                }
                _ => unreachable!(),
            }
            continue;
        }

        if a ^ 1 == b {
            steps.push(mk(Kind::Uturn, Some(Modifier::Uturn), label, None, loc, at, bb, ba));
            steps.last_mut().unwrap().dead_end = others.is_empty();
            continue;
        }
        let m = modifier(angle);
        if ia.link && !ib.link && ib.class <= class::TRUNK {
            steps.push(mk(Kind::Merge, Some(m), label, None, loc, at, bb, ba));
            continue;
        }
        if others.is_empty() {
            continue; // no choice here: the road just bends or changes name
        }
        let renamed = label != road_label(g, a);
        // the obvious way on: every other way leaves at least `BEND_MARGIN_DEG` more sharply
        let only_way = others.iter().all(|&o| turn_angle(bb, g.d_start_bearing(o)).abs() >= angle.abs() + BEND_MARGIN_DEG);
        if ia.class == class::MOTORWAY && !ia.link && ib.link {
            // an exit nearly straight on keeps to its side of the motorway
            let mut near: Vec<f64> = others.iter().map(|&o| turn_angle(bb, g.d_start_bearing(o))).filter(|x| x.abs() < 45.0).collect();
            if near.is_empty() {
                near = others.iter().map(|&o| turn_angle(bb, g.d_start_bearing(o))).collect();
            }
            let m = if angle.abs() < 55.0 { keep_modifier(angle, &near) } else { m };
            steps.push(mk(Kind::OffRamp, Some(m), label, None, loc, at, bb, ba));
        } else if angle.abs() >= 35.0 {
            // the road bends at a junction: it keeps its name, and every other way leaves much more sharply
            let bend = !renamed && !label.is_empty() && only_way;
            steps.push(mk(Kind::Turn, Some(m), label, None, loc, at, bb, ba));
            steps.last_mut().unwrap().bend = bend;
        } else {
            // nearly straight: only worth saying if another way is also nearly straight (a fork) or the name changes
            let near_ways: Vec<u32> = others
                .iter()
                .copied()
                .filter(|&o| turn_angle(bb, g.d_start_bearing(o)).abs() < 45.0)
                .collect();
            let near: Vec<f64> = near_ways.iter().map(|&o| turn_angle(bb, g.d_start_bearing(o))).collect();
            let keep = keep_modifier(angle, &near);
            // Staying on the same road while the other branch is a ramp or a smaller road (driving past a motorway
            // exit) is not a decision worth announcing, unless the ramp leads onto another motorway and lanes go
            // only to it (a motorway junction with lane arrows): then the driver has to pick the lanes.
            // the side the other branch leaves on, only when all of them leave on one side
            let branch_right = if near.iter().all(|&x| x > angle) {
                Some(true)
            } else if near.iter().all(|&x| x < angle) {
                Some(false)
            } else {
                None
            };
            let junction = |r: bool| {
                ib.class == class::MOTORWAY
                    && near_ways.iter().any(|&o| to_other_motorway(g, o, g.edge_ref(b >> 1)))
                    && crate::lanes::branch_only_lanes(g, &path.dedges, i, r) > 0
            };
            // Staying on the motorway (or trunk road) past an exit where one of its own lanes becomes the exit lane
            // (A 96 west at Gilching-West: three lanes, turn:lanes none|none|slight_right, two go on): the driver
            // has to leave that lane. Not where the exit lane was added before the exit (a deceleration lane, the
            // lane from the previous entry), see `lanes::own_lane_ends`.
            let lane_ends = |r: bool| {
                ib.class <= class::TRUNK
                    && !ib.link
                    && !ia.link
                    && ia.class == ib.class
                    && near_ways.iter().all(|&o| g.info(o >> 1).link)
                    && crate::lanes::branch_only_lanes(g, &path.dedges, i, r) > 0
                    && crate::lanes::car_lanes(g, b).is_some_and(|nb| crate::lanes::own_lane_ends(g, &path.dedges, i, nb))
            };
            // The street goes on, straightest, with all its lanes while a one-lane road branches off from an added
            // lane (München, Plinganserstraße north at the Mittlerer Ring: two lanes on, the one-lane B 11 leaves to
            // the right): no lane to pick, so no "keep left", even when the ref stays with the branch.
            let lanes_go_on = || {
                let name = g.edge_name(b >> 1);
                let Some(n) = crate::lanes::car_lanes(g, a).filter(|&n| n >= 2) else { return false };
                !name.is_empty()
                    && name == g.edge_name(a >> 1)
                    && crate::lanes::car_lanes(g, b).is_some_and(|nb| nb >= n)
                    && near.iter().all(|&x| angle.abs() < x.abs())
                    && near_ways.iter().all(|&o| crate::lanes::car_lanes(g, o).unwrap_or(1) == 1)
                    && branch_right.is_some_and(|r| crate::lanes::branch_only_lanes(g, &path.dedges, i, r) == 0)
            };
            let goes_on = !near.is_empty() && lanes_go_on();
            let stays_on_main = (!renamed
                && near_ways.iter().all(|&o| {
                    let io = g.info(o >> 1);
                    (io.link && !ib.link) || io.class > ib.class
                })
                && !branch_right.is_some_and(junction)
                && !branch_right.is_some_and(lane_ends))
                || goes_on;
            if !near.is_empty() && !stays_on_main {
                steps.push(mk(Kind::Fork, Some(keep), label, None, loc, at, bb, ba));
            } else if renamed && !label.is_empty() && !goes_on {
                // a new name where the road bends and nothing else is near (e.g. Lindenstraße runs into
                // Hauptstraße) is no manoeuvre either, unless it joins a main road (giving way there)
                let joins_main = ib.class <= class::TERTIARY && ia.class > ib.class;
                steps.push(mk(Kind::Continue, Some(m), label, None, loc, at, bb, ba));
                steps.last_mut().unwrap().bend = only_way && !joins_main;
            }
        }
    }
    merge_close_steps(&mut steps);
    drop_non_manoeuvres(&mut steps);
    let end_bearing = geometry.windows(2).rev().find(|w| dist(w[0], w[1]) > 0.5).map(|w| bearing(w[0], w[1])).unwrap_or(0.0);
    steps.push(mk(Kind::Arrive, None, road_label(g, path.dedges[k - 1]), None, path.end.point, distance_m, end_bearing, end_bearing));

    for i in 0..steps.len() - 1 {
        steps[i].distance_m = (steps[i + 1].at_m - steps[i].at_m).max(0.0);
    }
    for i in 1..steps.len() {
        steps[i].from_road = steps[i - 1].road.clone();
    }
    let cum: Vec<f64> = lens.iter().scan(0.0, |a, &l| { *a += l; Some(*a) }).collect();
    crate::lanes::advise(g, &path.dedges, &cum, &mut steps);
    signposts(g, &path.dedges, &cum, &mut steps);
    // words after merging, so joined steps read as one; speech is German only (the app is German)
    for s in &mut steps {
        s.signs = shown_destinations(s)
            .map(|(k, d)| Signed {
                name: d.clone(),
                symbol: s.destination_symbols.get(k).and_then(|x| x.split(',').next()).map(str::trim).filter(|x| !x.is_empty()).map(String::from),
            })
            .collect();
        s.text = text(s, path.arrive_side, lang);
        if lang == Lang::De {
            (s.say, s.say_short) = crate::speech::phrase(s, compass(s.bearing_after, lang));
            s.say_lanes = s.lanes.as_deref().map(crate::speech::lanes).unwrap_or_default();
        }
    }
    Route {
        distance_m,
        duration_s,
        geometry,
        steps,
        arrive_side: path.arrive_side,
        requested_side: side,
        side_satisfied: path.side_satisfied,
        target_street_found: path.target_street_found,
        limits: limits(g, &path.dedges, &lens),
        names: names(g, &path.dedges, &lens),
        traffic_s: path.traffic_s,
    }
}

/// The posted limit of each driven piece, as change points along the route (see [`Route::limits`]).
fn limits(g: &Graph, dedges: &[u32], lens: &[f64]) -> Vec<(f64, u8)> {
    let mut out: Vec<(f64, u8)> = Vec::new();
    let mut at = 0.0;
    for (&d, &l) in dedges.iter().zip(lens) {
        let v = g.maxspeed(d).unwrap_or(0);
        if l > 0.0 && out.last().map(|x| x.1) != Some(v) {
            out.push(((at * 10.0_f64).round() / 10.0, v));
        }
        at += l;
    }
    out
}

/// An unnamed piece shorter than this between named ones (a junction's connector, a slip lane) keeps the name before
/// it in [`Route::names`], so the street shown does not flicker away for a moment.
pub const UNNAMED_GAP_M: f64 = 30.0;

/// The street of each driven piece, as change points along the route (see [`Route::names`]).
fn names(g: &Graph, dedges: &[u32], lens: &[f64]) -> Vec<(f64, String)> {
    let label = |i: usize| {
        let own = |d: u32| {
            let e = d >> 1;
            let name = g.edge_name(e);
            if name.is_empty() { g.edge_ref(e).to_string() } else { name.to_string() }
        };
        let l = own(dedges[i]);
        if !l.is_empty() || !g.info(dedges[i] >> 1).link {
            return l;
        }
        // an unnamed ramp: the road it leads to
        match dedges[i + 1..].iter().find(|&&d| !g.info(d >> 1).link).map(|&d| own(d)) {
            Some(to) if !to.is_empty() => format!("{TOWARD}{to}"),
            _ => String::new(),
        }
    };
    // runs of the same label: (from_m, length, label)
    let mut runs: Vec<(f64, f64, String)> = Vec::new();
    let mut at = 0.0;
    for (i, &l) in lens.iter().enumerate() {
        if l > 0.0 {
            let lab = label(i);
            match runs.last_mut() {
                Some(r) if r.2 == lab => r.1 += l,
                _ => runs.push((at, l, lab)),
            }
        }
        at += l;
    }
    let mut out: Vec<(f64, String)> = Vec::new();
    for (from, len, lab) in runs {
        if lab.is_empty() && len < UNNAMED_GAP_M && !out.is_empty() {
            continue; // keeps the name before it
        }
        if out.last().map(|x| &x.1) != Some(&lab) {
            out.push(((from * 10.0_f64).round() / 10.0, lab));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(kind: Kind, road: &str, at_m: f64, bb: f64, ba: f64) -> Step {
        Step {
            kind,
            modifier: Some(modifier(turn_angle(bb, ba))),
            road: road.into(),
            exit: None,
            location: P::new(48.0, 11.0),
            at_m,
            distance_m: 0.0,
            bearing_before: bb,
            bearing_after: ba,
            text: String::new(),
            say: String::new(),
            say_short: String::new(),
            lanes: None,
            say_lanes: String::new(),
            exit_ref: None,
            junction: None,
            destinations: Vec::new(),
            destination_refs: Vec::new(),
            destination_symbols: Vec::new(),
            signs: Vec::new(),
            approach_lanes: 0,
            approach_arrows: false,
            lane_speed: 0.0,
            from_road: String::new(),
            bend: false,
            dead_end: false,
        }
    }

    #[test]
    fn keep_side_is_relative_to_the_other_branch() {
        use Modifier::*;
        // the exit nearly straight on while the motorway bends left: keep right
        assert_eq!(keep_modifier(2.0, &[-8.0]), SlightRight);
        // the motorway goes on to the left of a ramp that leaves bending a little left: keep left
        assert_eq!(keep_modifier(-3.0, &[12.0]), SlightLeft);
        // between two other ways: the side of the one going straightest on
        assert_eq!(keep_modifier(-17.8, &[-1.6, -39.8]), SlightLeft);
    }

    #[test]
    fn crossing_a_dual_carriageway_is_one_turn() {
        // straight on into the 20 m gap, then left: one left turn onto the far carriageway
        let mut s = vec![
            step(Kind::Depart, "", 0.0, 0.0, 300.0),
            step(Kind::Continue, "Sylvensteinstraße", 500.0, 300.0, 270.0),
            step(Kind::Turn, "Plinganserstraße (B 11)", 520.0, 270.0, 180.0),
        ];
        merge_close_steps(&mut s);
        assert_eq!(s.len(), 2);
        assert_eq!(s[1].modifier, Some(Modifier::Left));
        assert_eq!(text(&s[1], None, Lang::De), "Links abbiegen auf Plinganserstraße (B 11)");
    }

    #[test]
    fn bend_on_the_same_street_is_dropped_but_a_jog_is_kept() {
        let mut s = vec![
            step(Kind::Depart, "", 0.0, 0.0, 137.0),
            step(Kind::Turn, "Lindenstraße", 100.0, 137.0, 92.0),
            step(Kind::Turn, "Lindenstraße", 130.0, 92.0, 133.0),
        ];
        merge_close_steps(&mut s);
        assert_eq!(s.len(), 2);
        // right, then at once left onto another street: two instructions
        let mut s = vec![
            step(Kind::Depart, "", 0.0, 0.0, 0.0),
            step(Kind::Turn, "A-Straße", 100.0, 0.0, 90.0),
            step(Kind::Turn, "B-Straße", 120.0, 90.0, 0.0),
        ];
        merge_close_steps(&mut s);
        assert_eq!(s.len(), 3);
    }

    #[test]
    fn written_instructions() {
        let t = |k, m: Modifier, road: &str, from: &str, exit| {
            let mut s = step(k, road, 0.0, 0.0, 300.0);
            (s.modifier, s.exit, s.from_road) = (Some(m), exit, from.into());
            text(&s, None, Lang::De)
        };
        assert_eq!(t(Kind::Turn, Modifier::Right, "Am Anger", "", None), "Rechts abbiegen auf die Straße Am Anger");
        assert_eq!(t(Kind::OffRamp, Modifier::SlightRight, "Ammerseestraße", "A 96", None), "Ausfahrt Richtung Ammerseestraße nehmen");
        assert_eq!(t(Kind::OffRamp, Modifier::SlightRight, "→ A 99", "A 96", None), "Ausfahrt Richtung A 99 nehmen");
        assert_eq!(t(Kind::Roundabout, Modifier::Right, "Landsberger Straße (St 2054)", "", Some(2)),
            "Im Kreisverkehr die 2. Ausfahrt auf Landsberger Straße (St 2054) nehmen");
        assert_eq!(t(Kind::Fork, Modifier::SlightLeft, "A 96", "A 96", None), "Links halten, weiter auf A 96");
        assert_eq!(t(Kind::Uturn, Modifier::Uturn, "Staffelseestraße", "Staffelseestraße", None), "Bitte wenden");
        assert_eq!(t(Kind::Depart, Modifier::Uturn, "Saarburgstraße", "", None),
            "Wenn möglich bitte wenden, dann fahren Sie Richtung Nordwesten auf Saarburgstraße");
        let mut s = step(Kind::Uturn, "Staffelseestraße", 0.0, 90.0, 270.0);
        s.dead_end = true;
        assert_eq!(text(&s, None, Lang::De), "Am Straßenende wenden");

        // signposts
        let mut s = step(Kind::OffRamp, "→ St 2054", 0.0, 0.0, 30.0);
        (s.exit_ref, s.junction, s.destinations) = (Some("26".into()), Some("Landsberg-Ost".into()), vec!["Landsberg am Lech-Ost".into()]);
        assert_eq!(text(&s, None, Lang::De), "Ausfahrt 26 Landsberg-Ost nehmen");
        s.destinations.clear();
        assert_eq!(text(&s, None, Lang::De), "Ausfahrt 26 Landsberg-Ost Richtung St 2054 nehmen");
        (s.destination_refs, s.destinations) = (vec!["B 2".into()], vec!["Gilching".into()]);
        assert_eq!(text(&s, None, Lang::De), "Ausfahrt 26 Landsberg-Ost Richtung B 2, Gilching nehmen");
        assert_eq!(text(&s, None, Lang::En), "Take exit 26 toward B 2, Gilching");
        let mut s = step(Kind::Turn, "→ A 96", 0.0, 0.0, 30.0);
        (s.destination_refs, s.destinations) = (vec!["A 96".into()], vec!["Lindau".into()]);
        assert_eq!(text(&s, None, Lang::De), "Leicht rechts abbiegen auf A 96 Richtung Lindau");
        s.destination_refs.clear();
        assert_eq!(text(&s, None, Lang::De), "Leicht rechts abbiegen Richtung A 96, Lindau");
    }

    #[test]
    fn junction_lists_and_refs() {
        assert_eq!(pick_junction("7;8", "München-Lochhausen;Kreuz München-West", false), ("7".into(), "München-Lochhausen".into()));
        assert_eq!(pick_junction("7;8", "München-Lochhausen;Kreuz München-West", true), ("8".into(), "Kreuz München-West".into()));
        assert_eq!(pick_junction("35", "Dreieck München-Süd-West", false), ("35".into(), "Dreieck München-Süd-West".into()));
        assert_eq!(spaced_ref("A99"), "A 99");
        assert_eq!(spaced_ref("A 99"), "A 99");
        assert_eq!(spaced_ref("St 2054"), "St 2054");
        assert!(repeats("Landsberg am Lech-Ost", "Landsberg-Ost", true));
        assert!(!repeats("Lindau", "Dreieck München-Süd-West", false));
    }

    #[test]
    fn repeated_destinations() {
        // the junction's or the road's name again, in other words
        assert!(repeats("Holledau", "Rasthof Holledau", true));
        assert!(repeats("Rasthof Holledau", "Holledau", true));
        assert!(repeats("Landsberg am Lech", "Landsberg-Ost", true));
        assert!(repeats("landsberg-ost", "Landsberg am Lech-Ost", true));
        assert!(repeats("Pfaffenhofen a.d. Ilm", "AS Pfaffenhofen", true));
        assert!(repeats("Freising", "Freising-Mitte", true));
        assert!(repeats("München-West", "Kreuz München-West", false));
        assert!(repeats("Autohof Garching", "Garching-Süd", true));
        // a place of its own
        assert!(!repeats("München", "Dreieck München-Süd-West", false));
        assert!(!repeats("Lechfeld", "Landsberg am Lech-Ost", true));
        assert!(!repeats("Am Moos", "Moosach", true));
        assert_eq!(sign_words("Landsberg am Lech-Ost"), ["landsberg", "ost"]);
        assert_eq!(sign_words("Neumarkt in der Oberpfalz"), ["neumarkt"]);
        assert_eq!(sign_words("Raststätte Holzkirchen / Süd"), ["holzkirchen", "süd"]);

        let sv = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let shown = |s: &Step| shown_destinations(s).map(|x| x.1.as_str()).collect::<Vec<_>>().join("; ");
        let mut s = step(Kind::OffRamp, "→ St 2054", 0.0, 0.0, 30.0);
        (s.junction, s.destinations) = (Some("Landsberg-Ost".into()), sv(&["Landsberg am Lech-Ost", "Landsberg am Lech", "Kaufering"]));
        assert_eq!(shown(&s), "Kaufering");
        let mut s = step(Kind::Fork, "A 96", 0.0, 0.0, 30.0);
        (s.junction, s.destinations) = (Some("Dreieck München-Süd-West".into()), sv(&["München", "München-Süd-West", "Dreieck München-Süd-West", "Lindau"]));
        assert_eq!(shown(&s), "München; München-Süd-West; Lindau");
        let mut s = step(Kind::OffRamp, "→ A 952", 0.0, 0.0, 30.0);
        (s.junction, s.destinations) = (Some("Dreieck Starnberg".into()), sv(&["Starnberg"]));
        assert_eq!(shown(&s), "Starnberg");
        // a junction not put into words: a fork onto a trunk road's exit ramp, its name in full only
        let mut s = step(Kind::Fork, "→ Wasserburger Landstraße", 0.0, 0.0, 30.0);
        (s.junction, s.destinations) = (Some("Zorneding-Ost".into()), sv(&["Zorneding", "Zorneding-Ost"]));
        assert_eq!(shown(&s), "Zorneding");
        // the road's own name
        let mut s = step(Kind::Fork, "Flughafen Südring", 0.0, 0.0, 30.0);
        s.destinations = sv(&["Flughafen", "Terminal 2"]);
        assert_eq!(shown(&s), "Terminal 2");
    }

    #[test]
    fn symbols_stay_with_their_destination() {
        let (d, s) = destinations_with_symbols("Nürnberg;Stuttgart;none;München-Franz Josef Strauß", "none;none;none;airport");
        assert_eq!((d, s), (vec!["Nürnberg".to_string(), "Stuttgart".into(), "München-Franz Josef Strauß".into()], vec![String::new(), String::new(), "airport".into()]));
        // not one symbol per destination: none kept
        let (d, s) = destinations_with_symbols("Raubling", "train_station;hockey_stadium");
        assert_eq!((d.len(), s.len()), (1, 0));
        let (_, s) = destinations_with_symbols("Lindau;Memmingen", "none;");
        assert!(s.is_empty());
    }

    #[test]
    fn a_bend_is_not_a_step() {
        // right onto Lindenstraße, which bends 40° right 36 m on while Birkenweg leaves 121° left
        let mut s = vec![
            step(Kind::Depart, "Saarburgstraße", 0.0, 0.0, 137.0),
            step(Kind::Turn, "Lindenstraße", 101.0, 137.0, 92.0),
            step(Kind::Turn, "Lindenstraße", 137.0, 92.0, 132.0),
            step(Kind::Turn, "Hauptstraße", 500.0, 132.0, 220.0),
        ];
        s[2].bend = true;
        merge_close_steps(&mut s);
        drop_non_manoeuvres(&mut s);
        let kept: Vec<f64> = s.iter().map(|s| s.at_m).collect();
        assert_eq!(kept, [0.0, 101.0, 500.0]);
        assert_eq!(s[1].modifier, Some(Modifier::SlightLeft), "the turn keeps its own direction");

        // Munich, Bülowstraße: a new name straight on (no other way near), 11 m on a left turn: one left turn
        let mut s = vec![
            step(Kind::Depart, "Bülowstraße", 0.0, 0.0, 270.0),
            step(Kind::Continue, "Montgelasstraße", 5696.0, 270.0, 268.0),
            step(Kind::Turn, "Oberföhringer Straße", 5707.0, 268.0, 214.0),
        ];
        s[1].bend = true;
        merge_close_steps(&mut s);
        drop_non_manoeuvres(&mut s);
        assert_eq!(s.len(), 2);
        assert_eq!((s[1].modifier, s[1].road.as_str()), (Some(Modifier::Left), "Oberföhringer Straße"));
    }

    #[test]
    fn a_name_change_straight_on_is_not_a_step() {
        // Penzing: "Sankt-Martin-Platz (St 2054)" becomes "St 2054", then "Landsberger Straße (St 2054)"
        let mut s = vec![
            step(Kind::Depart, "", 0.0, 0.0, 180.0),
            step(Kind::Continue, "Sankt-Martin-Platz (St 2054)", 294.0, 180.0, 205.0),
            step(Kind::Continue, "St 2054", 426.0, 250.0, 248.0),
            step(Kind::Continue, "Landsberger Straße (St 2054)", 539.0, 250.0, 249.0),
            step(Kind::Roundabout, "", 869.0, 200.0, 240.0),
        ];
        drop_non_manoeuvres(&mut s);
        let kept: Vec<f64> = s.iter().map(|s| s.at_m).collect();
        // the slight bend onto the main road stays; the two straight name changes go
        assert_eq!(kept, [0.0, 294.0, 869.0]);
        assert_eq!(s[1].road, "Sankt-Martin-Platz (St 2054)");
    }
}
