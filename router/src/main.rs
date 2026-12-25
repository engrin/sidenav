use sidenav_router::{build, corrections, plan, Graph, Lang, Optimize, Options, Side, P};
use std::path::PathBuf;
use std::process::exit;
use std::time::Instant;

const USAGE: &str = "usage:
  sidenav-router build --pbf <extract.osm.pbf> --out <file.snr>
  sidenav-router route --data <file.snr> --from LAT,LON --to LAT,LON
                       [--side right|left|any] [--target-street NAME] [--start-side right|left|any]
                       [--optimize time|distance] [--heading DEG] [--lang de|en]
                       [--corrections <file.toml>] [--json] [--geojson <out.geojson>]";

/// Stops with a usage error when a flag is not one of `known` (a typo must not be ignored silently).
fn check_flags(args: &[String], known: &[&str], switches: &[&str]) {
    let mut i = 2;
    while i < args.len() {
        let a = args[i].as_str();
        if switches.contains(&a) {
            i += 1;
        } else if known.contains(&a) {
            i += 2;
        } else {
            eprintln!("unknown argument {a:?}\n{USAGE}");
            exit(2)
        }
    }
}

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn need(args: &[String], name: &str) -> String {
    arg(args, name).unwrap_or_else(|| {
        eprintln!("missing {name}\n{USAGE}");
        exit(2)
    })
}

fn point(s: &str) -> P {
    let v: Vec<f64> = s.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    if v.len() != 2 {
        eprintln!("expected LAT,LON, got {s:?}");
        exit(2)
    }
    P::new(v[0], v[1])
}

fn fmt_dist(m: f64) -> String {
    if m >= 1000.0 { format!("{:.1} km", m / 1000.0) } else { format!("{:.0} m", (m / 10.0).round() * 10.0) }
}

/// Lanes as text, left to right: arrows per lane, the lanes to take marked with `*`, bus lanes with `b`
/// ("|←*|↑|↑→|").
fn lane_strip(lanes: &[sidenav_router::lanes::Lane]) -> String {
    let arrow = |d: &str| match d {
        "left" => "←", "slight_left" => "↖", "sharp_left" => "↙", "through" => "↑", "slight_right" => "↗",
        "right" => "→", "sharp_right" => "↘", "reverse" => "↶", "merge_to_left" | "merge_to_right" => "⇥", _ => "·",
    };
    let mut s = String::from("|");
    for l in lanes {
        s += &l.dirs.iter().map(|d| arrow(d)).collect::<String>();
        s += if l.ok { "*" } else if !l.car { "b" } else { "" };
        s += "|";
    }
    s
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(|s| s.as_str()) {
        Some("build") => {
            check_flags(&args, &["--pbf", "--out"], &[]);
            let pbf = PathBuf::from(need(&args, "--pbf"));
            let out = PathBuf::from(need(&args, "--out"));
            match build::build(&pbf, &out, &mut |s| eprintln!("{s}")) {
                Ok(st) => eprintln!(
                    "done: {} ways, {} nodes, {} edges ({} on islands), {} of {} turn restrictions mapped, {} signs and lights, lane arrows on {} directed edges ({} lane patterns), {} postcode towns, {} motorway junctions, signposts on {} directed edges",
                    st.ways, st.nodes, st.edges, st.island_edges, st.restrictions_used, st.restrictions, st.controls, st.lane_dedges, st.lane_patterns, st.postcodes, st.junctions, st.sign_dedges
                ),
                Err(e) => {
                    eprintln!("build failed: {e}");
                    exit(1)
                }
            }
        }
        Some("route") => {
            check_flags(
                &args,
                &["--data", "--from", "--to", "--side", "--target-street", "--start-side", "--optimize", "--heading", "--lang", "--corrections", "--geojson"],
                &["--json"],
            );
            let g = Graph::open(&PathBuf::from(need(&args, "--data"))).unwrap_or_else(|e| {
                eprintln!("{e}");
                exit(1)
            });
            let from = point(&need(&args, "--from"));
            let to = point(&need(&args, "--to"));
            let side: Side = arg(&args, "--side").map(|s| s.parse().unwrap_or_else(|e| { eprintln!("{e}"); exit(2) })).unwrap_or(Side::Any);
            let lang: Lang = arg(&args, "--lang").map(|s| s.parse().unwrap_or_else(|e| { eprintln!("{e}"); exit(2) })).unwrap_or(Lang::De);
            let mut opts = Options {
                side,
                start_heading: arg(&args, "--heading").and_then(|h| h.parse().ok()),
                target_street: arg(&args, "--target-street"),
                optimize: arg(&args, "--optimize").map(|s| s.parse().unwrap_or_else(|e| { eprintln!("{e}"); exit(2) })).unwrap_or(Optimize::Time),
                start_side: arg(&args, "--start-side").map(|s| s.parse().unwrap_or_else(|e| { eprintln!("{e}"); exit(2) })).unwrap_or(Side::Any),
                ..Options::default()
            };
            if let Some(f) = arg(&args, "--corrections") {
                let text = std::fs::read_to_string(&f).unwrap_or_else(|e| {
                    eprintln!("{f}: {e}");
                    exit(1)
                });
                opts.corrections = corrections::parse(&text).unwrap_or_else(|e| {
                    eprintln!("{f}: {e}");
                    exit(1)
                });
                for i in corrections::resolve(&g, &opts.corrections).unmatched {
                    let c = &opts.corrections[i];
                    eprintln!("warning: {f}: correction {} ({:?} at {},{}) matches no road; ignored", i + 1, c.kind, c.at[0], c.at[1]);
                }
            }
            let t = Instant::now();
            let r = plan(&g, from, to, &opts, lang).unwrap_or_else(|e| {
                eprintln!("{e}");
                exit(1)
            });
            let took = t.elapsed();
            if args.iter().any(|a| a == "--json") {
                println!("{}", serde_json::to_string_pretty(&r).unwrap());
            } else {
                println!("{} , {:.0} min  (computed in {:.1?})", fmt_dist(r.distance_m), r.duration_s / 60.0, took);
                if r.target_street_found == Some(false) {
                    println!("note: {:?} is not near the destination; ending on the nearest street", opts.target_street.as_deref().unwrap_or(""));
                }
                if !r.side_satisfied {
                    println!("note: the destination cannot be reached on the {:?} side; using the other side", r.requested_side);
                }
                for (i, s) in r.steps.iter().enumerate() {
                    let d = if s.distance_m > 0.0 { format!("  ({})", fmt_dist(s.distance_m)) } else { String::new() };
                    println!("{:>3}. {}{}", i + 1, s.text, d);
                    if let Some(l) = &s.lanes {
                        println!("     Spuren {}  {}", lane_strip(l), s.say_lanes);
                    }
                }
            }
            if let Some(out) = arg(&args, "--geojson") {
                let coords: Vec<[f64; 2]> = r.geometry.iter().map(|p| [p.lon, p.lat]).collect();
                let mut features = vec![serde_json::json!({
                    "type": "Feature",
                    "properties": {"kind": "route", "distance_m": r.distance_m, "arrive_side": r.arrive_side},
                    "geometry": {"type": "LineString", "coordinates": coords}
                })];
                for (name, p) in [("from", from), ("to", to)] {
                    features.push(serde_json::json!({
                        "type": "Feature", "properties": {"kind": name},
                        "geometry": {"type": "Point", "coordinates": [p.lon, p.lat]}
                    }));
                }
                for s in &r.steps {
                    features.push(serde_json::json!({
                        "type": "Feature", "properties": {"kind": "step", "text": s.text},
                        "geometry": {"type": "Point", "coordinates": [s.location.lon, s.location.lat]}
                    }));
                }
                let fc = serde_json::json!({"type": "FeatureCollection", "features": features});
                std::fs::write(&out, serde_json::to_string(&fc).unwrap()).unwrap();
                eprintln!("wrote {out}");
            }
        }
        _ => {
            eprintln!("{USAGE}");
            exit(2)
        }
    }
}
