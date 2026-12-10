// Debug helper: for destinations near streets, compare where the right-side and left-side routes end.
use sidenav_router::format::class;
use sidenav_router::geo::{bearing, dist, turn_angle};
use sidenav_router::route::{route, Options, Side};
use sidenav_router::{Graph, P};
fn offset(p: P, b: f64, m: f64) -> P {
    let r = b.to_radians();
    P::new(p.lat + m * r.cos() / 111_195.0, p.lon + m * r.sin() / (111_195.0 * p.lat.to_radians().cos()))
}
fn main() {
    let g = Graph::open(std::path::Path::new("../data/bremen.snr")).unwrap();
    let mut cases = Vec::new();
    let mut e = 7u32;
    while cases.len() < 150 && (e as usize) < g.edge_count() {
        let i = g.info(e);
        if i.speed_fwd > 0 && i.speed_bwd > 0 && !i.island && !i.roundabout
            && matches!(i.class, class::RESIDENTIAL | class::TERTIARY | class::UNCLASSIFIED) && g.edge_len_m(e) > 80.0 {
            let pts = g.edge_points(e);
            let k = (pts.len() - 1) / 2;
            let (a, b) = (pts[k], pts[k + 1]);
            if dist(a, b) > 30.0 && a.lat < 53.25 {
                let mid = P::new((a.lat + b.lat) / 2.0, (a.lon + b.lon) / 2.0);
                cases.push((e, offset(mid, bearing(a, b) + 90.0, 12.0)));
            }
        }
        e += 11;
    }
    if std::env::args().nth(1).is_some() { let (e, t) = cases[5]; println!("{} {},{}", g.edge_name(e), t.lat, t.lon); return; }
    for i in 0..cases.len() {
        let (te, target) = cases[i];
        let from = cases[(i + 37) % cases.len()].1;
        let r = route(&g, from, target, &Options { side: Side::Right, ..Default::default() }).unwrap();
        let l = route(&g, from, target, &Options { side: Side::Left, ..Default::default() }).unwrap();
        let (lr, ll) = (*r.dedges.last().unwrap(), *l.dedges.last().unwrap());
        let d = turn_angle(g.d_end_bearing(lr), g.d_end_bearing(ll)).abs();
        if !(lr >> 1 == ll >> 1 && lr != ll) {
            println!("case {i}: test edge {te} ({}), right ends on {} '{}' dist {:.1}m, left ends on {} '{}' dist {:.1}m, angle {:.0}",
                g.edge_name(te), lr >> 1, g.edge_name(lr >> 1), r.end.dist, ll >> 1, g.edge_name(ll >> 1), l.end.dist, d);
        }
    }
}
