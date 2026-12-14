// sidenav-search: query a tachyon index from the command line.
//   sidenav-search query --data ../data/oberbayern.idx [--near LAT,LON] [--limit N] [--lang de] TEXT...
//   sidenav-search reverse --data ../data/oberbayern.idx --at LAT,LON
// Build the index with tachyon itself: tachyon build --pbf region.osm.pbf --cc de --out DIR
use sidenav_search::{Index, Place};
use std::path::Path;

fn usage() -> ! {
    eprintln!(
        "usage:\n  sidenav-search query --data FILE [--near LAT,LON] [--limit N] [--lang de|en] TEXT...\n  \
         sidenav-search reverse --data FILE --at LAT,LON"
    );
    std::process::exit(2)
}

fn latlon(s: &str) -> (f64, f64) {
    let v: Vec<f64> = s.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    if v.len() != 2 {
        eprintln!("expected LAT,LON, got {s}");
        std::process::exit(2)
    }
    (v[0], v[1])
}

fn show(places: &[Place]) {
    if places.is_empty() {
        println!("nothing found");
    }
    for (i, p) in places.iter().enumerate() {
        let d = p.destination();
        let ts = d.target_street.map(|s| format!(" --target-street \"{s}\"")).unwrap_or_default();
        let hint = p.hint().map(|h| format!("  ({h})")).unwrap_or_default();
        println!("{:2}. {}  [{:?}, {}]{hint}", i + 1, p.label(), p.kind, p.osm_tag);
        let side = if d.side_matters { "" } else { " --side any" };
        println!("    --to {:.6},{:.6}{ts}{side}", d.lat, d.lon);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let Some(cmd) = args.get(1) else { usage() };
    let (mut data, mut near, mut at, mut limit, mut lang, mut text) = (None, None, None, 5usize, String::new(), vec![]);
    let mut i = 2;
    while i < args.len() {
        let val = || args.get(i + 1).cloned().unwrap_or_else(|| usage());
        match args[i].as_str() {
            "--data" => data = Some(val()),
            "--near" => near = Some(latlon(&val())),
            "--at" => at = Some(latlon(&val())),
            "--limit" => limit = val().parse().unwrap_or_else(|_| usage()),
            "--lang" => lang = val(),
            a if a.starts_with("--") => {
                eprintln!("unknown option {a}");
                usage()
            }
            w => {
                text.push(w.to_string());
                i += 1;
                continue;
            }
        }
        i += 2;
    }
    let Some(data) = data else { usage() };
    let index = Index::open(Path::new(&data)).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(1)
    });
    match cmd.as_str() {
        "query" if !text.is_empty() => show(&index.search(&text.join(" "), near, limit, &lang)),
        "reverse" => {
            let Some((lat, lon)) = at else { usage() };
            show(&index.reverse(lat, lon, limit, &lang))
        }
        _ => usage(),
    }
}
