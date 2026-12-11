//! German text for speech: the phrase the app speaks for a step, with road numbers as words ("B 11" → "B elf"),
//! abbreviations expanded ("Str." → "Straße", "St." → "Sankt") and the article chosen from the name's ending
//! ("auf die …straße", "auf den …platz"; unknown: no article). The app puts the timing in front ("In 300 Metern",
//! "Jetzt") and starts the sentence with a capital letter.

use crate::guide::{Kind, Modifier};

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
            _ if w.len() > 1 && w.chars().all(|c| c.is_ascii_uppercase()) => {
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
    /// no article: unknown, or the name starts with a preposition or article ("Am Anger", "Zum Moos")
    None,
}

fn gender(name: &str) -> Gender {
    let first = name.split([' ', '-']).next().unwrap_or("").to_lowercase();
    if matches!(
        first.as_str(),
        "am" | "an" | "auf" | "im" | "in" | "zum" | "zur" | "beim" | "bei" | "hinter" | "unter" | "über" | "vor"
            | "der" | "die" | "das" | "den" | "dem"
    ) {
        return Gender::None;
    }
    let last = name.rsplit([' ', '-']).next().unwrap_or("").to_lowercase();
    const FEM: [&str; 10] = ["straße", "gasse", "allee", "chaussee", "brücke", "promenade", "steige", "auffahrt", "zeile", "achse"];
    const MASC: [&str; 14] = [
        "platz", "ring", "weg", "damm", "steig", "graben", "markt", "berg", "anger", "wall", "kai", "gürtel", "pfad", "hof",
    ];
    if FEM.iter().any(|s| last.ends_with(s)) {
        Gender::Feminine
    } else if MASC.iter().any(|s| last.ends_with(s)) {
        Gender::Masculine
    } else {
        Gender::None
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
    let (name, r) = match label.rsplit_once(" (") {
        Some((n, r)) if r.ends_with(')') => (n, &r[..r.len() - 1]),
        _ => ("", label),
    };
    // a label without parentheses is a name, unless it looks like a road number ("B 11", "St 2054")
    let (name, r) = if name.is_empty() && !is_ref(r) { (r, "") } else { (name, r) };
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
        Gender::None => ("", ""),
    };
    Spoken { acc: format!("auf {a}{n}{tail}"), dat: format!("auf {d}{n}{tail}") }
}

/// A label for "Richtung …": name and number as spoken, without article.
fn spoken_label(label: &str) -> String {
    match label.rsplit_once(" (") {
        Some((n, r)) if r.ends_with(')') => format!("{}, {}", street_name(n), road_ref(&r[..r.len() - 1])),
        _ if is_ref(label) => road_ref(label),
        _ => street_name(label),
    }
}

/// "B 11", "St 2054", "A 96;E 52": letters, a space, digits.
fn is_ref(s: &str) -> bool {
    let first = s.split(';').next().unwrap_or("");
    let mut parts = first.split(' ');
    matches!((parts.next(), parts.next(), parts.next()), (Some(a), Some(b), None)
        if !a.is_empty() && a.chars().all(|c| c.is_ascii_alphabetic()) && a.chars().next().is_some_and(|c| c.is_ascii_uppercase())
            && !b.is_empty() && b.chars().all(|c| c.is_ascii_alphanumeric()) && b.chars().next().is_some_and(|c| c.is_ascii_digit()))
}

fn join(verb: &str, road: &str) -> String {
    if road.is_empty() { verb.to_string() } else { format!("{verb} {road}") }
}

/// The phrase for a step, lower case, without timing: `(full, short)`. Full: "links abbiegen auf die
/// Plinganserstraße, B elf". Short, for "Danach …": "links abbiegen". Arrive steps give empty phrases (the app
/// words the destination side itself); depart gives "fahren Sie Richtung Südosten auf der …".
pub fn phrase(kind: Kind, m: Option<Modifier>, road: &str, exit: Option<u32>, compass: &str) -> (String, String) {
    use Modifier::*;
    let s = spoken(road);
    let short = match kind {
        Kind::Depart => format!("fahren Sie Richtung {compass}"),
        Kind::Turn | Kind::Continue => match m.unwrap_or(Straight) {
            Straight => "geradeaus weiter".into(),
            SlightRight => "leicht rechts abbiegen".into(),
            Right => "rechts abbiegen".into(),
            SharpRight => "scharf rechts abbiegen".into(),
            SlightLeft => "leicht links abbiegen".into(),
            Left => "links abbiegen".into(),
            SharpLeft => "scharf links abbiegen".into(),
            Uturn => "wenden".into(),
        },
        Kind::Fork => match m {
            Some(SlightLeft | Left | SharpLeft) => "links halten".into(),
            _ => "rechts halten".into(),
        },
        Kind::OffRamp => "die Ausfahrt nehmen".into(),
        Kind::Merge => "auffahren".into(),
        Kind::Uturn => "bitte wenden".into(),
        Kind::Roundabout => format!("im Kreisverkehr die {} Ausfahrt nehmen", ordinal(exit.unwrap_or(1))),
        Kind::Arrive => return (String::new(), String::new()),
    };
    // driving on a road takes the dative ("weiter auf der …"), turning onto one the accusative ("auf die …")
    let on = match (kind, m) {
        (Kind::Depart, _) | (Kind::Turn | Kind::Continue, Some(Straight) | None) => &s.dat,
        _ => &s.acc,
    };
    (join(&short, on), short)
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
        assert_eq!(street_name("Plinganserstr."), "Plinganserstraße");
        assert_eq!(street_name("St.-Martin-Platz"), "Sankt-Martin-Platz");
        assert_eq!(street_name("Landsberger Str."), "Landsberger Straße");
    }

    #[test]
    fn phrases() {
        let p = |k, m, road: &str, exit| phrase(k, m, road, exit, "Südosten").0;
        assert_eq!(p(Kind::Turn, Some(Modifier::Left), "Plinganserstraße (B 11)", None), "links abbiegen auf die Plinganserstraße, B elf");
        assert_eq!(p(Kind::Turn, Some(Modifier::SlightRight), "Sankt-Martin-Platz (St 2054)", None),
            "leicht rechts abbiegen auf den Sankt-Martin-Platz, Staatsstraße zweitausendvierundfünfzig");
        assert_eq!(p(Kind::Continue, Some(Modifier::Straight), "St 2054", None), "geradeaus weiter auf der Staatsstraße zweitausendvierundfünfzig");
        assert_eq!(p(Kind::Roundabout, None, "→ A 96", Some(1)), "im Kreisverkehr die erste Ausfahrt nehmen Richtung A sechsundneunzig");
        assert_eq!(p(Kind::Turn, Some(Modifier::Right), "Am Anger", None), "rechts abbiegen auf Am Anger");
        assert_eq!(p(Kind::Turn, Some(Modifier::Right), "Moosach", None), "rechts abbiegen auf Moosach");
        assert_eq!(p(Kind::Turn, Some(Modifier::Right), "", None), "rechts abbiegen");
        assert_eq!(p(Kind::Depart, None, "Untermühlhauser Straße", None), "fahren Sie Richtung Südosten auf der Untermühlhauser Straße");
        assert_eq!(p(Kind::Fork, Some(Modifier::SlightLeft), "→ München", None), "links halten Richtung München");
        assert_eq!(phrase(Kind::Turn, Some(Modifier::Left), "Plinganserstraße", None, "").1, "links abbiegen");
        assert_eq!(p(Kind::Arrive, None, "Staffelseestraße", None), "");
    }
}
