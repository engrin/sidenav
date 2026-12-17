//! Local knowledge that the map data lacks or gets wrong: a stop sign that is not in OSM, a wrongly mapped one, an
//! extra delay, a road to avoid. Kept in a small file next to the routing file and applied on every route, so it
//! survives rebuilding the region from a newer OSM extract.
//!
//! Entries are placed by position and direction of travel, not by OSM ids, which change between extracts.
//!
//! ```toml
//! [[correction]]
//! kind    = "stop"                # stop | give_way | signals | none | delay | avoid
//! at      = [48.05375, 10.87182]  # where the sign / stop line is
//! heading = 180                   # direction of travel it applies to (compass degrees); optional
//! note    = "stop line visible in DOP40"
//! ```
//!
//! - `stop`, `give_way`, `signals`: a traffic control at the end of the road segment, met when driving `heading`.
//! - `none`: there is no sign there (overrides OSM and the road-priority rule).
//! - `delay`: `seconds` extra time when passing through the segment's end junction.
//! - `avoid`: never drive the segment (in the `heading` direction, or both directions without one).

use crate::format::{class, Control, EdgeInfo, Graph};
use crate::geo::{bearing, turn_angle, P};
use crate::route::snap;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

/// Corrections farther than this from any road are reported as unmatched.
const MATCH_RADIUS_M: f64 = 25.0;
/// How far the road direction may differ from `heading`.
const HEADING_TOLERANCE: f64 = 60.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Stop,
    GiveWay,
    Signals,
    None,
    Delay,
    Avoid,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Correction {
    pub kind: Kind,
    /// [lat, lon]
    pub at: [f64; 2],
    pub heading: Option<f64>,
    pub seconds: Option<f64>,
    pub note: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    correction: Vec<Correction>,
}

/// Parses a corrections file (TOML).
pub fn parse(text: &str) -> Result<Vec<Correction>, String> {
    let f: File = toml::from_str(text).map_err(|e| e.to_string())?;
    for (i, c) in f.correction.iter().enumerate() {
        if c.kind == Kind::Delay && c.seconds.is_none() {
            return Err(format!("correction {}: kind = \"delay\" needs seconds", i + 1));
        }
    }
    Ok(f.correction)
}

/// Corrections matched to directed edges of one graph.
#[derive(Default, Debug)]
pub struct Resolved {
    /// Replaces the OSM control at the end of the directed edge; `None` means "no sign here".
    pub control: HashMap<u32, Option<Control>>,
    pub delay_s: HashMap<u32, f64>,
    pub avoid: HashSet<u32>,
    /// Indexes of corrections that match no road (moved or removed in the map data).
    pub unmatched: Vec<usize>,
}

/// Matches corrections to the graph by position and direction of travel.
pub fn resolve(g: &Graph, list: &[Correction]) -> Resolved {
    resolve_on(g, list, |_| true)
}

/// Like [`resolve`], for live traffic: matched to motorways and trunk roads and their ramps only, so a jam's line
/// never lands on a smaller road beside the motorway.
pub fn resolve_traffic(g: &Graph, list: &[Correction]) -> Resolved {
    resolve_on(g, list, |i| i.class <= class::TRUNK)
}

fn resolve_on(g: &Graph, list: &[Correction], road: impl Fn(&EdgeInfo) -> bool) -> Resolved {
    let mut r = Resolved::default();
    for (i, c) in list.iter().enumerate() {
        let dedges = matched(g, c, &road);
        if dedges.is_empty() {
            r.unmatched.push(i);
        }
        for d in dedges {
            match c.kind {
                Kind::Stop => _ = r.control.insert(d, Some(Control::Stop)),
                Kind::GiveWay => _ = r.control.insert(d, Some(Control::GiveWay)),
                Kind::Signals => _ = r.control.insert(d, Some(Control::Signals)),
                Kind::None => _ = r.control.insert(d, None),
                Kind::Delay => *r.delay_s.entry(d).or_default() += c.seconds.unwrap_or(0.0),
                Kind::Avoid => _ = r.avoid.insert(d),
            }
        }
    }
    r
}

/// The directed edges a correction applies to, on roads that `road` accepts.
fn matched(g: &Graph, c: &Correction, road: &impl Fn(&EdgeInfo) -> bool) -> Vec<u32> {
    let mut snaps = snap(g, P::new(c.at[0], c.at[1]), MATCH_RADIUS_M);
    snaps.retain(|s| road(&g.info(s.edge)));
    if let Some(h) = c.heading {
        // the nearest road that runs in the given direction
        for s in &snaps {
            let pts = g.edge_points(s.edge);
            let fwd = bearing(pts[s.seg], pts[s.seg + 1]);
            for dir in 0..2u32 {
                let d = s.edge * 2 + dir;
                let b = if dir == 0 { fwd } else { (fwd + 180.0) % 360.0 };
                if g.d_speed_kmh(d) > 0 && turn_angle(h, b).abs() <= HEADING_TOLERANCE {
                    return vec![d];
                }
            }
        }
        return vec![];
    }
    let Some(s) = snaps.first() else { return vec![] };
    let dirs: Vec<u32> = match c.kind {
        // a sign belongs to the junction it stands closest to
        Kind::Stop | Kind::GiveWay | Kind::None => vec![if s.frac < 0.5 { 1 } else { 0 }],
        Kind::Signals | Kind::Delay | Kind::Avoid => vec![0, 1],
    };
    dirs.into_iter().map(|dir| s.edge * 2 + dir).filter(|&d| g.d_speed_kmh(d) > 0).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_file() {
        let c = parse(
            r#"
            [[correction]]
            kind = "stop"
            at = [48.05375, 10.87182]
            heading = 180
            note = "stop line"

            [[correction]]
            kind = "delay"
            at = [48.0, 11.0]
            seconds = 10
            "#,
        )
        .unwrap();
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].kind, Kind::Stop);
        assert_eq!(c[0].heading, Some(180.0));
        assert_eq!(c[1].seconds, Some(10.0));
        assert!(parse("").unwrap().is_empty());
    }

    #[test]
    fn parse_errors() {
        assert!(parse("[[correction]]\nkind = \"stopp\"\nat = [1, 2]").is_err());
        assert!(parse("[[correction]]\nkind = \"delay\"\nat = [1, 2]").is_err()); // no seconds
        assert!(parse("[[correction]]\nkind = \"stop\"\nat = [1, 2]\nheadng = 90").is_err()); // typo in a key
    }
}
