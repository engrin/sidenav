//! Lane advice: which lanes to take on the approach to a manoeuvre, from the map's lane arrows (`turn:lanes`).
//!
//! The arrows of the edge before the junction (or of the edges before it, as long as nothing branches off within
//! [`BACK_M`]) are matched to the manoeuvre: a right turn takes the lanes with a right arrow, and so on (see
//! [`wanted`]); a lane without arrows counts as straight on. When the next manoeuvre follows within
//! [`LOOKAHEAD_S`], only the lanes on its side are kept. Advisory only: routes never depend on it.

use crate::format::{class, lane, Graph};
use crate::geo::turn_angle;
use crate::guide::{Kind, Modifier, Step};
use serde::Serialize;

/// Lane arrows are looked for on the edges before the junction up to this far back, while nothing branches off.
const BACK_M: f64 = 150.0;
/// The next manoeuvre follows within this many seconds (or [`LOOKAHEAD_MIN_M`]): pick the lanes that suit it too.
const LOOKAHEAD_S: f64 = 10.0;
const LOOKAHEAD_MIN_M: f64 = 150.0;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Lane {
    /// The lane's arrows as OSM names, left to right ("left", "through", ...); `["none"]` without arrows.
    pub dirs: Vec<&'static str>,
    /// Take this lane.
    pub ok: bool,
    /// The arrow that fits, for drawing it highlighted; only on ok lanes ("none" for a lane without arrows).
    #[serde(rename = "use", skip_serializing_if = "Option::is_none")]
    pub use_: Option<&'static str>,
    /// false for a bus or bicycle lane (shown, never recommended, not counted when spoken).
    #[serde(skip_serializing_if = "is_true")]
    pub car: bool,
}

fn is_true(b: &bool) -> bool {
    *b
}

/// The lanes at the end of `path[i]`, walking back over junctions without another way while within `BACK_M`.
fn approach<'a>(g: &'a Graph, path: &[u32], i: usize) -> Option<(&'a [u32], bool)> {
    let mut back = 0.0;
    let mut j = i;
    loop {
        if let Some(l) = g.lanes(path[j]) {
            return Some(l);
        }
        back += g.edge_len_m(path[j] >> 1);
        if j == 0 || back > BACK_M {
            return None;
        }
        let node = g.d_tail(path[j]);
        if g.out(node).iter().any(|&o| o != path[j] && o != path[j - 1] ^ 1) {
            return None; // a way branches off: the lanes before it may be others
        }
        j -= 1;
    }
}

/// How many car lanes at the end of `path[i]` (see [`approach`]) lead only to the `right` (or left) side: every arrow
/// of the lane points there (a lane without arrows goes straight on; a shared `through;slight_right` lane does not
/// count). 0 when the lanes carry no arrows.
pub(crate) fn branch_only_lanes(g: &Graph, path: &[u32], i: usize, right: bool) -> usize {
    use lane::*;
    let side = if right { SLIGHT_RIGHT | RIGHT | SHARP_RIGHT } else { SLIGHT_LEFT | LEFT | SHARP_LEFT };
    match approach(g, path, i) {
        Some((masks, true)) => masks.iter().filter(|&&m| m & NO_CAR == 0 && arrows(m) & !side == 0).count(),
        _ => 0,
    }
}

/// Whether the road had more than `go_on` car lanes of its own before the end of `path[i]`, so one of them ends
/// there (becomes an exit lane), rather than a lane added for the exit: a deceleration lane, or the lane of an
/// entry running on to the exit (a few hundred metres to about 3 km; the Mittlerer Ring in München has many).
/// Going back along the route on the road (its class, no ramps), every edge has more than `go_on` lanes mapped for
/// at least [`OWN_LANES_M`]. False where the road had `go_on` lanes or fewer, has no lanes mapped, or the route
/// joined it or started on it within that distance.
pub(crate) fn own_lane_ends(g: &Graph, path: &[u32], i: usize, go_on: usize) -> bool {
    let cls = g.info(path[i] >> 1).class;
    let mut back = 0.0;
    for &d in path[..=i].iter().rev() {
        let info = g.info(d >> 1);
        if info.link || info.class != cls || !car_lanes(g, d).is_some_and(|n| n > go_on) {
            return false;
        }
        back += g.edge_len_m(d >> 1);
        if back >= OWN_LANES_M {
            return true;
        }
    }
    false
}

/// See [`own_lane_ends`].
const OWN_LANES_M: f64 = 4000.0;

/// The number of car lanes at the end of directed edge `d`; None when not mapped (or a single lane without arrows).
pub(crate) fn car_lanes(g: &Graph, d: u32) -> Option<usize> {
    g.lanes(d).map(|(masks, _)| masks.iter().filter(|&&m| m & lane::NO_CAR == 0).count())
}

/// Lane arrows that fit a step, best first. `straighter`: another way at the junction goes straighter on, so a
/// slight turn is a turn, not the road's own bend. `right_of_others`: the way taken leaves to the right of every
/// other way (a motorway exit is told by that, its angle is often below that of a turn).
/// `outermost`: no other way leaves on the side the step keeps to.
fn wanted(st: &Step, straighter: bool, right_of_others: bool, outermost: bool) -> &'static [u32] {
    use lane::*;
    use Modifier::*;
    let m = st.modifier.unwrap_or(Straight);
    match st.kind {
        // keeping right where no way leaves further right: a right arrow is for this branch, else for that way
        Kind::Fork => match m {
            SlightLeft | Left | SharpLeft if outermost => &[SLIGHT_LEFT, LEFT, THROUGH],
            SlightLeft | Left | SharpLeft => &[SLIGHT_LEFT, THROUGH, LEFT],
            _ if outermost => &[SLIGHT_RIGHT, RIGHT, THROUGH],
            _ => &[SLIGHT_RIGHT, THROUGH, RIGHT],
        },
        // the exit lanes may also be the through ones, when the motorway itself bends away ("slight_left|through")
        Kind::OffRamp if right_of_others => &[SLIGHT_RIGHT, RIGHT, THROUGH],
        Kind::OffRamp => &[SLIGHT_LEFT, LEFT, THROUGH],
        Kind::Turn | Kind::Continue => {
            match m {
                Straight if turn_angle(st.bearing_before, st.bearing_after) > 0.0 => &[THROUGH, SLIGHT_RIGHT],
                Straight => &[THROUGH, SLIGHT_LEFT],
                SlightRight if straighter => &[SLIGHT_RIGHT, RIGHT],
                SlightRight => &[THROUGH, SLIGHT_RIGHT, RIGHT],
                Right => &[RIGHT, SLIGHT_RIGHT, SHARP_RIGHT],
                SharpRight => &[SHARP_RIGHT, RIGHT],
                SlightLeft if straighter => &[SLIGHT_LEFT, LEFT],
                SlightLeft => &[THROUGH, SLIGHT_LEFT, LEFT],
                Left => &[LEFT, SLIGHT_LEFT, SHARP_LEFT],
                SharpLeft => &[SHARP_LEFT, LEFT],
                Uturn => &[],
            }
        }
        _ => &[],
    }
}

/// The arrows of a lane as used for matching: a lane without arrows goes straight on.
fn arrows(m: u32) -> u32 {
    let a = m & !lane::NO_CAR;
    if a == 0 { lane::THROUGH } else { a }
}

/// Which lanes fit, given the lane bits (left to right) and the wanted arrows: (ok per lane, the arrow used).
/// None when no lane fits. A turn that no lane is marked for may be made from the outer lane on its side when that
/// lane has no arrows ("left|none|none" and a right turn: the right lane).
pub fn recommend(masks: &[u32], want: &[u32]) -> Option<(Vec<bool>, u32)> {
    let car = |m: u32| m & lane::NO_CAR == 0;
    for &w in want {
        let ok: Vec<bool> = masks.iter().map(|&m| car(m) && arrows(m) & w != 0).collect();
        if ok.contains(&true) {
            return Some((ok, w));
        }
    }
    let first = *want.first()?;
    let right = first & (lane::RIGHT | lane::SLIGHT_RIGHT | lane::SHARP_RIGHT) != 0;
    let left = first & (lane::LEFT | lane::SLIGHT_LEFT | lane::SHARP_LEFT) != 0;
    let cars: Vec<usize> = (0..masks.len()).filter(|&i| car(masks[i])).collect();
    let outer = if right { cars.last() } else if left { cars.first() } else { None };
    let &o = outer?;
    if masks[o] & !lane::NO_CAR != 0 {
        return None;
    }
    let mut ok = vec![false; masks.len()];
    ok[o] = true;
    Some((ok, first))
}

/// Keeps the `keep` ok lanes on side `right` (true) or left: the next manoeuvre follows at once.
pub fn narrow(ok: &mut [bool], right: bool, keep: usize) {
    let idx: Vec<usize> = (0..ok.len()).filter(|&i| ok[i]).collect();
    if idx.len() <= keep.max(1) {
        return;
    }
    let drop = idx.len() - keep.max(1);
    let gone: Vec<usize> = if right { idx[..drop].to_vec() } else { idx[idx.len() - drop..].to_vec() };
    for i in gone {
        ok[i] = false;
    }
}

/// Which side the step turns to: Some(true) right, Some(false) left, None straight on or unknown. From its own
/// lanes when it has them (the recommended ones lie on one side), else from the modifier.
fn side_of(st: &Step) -> Option<bool> {
    use Modifier::*;
    if let Some(l) = &st.lanes {
        let cars: Vec<&Lane> = l.iter().filter(|x| x.car).collect();
        let (first, last) = (cars.first()?.ok, cars.last()?.ok);
        return match (first, last) {
            (true, false) => Some(false),
            (false, true) => Some(true),
            _ => None,
        };
    }
    match (st.kind, st.modifier) {
        (Kind::Turn | Kind::Fork | Kind::OffRamp | Kind::Continue, Some(SlightRight | Right | SharpRight)) => Some(true),
        (Kind::Turn | Kind::Fork | Kind::Continue, Some(SlightLeft | Left | SharpLeft)) => Some(false),
        _ => None,
    }
}

/// Fills `Step::lanes` and the approach fields for every step. `path` is the route's directed edges and `cum[i]`
/// the metres from the start to the end of `path[i]` (where the step at that junction sits).
pub fn advise(g: &Graph, path: &[u32], cum: &[f64], steps: &mut [Step]) {
    for s in steps.iter_mut() {
        if matches!(s.kind, Kind::Depart | Kind::Arrive) {
            continue;
        }
        // the junction of the step: the end of path[i]
        let i = cum.partition_point(|&c| c < s.at_m - 0.01);
        if i + 1 >= path.len() || (cum[i] - s.at_m).abs() > 0.01 {
            continue;
        }
        let Some((masks, has_arrows)) = approach(g, path, i) else { continue };
        s.approach_lanes = masks.len() as u8;
        s.approach_arrows = has_arrows;
        if !has_arrows {
            continue;
        }
        let (a, b) = (path[i], path[i + 1]);
        let node = g.d_head(a);
        let bb = g.d_end_bearing(a);
        let own = turn_angle(s.bearing_before, s.bearing_after).abs();
        let here = turn_angle(bb, g.d_start_bearing(b));
        // the other ways a lane could lead to: no driveways, car parks or (from a road) service roads
        let others: Vec<f64> = g
            .out(node)
            .iter()
            .filter(|&&o| {
                let io = g.info(o >> 1);
                o != b && o != a ^ 1 && !io.driveway && !io.destination && (io.class != class::SERVICE || g.info(b >> 1).class == class::SERVICE)
            })
            .map(|&o| turn_angle(bb, g.d_start_bearing(o)))
            .collect();
        let straighter = others.iter().any(|x| x.abs() < own);
        let right_of_others = others.iter().all(|&x| x < here);
        let keeps_left = matches!(s.modifier, Some(Modifier::SlightLeft | Modifier::Left | Modifier::SharpLeft));
        let outermost = if keeps_left { others.iter().all(|&x| x > here) } else { right_of_others };
        let Some((ok, w)) = recommend(masks, wanted(s, straighter, right_of_others, outermost)) else { continue };
        s.lanes = Some(
            masks
                .iter()
                .zip(ok)
                .map(|(&m, ok)| Lane {
                    dirs: if m & !lane::NO_CAR == 0 {
                        vec!["none"]
                    } else {
                        lane::NAMES.iter().filter(|n| m & n.0 != 0).map(|n| n.1).collect()
                    },
                    ok,
                    use_: ok.then(|| if m & w != 0 { lane::name(w) } else { "none" }),
                    car: m & lane::NO_CAR == 0,
                })
                .collect(),
        );
        s.lane_speed = g.d_speed_kmh(b) as f64 / 3.6;
    }
    // look-ahead, from the last step back, so a chain of quick manoeuvres narrows from its end
    for k in (0..steps.len().saturating_sub(1)).rev() {
        let (head, tail) = steps.split_at_mut(k + 1);
        let (s, n) = (&mut head[k], &tail[0]);
        let Some(lanes) = s.lanes.as_mut() else { continue };
        if n.kind == Kind::Arrive || n.at_m - s.at_m > LOOKAHEAD_MIN_M.max(s.lane_speed * LOOKAHEAD_S) {
            continue;
        }
        let Some(right) = side_of(n) else { continue };
        let keep = n.lanes.as_ref().map_or(1, |l| l.iter().filter(|x| x.ok).count());
        let mut ok: Vec<bool> = lanes.iter().map(|l| l.ok).collect();
        narrow(&mut ok, right, keep);
        for (l, o) in lanes.iter_mut().zip(ok) {
            if !o {
                l.ok = false;
                l.use_ = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lane::*;

    #[test]
    fn matching_arrows() {
        // left|through|through;right: a right turn takes the right lane, straight on the middle and right lanes
        let m = [LEFT, THROUGH, THROUGH | RIGHT];
        assert_eq!(recommend(&m, &[RIGHT, SLIGHT_RIGHT]), Some((vec![false, false, true], RIGHT)));
        assert_eq!(recommend(&m, &[THROUGH]), Some((vec![false, true, true], THROUGH)));
        // a slight right with only "right" arrows mapped takes them
        assert_eq!(recommend(&m, &[SLIGHT_RIGHT, RIGHT]).unwrap().0, vec![false, false, true]);
        // lanes without arrows are straight on
        assert_eq!(recommend(&[LEFT, 0, 0], &[THROUGH]).unwrap().0, vec![false, true, true]);
        // nothing marked for the right turn: the right lane, it has no arrows
        assert_eq!(recommend(&[LEFT, 0, 0], &[RIGHT]), Some((vec![false, false, true], RIGHT)));
        assert_eq!(recommend(&[LEFT, THROUGH], &[RIGHT]), None);
        // a bus lane never; a lane ending (merge) is not straight on
        assert_eq!(recommend(&[THROUGH, THROUGH | NO_CAR], &[THROUGH]).unwrap().0, vec![true, false]);
        assert_eq!(recommend(&[0, 0, MERGE_TO_LEFT], &[THROUGH]).unwrap().0, vec![true, true, false]);
    }

    #[test]
    fn look_ahead_keeps_the_side_of_the_next_turn() {
        let mut ok = vec![true, true, false];
        narrow(&mut ok, true, 1);
        assert_eq!(ok, [false, true, false]);
        let mut ok = vec![false, true, true, true];
        narrow(&mut ok, false, 2);
        assert_eq!(ok, [false, true, true, false]);
        let mut ok = vec![true, false];
        narrow(&mut ok, true, 1);
        assert_eq!(ok, [true, false]);
    }
}
