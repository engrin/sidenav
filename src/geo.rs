//! Small planar geometry helpers. Distances use a local equirectangular projection, which is accurate to well
//! under a metre over the short segments a road network consists of.

use serde::Serialize;

pub const EARTH_R: f64 = 6_371_000.0;
const DEG: f64 = std::f64::consts::PI / 180.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct P {
    pub lat: f64,
    pub lon: f64,
}

impl P {
    pub fn new(lat: f64, lon: f64) -> P {
        P { lat, lon }
    }
    pub fn from_e7(lat: i32, lon: i32) -> P {
        P { lat: lat as f64 * 1e-7, lon: lon as f64 * 1e-7 }
    }
}

/// Metres per degree of longitude / latitude around `lat`.
fn scale(lat: f64) -> (f64, f64) {
    (EARTH_R * DEG * (lat * DEG).cos(), EARTH_R * DEG)
}

pub fn dist(a: P, b: P) -> f64 {
    let (kx, ky) = scale((a.lat + b.lat) / 2.0);
    let x = (b.lon - a.lon) * kx;
    let y = (b.lat - a.lat) * ky;
    (x * x + y * y).sqrt()
}

/// Compass bearing from `a` to `b` in degrees, 0 = north, 90 = east.
pub fn bearing(a: P, b: P) -> f64 {
    let (kx, ky) = scale((a.lat + b.lat) / 2.0);
    let x = (b.lon - a.lon) * kx;
    let y = (b.lat - a.lat) * ky;
    let d = x.atan2(y) / DEG;
    if d < 0.0 { d + 360.0 } else { d }
}

/// Signed turn from bearing `b1` to `b2` in (-180, 180]: positive turns right, negative turns left.
pub fn turn_angle(b1: f64, b2: f64) -> f64 {
    let mut a = b2 - b1;
    while a > 180.0 {
        a -= 360.0;
    }
    while a <= -180.0 {
        a += 360.0;
    }
    a
}

pub struct Projection {
    /// Position along the segment, 0..=1.
    pub t: f64,
    /// Distance from the point to the segment, metres.
    pub dist: f64,
    /// The closest point on the segment.
    pub point: P,
    /// Cross product sign: > 0 means the point lies left of the direction a -> b, < 0 right.
    pub cross: f64,
}

/// Projects `p` onto the segment `a`-`b`.
pub fn project(p: P, a: P, b: P) -> Projection {
    let (kx, ky) = scale(p.lat);
    let (ax, ay) = ((a.lon - p.lon) * kx, (a.lat - p.lat) * ky);
    let (bx, by) = ((b.lon - p.lon) * kx, (b.lat - p.lat) * ky);
    let (vx, vy) = (bx - ax, by - ay);
    let len2 = vx * vx + vy * vy;
    let t = if len2 <= 0.0 { 0.0 } else { (-(ax * vx + ay * vy) / len2).clamp(0.0, 1.0) };
    let (qx, qy) = (ax + t * vx, ay + t * vy);
    // p is the origin; vector a->p is (-ax, -ay)
    let cross = vx * (-ay) - vy * (-ax);
    Projection {
        t,
        dist: (qx * qx + qy * qy).sqrt(),
        point: P::new(p.lat + qy / ky, p.lon + qx / kx),
        cross,
    }
}

pub fn polyline_len(pts: &[P]) -> f64 {
    pts.windows(2).map(|w| dist(w[0], w[1])).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn side_of_segment() {
        // segment heading north; a point to the east is on the right
        let a = P::new(53.0, 8.8);
        let b = P::new(53.001, 8.8);
        let east = P::new(53.0005, 8.8001);
        let pr = project(east, a, b);
        assert!(pr.cross < 0.0);
        assert!((pr.t - 0.5).abs() < 1e-6);
        assert!((pr.dist - 6.7).abs() < 0.2);
        let west = P::new(53.0005, 8.7999);
        assert!(project(west, a, b).cross > 0.0);
    }

    #[test]
    fn bearings_and_turns() {
        let a = P::new(53.0, 8.8);
        assert!((bearing(a, P::new(53.001, 8.8)) - 0.0).abs() < 1e-6);
        assert!((bearing(a, P::new(53.0, 8.801)) - 90.0).abs() < 1e-6);
        assert_eq!(turn_angle(0.0, 90.0), 90.0);
        assert_eq!(turn_angle(350.0, 10.0), 20.0);
        assert_eq!(turn_angle(10.0, 280.0), -90.0);
    }
}
