//! Prints the OSM tags of the car ways with a node within a radius of a point, to check lane data against the map.
//!
//! ```sh
//! cargo run --release --example waytags -- ../data/oberbayern-latest.osm.pbf 48.1027 11.5404 [RADIUS_M] [KEY_PREFIX...]
//! ```
//! Without key prefixes it prints highway, name, ref, oneway, lanes*, turn:lanes*, destination:lanes*.
use osmpbf::{Element, ElementReader};
use sidenav_router::geo::{dist, P};
use std::collections::HashSet;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let pbf = &a[1];
    let at = P::new(a[2].parse().unwrap(), a[3].parse().unwrap());
    let radius: f64 = a.get(4).and_then(|s| s.parse().ok()).unwrap_or(60.0);
    let keys: Vec<String> = if a.len() > 5 {
        a[5..].to_vec()
    } else {
        ["highway", "name", "ref", "oneway", "lanes", "turn:lanes", "destination:lanes", "psv:lanes", "bus:lanes"].map(String::from).to_vec()
    };
    let mut near: HashSet<i64> = HashSet::new();
    ElementReader::from_path(pbf).unwrap().for_each(|el| {
        let (id, lat, lon) = match el {
            Element::Node(n) => (n.id(), n.lat(), n.lon()),
            Element::DenseNode(n) => (n.id(), n.lat(), n.lon()),
            _ => return,
        };
        if dist(at, P::new(lat, lon)) <= radius {
            near.insert(id);
        }
    }).unwrap();
    ElementReader::from_path(pbf).unwrap().for_each(|el| {
        if let Element::Way(w) = el {
            if !w.tags().any(|(k, _)| k == "highway") || !w.refs().any(|r| near.contains(&r)) {
                return;
            }
            let tags: Vec<String> = w.tags().filter(|(k, _)| keys.iter().any(|p| k.starts_with(p.as_str()))).map(|(k, v)| format!("{k}={v}")).collect();
            let refs: Vec<i64> = w.refs().collect();
            println!("way {} ({} nodes, first {} last {}): {}", w.id(), refs.len(), refs[0], refs[refs.len() - 1], tags.join("  "));
        }
    }).unwrap();
}
