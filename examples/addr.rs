// Finds addresses (street + house number) in an OSM extract, locally. Usage: addr <pbf> "<street>|<number>" ...
use osmpbf::{Element, ElementReader};
use std::collections::HashMap;

fn norm(s: &str) -> String {
    let s = s.to_lowercase().replace('ü', "ue").replace('ö', "oe").replace('ä', "ae").replace('ß', "ss");
    let s = s.replace("strasse", "str").replace("str.", "str");
    s.chars().filter(|c| c.is_alphanumeric()).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let pbf = &args[1];
    let queries: Vec<(String, String)> = args[2..]
        .iter()
        .map(|q| {
            let (s, n) = q.split_once('|').unwrap();
            (norm(s), norm(n))
        })
        .collect();
    let hit = |street: &str, num: &str| queries.iter().position(|(s, n)| *s == norm(street) && *n == norm(num));
    let mut found: Vec<(usize, String, Option<(f64, f64)>, Vec<i64>)> = Vec::new();
    ElementReader::from_path(pbf).unwrap().for_each(|el| {
        let (tags, coord, refs): (HashMap<String, String>, Option<(f64, f64)>, Vec<i64>) = match &el {
            Element::Node(n) => (n.tags().map(|(k, v)| (k.into(), v.into())).collect(), Some((n.lat(), n.lon())), vec![]),
            Element::DenseNode(n) => (n.tags().map(|(k, v)| (k.into(), v.into())).collect(), Some((n.lat(), n.lon())), vec![]),
            Element::Way(w) => (w.tags().map(|(k, v)| (k.into(), v.into())).collect(), None, w.refs().collect()),
            _ => return,
        };
        if let (Some(s), Some(n)) = (tags.get("addr:street"), tags.get("addr:housenumber")) {
            if let Some(q) = hit(s, n) {
                let desc = format!("{} {}, {} {}", s, n, tags.get("addr:postcode").map(|x| x.as_str()).unwrap_or(""),
                    tags.get("addr:city").or(tags.get("addr:place")).map(|x| x.as_str()).unwrap_or(""));
                found.push((q, desc, coord, refs));
            }
        }
    }).unwrap();
    let need: std::collections::HashSet<i64> = found.iter().flat_map(|f| f.3.iter().copied()).collect();
    let mut pos: HashMap<i64, (f64, f64)> = HashMap::new();
    if !need.is_empty() {
        ElementReader::from_path(pbf).unwrap().for_each(|el| match el {
            Element::Node(n) if need.contains(&n.id()) => { pos.insert(n.id(), (n.lat(), n.lon())); }
            Element::DenseNode(n) if need.contains(&n.id()) => { pos.insert(n.id(), (n.lat(), n.lon())); }
            _ => {}
        }).unwrap();
    }
    for (q, desc, coord, refs) in found {
        let c = coord.unwrap_or_else(|| {
            let pts: Vec<(f64, f64)> = refs.iter().filter_map(|r| pos.get(r).copied()).collect();
            let n = pts.len().max(1) as f64;
            (pts.iter().map(|p| p.0).sum::<f64>() / n, pts.iter().map(|p| p.1).sum::<f64>() / n)
        });
        println!("query {q}: {desc} -> {:.7},{:.7}", c.0, c.1);
    }
}
