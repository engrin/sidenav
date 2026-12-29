//! German text for speech: the phrase the app speaks for a step, with road numbers as words ("B 11" → "B elf"),
//! abbreviations expanded ("Str." → "Straße", "St." → "Sankt") and the article chosen from the name's ending
//! ("auf die …straße", "auf den …platz"; unknown: no article). The app puts the timing in front ("In 300 Metern",
//! "Jetzt") and starts the sentence with a capital letter.

use crate::guide::{Kind, Modifier, Step};

/// Number words up to 9999 ("sechsundneunzig", "zweitausendvierundfünfzig"); larger numbers stay digits.
pub fn number(n: u32) -> String {
    const ONES: [&str; 20] = [
        "null", "eins", "zwei", "drei", "vier", "fünf", "sechs", "sieben", "acht", "neun", "zehn", "elf", "zwölf",
        "dreizehn", "vierzehn", "fünfzehn", "sechzehn", "siebzehn", "achtzehn", "neunzehn",
    ];
    const TENS: [&str; 10] = ["", "", "zwanzig", "dreißig", "vierzig", "fünfzig", "sechzig", "siebzig", "achtzig", "neunzig"];
    // "eins" alone, "ein" in compounds (einundzwanzig, einhundert)
    fn below100(n: u32) -> String {
        match n {
            0..=19 => ONES[n as usize].to_string(),
            _ if n % 10 == 0 => TENS[(n / 10) as usize].to_string(),
            _ => {
                let one = if n % 10 == 1 { "ein" } else { ONES[(n % 10) as usize] };
                format!("{one}und{}", TENS[(n / 10) as usize])
            }
        }
    }
    fn below1000(n: u32) -> String {
        let (h, r) = (n / 100, n % 100);
        let head = match h {
            0 => String::new(),
            1 => "einhundert".to_string(),
            _ => format!("{}hundert", ONES[h as usize]),
        };
        if r == 0 && h > 0 { head } else { head + &below100(r) }
    }
    match n {
        0..=999 => below1000(n),
        1000..=9999 => {
            let (t, r) = (n / 1000, n % 1000);
            let head = if t == 1 { "eintausend".to_string() } else { format!("{}tausend", ONES[t as usize]) };
            if r == 0 { head } else { head + &below1000(r) }
        }
        _ => n.to_string(),
    }
}

fn ordinal(n: u32) -> String {
    match n {
        1 => "erste".into(),
        2 => "zweite".into(),
        3 => "dritte".into(),
        7 => "siebte".into(),
        8 => "achte".into(),
        4..=19 => format!("{}te", number(n)),
        _ => format!("{}ste", number(n)),
    }
}

/// A road number as spoken: "B 11" → "B elf", "A 96" → "A sechsundneunzig", "St 2054" → "Staatsstraße
/// zweitausendvierundfünfzig", "E 52" → "E zweiundfünfzig". Letters of other prefixes are spelled with spaces
/// ("FFB 12" → "F F B zwölf"), so the voice does not read them as a word.
pub fn road_ref(r: &str) -> String {
    r.split(';')
        .next()
        .unwrap_or("")
        .split_whitespace()
        .map(|w| match w {
            "St" => "Staatsstraße".to_string(),
            _ if w.chars().all(|c| c.is_ascii_digit()) => w.parse().map(number).unwrap_or_else(|_| w.to_string()),
            // "B 2R" (Mittlerer Ring) → "B zwei R", "B 15a" → "B fünfzehn a"
            _ if w.starts_with(|c: char| c.is_ascii_digit()) && w.trim_start_matches(|c: char| c.is_ascii_digit()).chars().all(|c| c.is_ascii_alphabetic()) => {
                let letters = w.trim_start_matches(|c: char| c.is_ascii_digit());
                let n: u32 = w[..w.len() - letters.len()].parse().unwrap_or(0);
                format!("{} {}", number(n), letters.chars().map(String::from).collect::<Vec<_>>().join(" "))
            }
            _ if w.chars().count() > 1 && w.chars().all(|c| c.is_uppercase()) => {
                w.chars().map(String::from).collect::<Vec<_>>().join(" ")
            }
            _ => w.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A street name as spoken: abbreviations written out.
pub fn street_name(name: &str) -> String {
    name.split(' ')
        .map(|w| {
            if w == "St." || w.starts_with("St.-") {
                return w.replacen("St.", "Sankt", 1);
            }
            if let Some(stem) = w.strip_suffix("str.") {
                return format!("{stem}straße");
            }
            if let Some(stem) = w.strip_suffix("Str.") {
                return format!("{stem}Straße");
            }
            match w {
                "Pl." => "Platz".into(),
                _ => w.to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Gender {
    /// die (accusative) / der (dative)
    Feminine,
    /// den / dem
    Masculine,
    /// das / dem
    Neuter,
    /// unknown, or the name starts with a preposition or article ("Am Anger", "Zum Moos"): spoken with "Straße" in
    /// front ("auf die Straße Am Anger")
    None,
}

/// Whether a street name starts with a preposition or article ("Am Anger", "Zum Moos", "An der Point"): such a
/// name takes no article of its own ("auf die Straße Am Anger").
pub fn starts_with_preposition(name: &str) -> bool {
    let first = name.split([' ', '-']).next().unwrap_or("").to_lowercase();
    matches!(
        first.as_str(),
        "am" | "an" | "auf" | "im" | "in" | "zum" | "zur" | "beim" | "bei" | "hinter" | "unter" | "über" | "vor"
            | "der" | "die" | "das" | "den" | "dem"
    )
}

fn gender(name: &str) -> Gender {
    if starts_with_preposition(name) {
        return Gender::None;
    }
    const FEM: [&str; 19] = [
        "straße", "autobahn", "gasse", "allee", "chaussee", "brücke", "promenade", "steige", "auffahrt", "zufahrt", "zeile", "achse",
        "leite", "leiten", "halde", "lände", "umgehung", "tangente", "spange",
    ];
    const MASC: [&str; 22] = [
        "platz", "ring", "weg", "damm", "steig", "graben", "markt", "berg", "anger", "wall", "kai", "gürtel", "pfad", "hof",
        "winkel", "bogen", "steg", "hang", "rain", "grund", "tunnel", "kreisel",
    ];
    const NEUT: [&str; 6] = ["feld", "straßl", "gässchen", "gäßchen", "ufer", "eck"];
    let of = |w: &str| {
        let w = w.to_lowercase();
        if FEM.iter().any(|s| w.ends_with(s)) {
            Gender::Feminine
        } else if MASC.iter().any(|s| w.ends_with(s)) {
            Gender::Masculine
        } else if NEUT.iter().any(|s| w.ends_with(s)) {
            Gender::Neuter
        } else {
            Gender::None
        }
    };
    // the last word decides ("Landsberger Straße"), else the first ("Ortsumgehung Garching", "Weg im Esterholz")
    match of(name.rsplit([' ', '-']).next().unwrap_or("")) {
        Gender::None => of(name.split([' ', '-']).next().unwrap_or("")),
        g => g,
    }
}

/// How a road label from the router ("Plinganserstraße (B 11)", "B 11", "→ A 96", "") is spoken after a verb:
/// `acc` = "auf die Plinganserstraße, B elf" (turning onto it), `dat` = "auf der Plinganserstraße, B elf" (driving
/// on it), or "Richtung A sechsundneunzig" for a ramp. Empty when the road has no name.
struct Spoken {
    acc: String,
    dat: String,
}

fn spoken(label: &str) -> Spoken {
    if let Some(t) = label.strip_prefix(crate::guide::TOWARD) {
        let s = format!("Richtung {}", spoken_label(t));
        return Spoken { acc: s.clone(), dat: s };
    }
    if label.is_empty() {
        return Spoken { acc: String::new(), dat: String::new() };
    }
    let (name, r) = split_label(label);
    if name.is_empty() {
        // road numbers: A (Autobahn), B (Bundesstraße), St (Staatsstraße), K (Kreisstraße) are all feminine
        let s = road_ref(r);
        return Spoken { acc: format!("auf die {s}"), dat: format!("auf der {s}") };
    }
    let n = street_name(name);
    let tail = if r.is_empty() { String::new() } else { format!(", {}", road_ref(r)) };
    let (a, d) = match gender(&n) {
        Gender::Feminine => ("die ", "der "),
        Gender::Masculine => ("den ", "dem "),
        Gender::Neuter => ("das ", "dem "),
        Gender::None => ("die Straße ", "der Straße "),
    };
    Spoken { acc: format!("auf {a}{n}{tail}"), dat: format!("auf {d}{n}{tail}") }
}

/// Name and road number of a router label: "Plinganserstraße (B 11)" → ("Plinganserstraße", "B 11"), "B 11" →
/// ("", "B 11"), "Am Anger" → ("Am Anger", "").
fn split_label(label: &str) -> (&str, &str) {
    let (name, r) = match label.rsplit_once(" (") {
        Some((n, r)) if r.ends_with(')') => (n, &r[..r.len() - 1]),
        _ => ("", label),
    };
    // a label without parentheses is a name, unless it looks like a road number ("B 11", "St 2054")
    if name.is_empty() && !is_ref(r) { (r, "") } else { (name, r) }
}

/// Whether the road after a step is the one driven before it: the same name, or without a name the same (first)
/// road number. "Links halten" on the A 96 stays on it; so does a fork from "Garmischer Straße (B 2R)" onto "B 2R".
pub fn stays_on(from: &str, to: &str) -> bool {
    if to.is_empty() || to.starts_with(crate::guide::TOWARD) {
        return false;
    }
    let ((fname, fref), (tname, tref)) = (split_label(from), split_label(to));
    let first = |r: &str| r.split(';').next().unwrap_or("").trim().to_string();
    if tname.is_empty() { !tref.is_empty() && first(tref) == first(fref) } else { tname == fname }
}

/// A label for "Richtung …": name and number as spoken, without article.
fn spoken_label(label: &str) -> String {
    match label.rsplit_once(" (") {
        Some((n, r)) if r.ends_with(')') => format!("{}, {}", street_name(n), road_ref(&r[..r.len() - 1])),
        _ if is_ref(label) => road_ref(label),
        _ => street_name(label),
    }
}

/// "B 11", "St 2054", "A 96;E 52", "MÜ 22": letters, a space, digits.
fn is_ref(s: &str) -> bool {
    let first = s.split(';').next().unwrap_or("");
    let mut parts = first.split(' ');
    matches!((parts.next(), parts.next(), parts.next()), (Some(a), Some(b), None)
        if !a.is_empty() && a.chars().all(|c| c.is_alphabetic()) && a.chars().next().is_some_and(|c| c.is_uppercase())
            && !b.is_empty() && b.chars().all(|c| c.is_ascii_alphanumeric()) && b.chars().next().is_some_and(|c| c.is_ascii_digit()))
}

fn join(verb: &str, road: &str) -> String {
    if road.is_empty() { verb.to_string() } else { format!("{verb} {road}") }
}

/// The phrase for a step, lower case, without timing: `(full, short)`. Full: "links abbiegen auf die
/// Plinganserstraße, B elf". Short, for "Danach …": "links abbiegen". Arrive steps give empty phrases (the app
/// words the destination side itself); depart gives "fahren Sie Richtung Südosten auf der …".
pub fn phrase(st: &Step, compass: &str) -> (String, String) {
    let (full, short) = phrase_plain(st, compass);
    // at a motorway interchange: "am Dreieck München-Süd-West links halten …"
    match st.junction.as_deref() {
        Some(j) if matches!(st.kind, Kind::Fork | Kind::OffRamp) && crate::guide::interchange(j) => (format!("am {j} {full}"), short),
        _ => (full, short),
    }
}

/// The destinations to speak: at most two, without those that repeat the junction's or the road's name ("Lindau und
/// Memmingen").
fn spoken_destinations(st: &Step) -> String {
    let d: Vec<String> = crate::guide::shown_destinations(st).take(2).map(|d| d.1.replace(" / ", " ")).collect();
    d.join(" und ")
}

fn phrase_plain(st: &Step, compass: &str) -> (String, String) {
    use Modifier::*;
    let (kind, m) = (st.kind, st.modifier);
    let mut s = spoken(&st.road);
    let dests = spoken_destinations(st);
    if !dests.is_empty() {
        // a ramp with its road number signposted: "auf die A sechsundneunzig Richtung Lindau"
        if st.road.starts_with(crate::guide::TOWARD) {
            if let Some(r) = st.destination_refs.first() {
                let r = road_ref(r);
                s = Spoken { acc: format!("auf die {r}"), dat: format!("auf der {r}") };
            }
        }
        // an apposition is closed first: "auf die Garmischer Straße, B zwei R, Richtung Messe"
        let add = |x: &str| match x {
            _ if x.starts_with("Richtung ") => format!("{x}, {dests}"),
            "" => format!("Richtung {dests}"),
            _ if x.contains(", ") => format!("{x}, Richtung {dests}"),
            _ => format!("{x} Richtung {dests}"),
        };
        s = Spoken { acc: add(&s.acc), dat: add(&s.dat) };
    }
    let uturn = m == Some(Uturn);
    let short: String = match kind {
        Kind::Depart if uturn => {
            // started facing the other way: turn round first, wherever that is possible
            let go = join(&format!("fahren Sie Richtung {compass}"), &s.dat);
            return (format!("wenn möglich bitte wenden, dann {go}"), "wenn möglich bitte wenden".into());
        }
        Kind::Depart => format!("fahren Sie Richtung {compass}"),
        // the road after a U-turn is the one you came on: no name
        Kind::Uturn if st.dead_end => return ("am Straßenende wenden".into(), "am Straßenende wenden".into()),
        Kind::Uturn => return ("bitte wenden".into(), "bitte wenden".into()),
        Kind::Turn | Kind::Continue if uturn => return ("wenden".into(), "wenden".into()),
        Kind::Turn | Kind::Continue => match m.unwrap_or(Straight) {
            Straight => "geradeaus weiter".into(),
            SlightRight => "leicht rechts abbiegen".into(),
            Right => "rechts abbiegen".into(),
            SharpRight => "scharf rechts abbiegen".into(),
            SlightLeft => "leicht links abbiegen".into(),
            Left => "links abbiegen".into(),
            SharpLeft => "scharf links abbiegen".into(),
            Uturn => unreachable!(),
        },
        Kind::Fork => match m {
            Some(SlightLeft | Left | SharpLeft) => "links halten".into(),
            _ => "rechts halten".into(),
        },
        Kind::OffRamp if st.junction.as_deref().is_some_and(crate::guide::interchange) => {
            let keep = if matches!(m, Some(SlightLeft | Left | SharpLeft)) { "links halten" } else { "rechts halten" };
            if !dests.is_empty() {
                return (signed_keep(keep, st, &dests), keep.into());
            }
            return (join(keep, &s.acc), keep.into());
        }
        Kind::OffRamp if st.exit_ref.is_some() || st.junction.is_some() => {
            // "Ausfahrt dreißig, Germering-Süd, Richtung Gilching"
            let mut head = "Ausfahrt".to_string();
            if let Some(r) = &st.exit_ref {
                head = format!("{head} {}", road_ref(r));
            }
            let short = head.clone();
            if let Some(j) = &st.junction {
                head = if st.exit_ref.is_some() { format!("{head}, {j}") } else { format!("{head} {j}") };
            }
            let to = if !dests.is_empty() {
                format!("Richtung {dests}")
            } else if st.destinations.is_empty() && !st.road.is_empty() {
                format!("Richtung {}", spoken_label(st.road.strip_prefix(crate::guide::TOWARD).unwrap_or(&st.road)))
            } else {
                String::new() // the destinations only repeat the junction's name
            };
            let full = if to.is_empty() { head } else { format!("{head}, {to}") };
            return (full, if st.exit_ref.is_some() { short } else { "die Ausfahrt nehmen".into() });
        }
        Kind::OffRamp => {
            // "die Ausfahrt Richtung Ammerseestraße nehmen", not "die Ausfahrt nehmen auf die Ammerseestraße"
            let to = st.road.strip_prefix(crate::guide::TOWARD).unwrap_or(&st.road);
            if !dests.is_empty() {
                return (verb_last(&format!("die Ausfahrt Richtung {dests}"), "nehmen"), "die Ausfahrt nehmen".into());
            }
            let full = if to.is_empty() { "die Ausfahrt nehmen".into() } else { verb_last(&format!("die Ausfahrt Richtung {}", spoken_label(to)), "nehmen") };
            return (full, "die Ausfahrt nehmen".into());
        }
        Kind::Merge => "auffahren".into(),
        Kind::Roundabout => {
            // "im Kreisverkehr die zweite Ausfahrt auf die Landsberger Straße nehmen"
            let exit = format!("im Kreisverkehr die {} Ausfahrt", ordinal(st.exit.unwrap_or(1)));
            return (verb_last(&join(&exit, &s.acc), "nehmen"), format!("{exit} nehmen"));
        }
        Kind::Arrive => return (String::new(), String::new()),
    };
    // a fork with signposts: the road and its destinations as on the sign, "links halten, A sechsundneunzig Richtung
    // Lindau und Memmingen"
    if kind == Kind::Fork && !dests.is_empty() {
        return (signed_keep(&short, st, &dests), short);
    }
    // keeping to the road: "links halten und auf der A sechsundneunzig bleiben"
    if matches!(kind, Kind::Turn | Kind::Fork) && stays_on(&st.from_road, &st.road) {
        return (format!("{short} und {} bleiben", s.dat), short);
    }
    // onto another road: "links halten und auf die Brudermühlstraße fahren", not "links halten auf die …"
    if kind == Kind::Fork && !st.road.is_empty() && !st.road.starts_with(crate::guide::TOWARD) {
        return (format!("{short} und {}", verb_last(&s.acc, "fahren")), short);
    }
    // driving on a road takes the dative ("weiter auf der …"), turning onto one the accusative ("auf die …")
    let on = match (kind, m) {
        (Kind::Depart, _) | (Kind::Turn | Kind::Continue, Some(Straight) | None) => &s.dat,
        _ => &s.acc,
    };
    (join(&short, on), short)
}

/// "links halten" with the signposts read like the sign, without verb and article: "links halten, A
/// sechsundneunzig Richtung Lindau und Memmingen", "rechts halten, Garmischer Straße, B zwei R, Richtung Messe ICM";
/// a ramp to a named road keeps its "Richtung": "rechts halten Richtung Paul-Henri-Spaak-Straße, Messe ICM".
fn signed_keep(keep: &str, st: &Step, dests: &str) -> String {
    let toward = st.road.strip_prefix(crate::guide::TOWARD);
    let label = match toward {
        Some(t) => match st.destination_refs.first() {
            Some(r) => road_ref(r),
            None if is_ref(t) => road_ref(t),
            None => return format!("{keep} Richtung {}, {dests}", spoken_label(t)),
        },
        None => spoken_label(&st.road),
    };
    match label.as_str() {
        "" => format!("{keep} Richtung {dests}"),
        l if l.contains(", ") => format!("{keep}, {l}, Richtung {dests}"),
        l => format!("{keep}, {l} Richtung {dests}"),
    }
}

/// The lane advice for the announcement before a manoeuvre, counting car lanes only: "die linke Spur benutzen",
/// "die zwei rechten Spuren benutzen", "die mittlere Spur benutzen", "die zweite Spur von links benutzen"; when every
/// lane fits "beide Spuren" / "alle Spuren" (the design's "Ansageplan"). Empty when no lane fits or the lanes to
/// take are not side by side.
pub fn lanes(lanes: &[crate::lanes::Lane]) -> String {
    let ok: Vec<bool> = lanes.iter().filter(|l| l.car).map(|l| l.ok).collect();
    let n = ok.len();
    let (Some(a), Some(b)) = (ok.iter().position(|&x| x), ok.iter().rposition(|&x| x)) else { return String::new() };
    if ok[a..=b].contains(&false) || n < 2 {
        return String::new();
    }
    let k = b - a + 1;
    if k == n {
        return if n == 2 { "beide Spuren".into() } else { "alle Spuren".into() };
    }
    let (right_of, left_of) = (n - 1 - b, a);
    let which = if left_of == 0 {
        if k == 1 { "die linke Spur".to_string() } else { format!("die {} linken Spuren", number(k as u32)) }
    } else if right_of == 0 {
        if k == 1 { "die rechte Spur".to_string() } else { format!("die {} rechten Spuren", number(k as u32)) }
    } else if left_of == right_of {
        if k == 1 { "die mittlere Spur".to_string() } else { format!("die {} mittleren Spuren", number(k as u32)) }
    } else {
        // counted from the nearer edge: "die zweite Spur von rechts", "die zweite und dritte Spur von links"
        let (from, word) = if left_of <= right_of { (left_of + 1, "links") } else { (right_of + 1, "rechts") };
        let (lo, hi) = (from as u32, (from + k - 1) as u32);
        match k {
            1 => format!("die {} Spur von {word}", ordinal(lo)),
            2 => format!("die {} und {} Spur von {word}", ordinal(lo), ordinal(hi)),
            _ => format!("die {} bis {} Spur von {word}", ordinal(lo), ordinal(hi)),
        }
    };
    format!("{which} benutzen")
}

/// Puts the verb at the end, closing an apposition with a comma: "die Ausfahrt Richtung Garmischer Straße, B zwei R,
/// nehmen".
fn verb_last(head: &str, verb: &str) -> String {
    if head.contains(", ") { format!("{head}, {verb}") } else { format!("{head} {verb}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers() {
        let cases = [
            (0, "null"), (1, "eins"), (11, "elf"), (21, "einundzwanzig"), (96, "sechsundneunzig"), (100, "einhundert"),
            (101, "einhunderteins"), (300, "dreihundert"), (999, "neunhundertneunundneunzig"), (1000, "eintausend"),
            (2054, "zweitausendvierundfünfzig"), (12345, "12345"),
        ];
        for (n, w) in cases {
            assert_eq!(number(n), w, "{n}");
        }
        assert_eq!(ordinal(2), "zweite");
        assert_eq!(ordinal(3), "dritte");
        assert_eq!(ordinal(20), "zwanzigste");
    }

    #[test]
    fn refs_and_names() {
        assert_eq!(road_ref("B 11"), "B elf");
        assert_eq!(road_ref("A 96"), "A sechsundneunzig");
        assert_eq!(road_ref("St 2054"), "Staatsstraße zweitausendvierundfünfzig");
        assert_eq!(road_ref("FFB 12"), "F F B zwölf");
        assert_eq!(road_ref("A 96;E 54"), "A sechsundneunzig");
        assert_eq!(road_ref("B 2R"), "B zwei R");
        assert_eq!(road_ref("B 15a"), "B fünfzehn a");
        assert_eq!(street_name("Plinganserstr."), "Plinganserstraße");
        assert_eq!(street_name("St.-Martin-Platz"), "Sankt-Martin-Platz");
        assert_eq!(street_name("Landsberger Str."), "Landsberger Straße");
    }

    fn st(kind: Kind, m: Option<Modifier>, road: &str, exit: Option<u32>) -> Step {
        Step {
            kind,
            modifier: m,
            road: road.into(),
            exit,
            location: crate::P::new(48.0, 11.0),
            at_m: 0.0,
            distance_m: 0.0,
            bearing_before: 0.0,
            bearing_after: 0.0,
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
    fn phrases() {
        let p = |k, m, road: &str, exit| phrase(&st(k, m, road, exit), "Südosten").0;
        assert_eq!(p(Kind::Turn, Some(Modifier::Left), "Plinganserstraße (B 11)", None), "links abbiegen auf die Plinganserstraße, B elf");
        assert_eq!(p(Kind::Turn, Some(Modifier::SlightRight), "Sankt-Martin-Platz (St 2054)", None),
            "leicht rechts abbiegen auf den Sankt-Martin-Platz, Staatsstraße zweitausendvierundfünfzig");
        assert_eq!(p(Kind::Continue, Some(Modifier::Straight), "St 2054", None), "geradeaus weiter auf der Staatsstraße zweitausendvierundfünfzig");
        assert_eq!(p(Kind::Roundabout, None, "→ A 96", Some(1)), "im Kreisverkehr die erste Ausfahrt Richtung A sechsundneunzig nehmen");
        assert_eq!(p(Kind::Turn, Some(Modifier::Right), "", None), "rechts abbiegen");
        assert_eq!(p(Kind::Depart, None, "Saarburgstraße", None), "fahren Sie Richtung Südosten auf der Saarburgstraße");
        assert_eq!(p(Kind::Fork, Some(Modifier::SlightLeft), "→ München", None), "links halten Richtung München");
        assert_eq!(phrase(&st(Kind::Turn, Some(Modifier::Left), "Plinganserstraße", None), "").1, "links abbiegen");
        assert_eq!(p(Kind::Arrive, None, "Staffelseestraße", None), "");
    }

    #[test]
    fn names_without_article() {
        // Penzing said "rechts abbiegen auf Am Anger"
        let p = |k, m, road: &str| phrase(&st(k, m, road, None), "Süden").0;
        assert_eq!(p(Kind::Turn, Some(Modifier::Right), "Am Anger"), "rechts abbiegen auf die Straße Am Anger");
        assert_eq!(p(Kind::Turn, Some(Modifier::Left), "An der Point"), "links abbiegen auf die Straße An der Point");
        assert_eq!(p(Kind::Depart, None, "Zum Moos"), "fahren Sie Richtung Süden auf der Straße Zum Moos");
        assert_eq!(p(Kind::Turn, Some(Modifier::Right), "Moosach"), "rechts abbiegen auf die Straße Moosach");
        assert_eq!(p(Kind::Turn, Some(Modifier::Right), "Sonnenleite"), "rechts abbiegen auf die Sonnenleite");
        assert_eq!(p(Kind::Turn, Some(Modifier::Right), "Kirchenwinkel"), "rechts abbiegen auf den Kirchenwinkel");
        assert_eq!(p(Kind::Turn, Some(Modifier::Right), "Ortsumgehung Garching"), "rechts abbiegen auf die Ortsumgehung Garching");
        assert_eq!(p(Kind::Turn, Some(Modifier::Right), "Weg im Esterholz"), "rechts abbiegen auf den Weg im Esterholz");
        assert_eq!(p(Kind::Turn, Some(Modifier::Left), "Finsinger Feld"), "links abbiegen auf das Finsinger Feld");
        assert_eq!(p(Kind::Turn, Some(Modifier::Left), "MÜ 22"), "links abbiegen auf die M Ü zweiundzwanzig");
    }

    #[test]
    fn exits_put_the_verb_last() {
        // Penzing said "die Ausfahrt nehmen auf die Ammerseestraße"
        let p = |k, road: &str, exit| phrase(&st(k, Some(Modifier::SlightRight), road, exit), "Süden");
        assert_eq!(p(Kind::OffRamp, "Ammerseestraße", None), ("die Ausfahrt Richtung Ammerseestraße nehmen".into(), "die Ausfahrt nehmen".into()));
        assert_eq!(p(Kind::OffRamp, "→ Garmischer Straße (B 2R)", None).0, "die Ausfahrt Richtung Garmischer Straße, B zwei R, nehmen");
        assert_eq!(p(Kind::OffRamp, "", None).0, "die Ausfahrt nehmen");
        assert_eq!(p(Kind::Roundabout, "Landsberger Straße (St 2054)", Some(2)),
            ("im Kreisverkehr die zweite Ausfahrt auf die Landsberger Straße, Staatsstraße zweitausendvierundfünfzig, nehmen".into(),
             "im Kreisverkehr die zweite Ausfahrt nehmen".into()));
        assert_eq!(p(Kind::Roundabout, "", Some(3)).0, "im Kreisverkehr die dritte Ausfahrt nehmen");
    }

    #[test]
    fn staying_on_the_road() {
        let p = |k, m, from: &str, road: &str| {
            let mut s = st(k, Some(m), road, None);
            s.from_road = from.into();
            phrase(&s, "Osten")
        };
        assert_eq!(p(Kind::Fork, Modifier::SlightLeft, "A 96", "A 96"), ("links halten und auf der A sechsundneunzig bleiben".into(), "links halten".into()));
        assert_eq!(p(Kind::Fork, Modifier::SlightLeft, "Garmischer Straße (B 2R)", "B 2R").0, "links halten und auf der B zwei R bleiben");
        assert_eq!(p(Kind::Turn, Modifier::Right, "Hauptstraße", "Hauptstraße").0, "rechts abbiegen und auf der Hauptstraße bleiben");
        assert_eq!(p(Kind::Fork, Modifier::SlightLeft, "B 2R", "Brudermühlstraße (B 2R;B 11)").0, "links halten und auf die Brudermühlstraße, B zwei R, fahren");
        assert_eq!(p(Kind::Fork, Modifier::SlightRight, "A 96", "Lindauer Autobahn").0, "rechts halten und auf die Lindauer Autobahn fahren");
        assert_eq!(p(Kind::Fork, Modifier::SlightRight, "A 96", "→ A 99").0, "rechts halten Richtung A neunundneunzig");
        assert!(stays_on("Plinganserstraße (B 11)", "Plinganserstraße (B 11)"));
        assert!(!stays_on("", "B 11"));
    }

    #[test]
    fn lane_advice() {
        use crate::lanes::Lane;
        let l = |ok: &[u8]| -> String {
            let v: Vec<Lane> = ok.iter().map(|&o| Lane { dirs: vec!["none"], ok: o == 1, use_: None, car: o != 2 }).collect();
            lanes(&v)
        };
        assert_eq!(l(&[1, 0, 0]), "die linke Spur benutzen");
        assert_eq!(l(&[1, 1, 0]), "die zwei linken Spuren benutzen");
        assert_eq!(l(&[0, 0, 1]), "die rechte Spur benutzen");
        assert_eq!(l(&[0, 1, 1, 1]), "die drei rechten Spuren benutzen");
        assert_eq!(l(&[0, 1, 0]), "die mittlere Spur benutzen");
        assert_eq!(l(&[0, 1, 1, 0]), "die zwei mittleren Spuren benutzen");
        assert_eq!(l(&[0, 1, 0, 0]), "die zweite Spur von links benutzen");
        assert_eq!(l(&[0, 0, 1, 0]), "die zweite Spur von rechts benutzen");
        assert_eq!(l(&[0, 1, 1, 0, 0]), "die zweite und dritte Spur von links benutzen");
        assert_eq!(l(&[0, 0, 1, 1, 0]), "die zweite und dritte Spur von rechts benutzen");
        assert_eq!(l(&[1, 1]), "beide Spuren");
        assert_eq!(l(&[1, 1, 1]), "alle Spuren");
        // a bus lane on the right is not counted: the two car lanes both fit
        assert_eq!(l(&[1, 1, 2]), "beide Spuren");
        assert_eq!(l(&[0, 1, 2]), "die rechte Spur benutzen");
        // not side by side, or none: nothing to say
        assert_eq!(l(&[1, 0, 1]), "");
        assert_eq!(l(&[0, 0]), "");
    }

    #[test]
    fn signposts() {
        let sv = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        // an exit with its number, name and destinations: at most two spoken
        let mut s = st(Kind::OffRamp, Some(Modifier::SlightRight), "→ Untere Bahnhofstraße", None);
        (s.exit_ref, s.junction, s.destinations) = (Some("30".into()), Some("Germering-Süd".into()), sv(&["Gilching", "Weßling", "Herrsching"]));
        assert_eq!(phrase(&s, ""), ("Ausfahrt dreißig, Germering-Süd, Richtung Gilching und Weßling".into(), "Ausfahrt dreißig".into()));
        // a destination repeating the junction's name is not spoken; "12a" as words
        (s.exit_ref, s.junction, s.destinations) = (Some("12a".into()), Some("Landsberg-Ost".into()), sv(&["Landsberg am Lech-Ost"]));
        assert_eq!(phrase(&s, "").0, "Ausfahrt zwölf a, Landsberg-Ost");
        // without a number: the destinations replace the road
        (s.exit_ref, s.junction, s.destinations) = (None, None, sv(&["Gilching"]));
        assert_eq!(phrase(&s, "").0, "die Ausfahrt Richtung Gilching nehmen");
        // onto another motorway at an interchange
        let mut s = st(Kind::Fork, Some(Modifier::SlightRight), "→ A 99", None);
        (s.destination_refs, s.destinations) = (sv(&["A 99"]), sv(&["Nürnberg", "Stuttgart", "München-West"]));
        assert_eq!(phrase(&s, "").0, "rechts halten, A neunundneunzig Richtung Nürnberg und Stuttgart");
        s.junction = Some("Dreieck München-Süd-West".into());
        assert_eq!(phrase(&s, ""), ("am Dreieck München-Süd-West rechts halten, A neunundneunzig Richtung Nürnberg und Stuttgart".into(), "rechts halten".into()));
        // keeping to the motorway
        let mut s = st(Kind::Fork, Some(Modifier::SlightLeft), "A 96", None);
        (s.from_road, s.destinations) = ("A 96".into(), sv(&["Lindau", "Memmingen", "Germering-Süd"]));
        assert_eq!(phrase(&s, "").0, "links halten, A sechsundneunzig Richtung Lindau und Memmingen");
        s.junction = Some("Dreieck München-Süd-West".into());
        assert_eq!(phrase(&s, ""), ("am Dreieck München-Süd-West links halten, A sechsundneunzig Richtung Lindau und Memmingen".into(), "links halten".into()));
        // an exit off an interchange's ramp: the motorway it leads to, like the sign
        let mut s = st(Kind::OffRamp, Some(Modifier::SlightRight), "→ A 92", None);
        (s.junction, s.destinations) = (Some("Kreuz Neufahrn".into()), sv(&["Stuttgart", "Deggendorf", "Passau"]));
        assert_eq!(phrase(&s, "").0, "am Kreuz Neufahrn rechts halten, A zweiundneunzig Richtung Stuttgart und Deggendorf");
        // a fork onto a named road: name and number, then the destinations
        let mut s = st(Kind::Fork, Some(Modifier::SlightLeft), "McGraw-Graben (B 13)", None);
        s.destinations = sv(&["Salzburg", "Passau", "Nürnberg"]);
        assert_eq!(phrase(&s, "").0, "links halten, McGraw-Graben, B dreizehn, Richtung Salzburg und Passau");
        // a ramp to a named road keeps its "Richtung"
        let mut s = st(Kind::Fork, Some(Modifier::SlightRight), "→ Paul-Henri-Spaak-Straße (Ms 18)", None);
        s.destinations = sv(&["Messe / ICM"]);
        assert_eq!(phrase(&s, "").0, "rechts halten Richtung Paul-Henri-Spaak-Straße, Ms achtzehn, Messe ICM");
        // a repeat of the junction's name is left out of the speech too
        let mut s = st(Kind::OffRamp, Some(Modifier::SlightRight), "→ B 301", None);
        (s.exit_ref, s.junction, s.destinations) = (Some("7".into()), Some("Freising-Mitte".into()), sv(&["Freising-Mitte", "Freising"]));
        assert_eq!(phrase(&s, "").0, "Ausfahrt sieben, Freising-Mitte");
        // an apposition is closed before the destinations
        let mut s = st(Kind::Merge, Some(Modifier::Straight), "Garmischer Straße (B 2R)", None);
        s.destinations = sv(&["Messe / ICM"]);
        assert_eq!(phrase(&s, "").0, "auffahren auf die Garmischer Straße, B zwei R, Richtung Messe ICM");
    }

    #[test]
    fn turning_round() {
        let mut s = st(Kind::Uturn, Some(Modifier::Uturn), "Staffelseestraße", None);
        s.dead_end = true;
        assert_eq!(phrase(&s, ""), ("am Straßenende wenden".into(), "am Straßenende wenden".into()));
        s.dead_end = false;
        assert_eq!(phrase(&s, "").0, "bitte wenden");
        // two quick left turns through a gap in the central reservation
        assert_eq!(phrase(&st(Kind::Turn, Some(Modifier::Uturn), "Leopoldstraße", None), "").0, "wenden");
        // the route starts facing the other way
        let d = st(Kind::Depart, Some(Modifier::Uturn), "Saarburgstraße", None);
        assert_eq!(phrase(&d, "Nordwesten"),
            ("wenn möglich bitte wenden, dann fahren Sie Richtung Nordwesten auf der Saarburgstraße".into(), "wenn möglich bitte wenden".into()));
    }
}
