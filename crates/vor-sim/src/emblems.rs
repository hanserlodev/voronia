//! Native Coat of Arms (emblem) generator — Rust port of FMG `src/generators/emblems/*`.
//!
//! Produces Armoria-compatible JSON payloads (`t1`, `shield`, `division`, `ordinaries`,
//! `charges`) using Voronia's deterministic [`Alea`] PRNG.

use serde_json::{json, Map, Value};
use vor_core::entities::culture::CultureType;
use vor_core::World;

use crate::rng::Alea;

/// All 43 FMG / Armoria shield shapes.
pub const ALL_SHIELDS: &[&str] = &[
    // Basic (3)
    "heater",
    "spanish",
    "french",
    // Regional (5)
    "horsehead",
    "horsehead2",
    "polish",
    "hessen",
    "swiss",
    // Historical (6)
    "boeotian",
    "roman",
    "kite",
    "oldFrench",
    "renaissance",
    "baroque",
    // Specific (4)
    "targe",
    "targe2",
    "pavise",
    "wedged",
    // Banner (7)
    "flag",
    "pennon",
    "guidon",
    "banner",
    "dovetail",
    "gonfalon",
    "pennant",
    // Simple (6)
    "round",
    "oval",
    "vesicaPiscis",
    "square",
    "diamond",
    "no",
    // Fantasy (5)
    "fantasy1",
    "fantasy2",
    "fantasy3",
    "fantasy4",
    "fantasy5",
    // Middle-Earth (7)
    "noldor",
    "gondor",
    "easterling",
    "erebor",
    "ironHills",
    "urukHai",
    "moriaOrc",
];

// ---- Weighted selection helper ----

fn rw<'a>(rng: &mut Alea, table: &[(&'a str, u32)]) -> &'a str {
    let total: u32 = table.iter().map(|(_, w)| *w).sum();
    if total == 0 {
        return table.first().map(|(k, _)| *k).unwrap_or("");
    }
    let mut pick = (rng.next_f64() * total as f64).floor() as u32;
    if pick >= total {
        pick = total - 1;
    }
    for &(key, weight) in table {
        if weight == 0 {
            continue;
        }
        if pick < weight {
            return key;
        }
        pick -= weight;
    }
    table.last().map(|(k, _)| *k).unwrap_or("")
}

// ---- Shields ----

const SHIELD_TYPE_WEIGHTS: &[(&str, u32)] = &[
    ("basic", 10),
    ("regional", 2),
    ("historical", 1),
    ("specific", 1),
    ("banner", 1),
    ("simple", 2),
    ("fantasy", 1),
];

const SHIELDS_BASIC: &[(&str, u32)] = &[("heater", 12), ("spanish", 6), ("french", 1)];
const SHIELDS_REGIONAL: &[(&str, u32)] = &[
    ("horsehead", 1),
    ("horsehead2", 1),
    ("polish", 1),
    ("hessen", 1),
    ("swiss", 1),
];
const SHIELDS_HISTORICAL: &[(&str, u32)] = &[
    ("boeotian", 1),
    ("roman", 2),
    ("kite", 1),
    ("oldFrench", 5),
    ("renaissance", 2),
    ("baroque", 2),
];
const SHIELDS_SPECIFIC: &[(&str, u32)] = &[("targe", 1), ("pavise", 5), ("wedged", 10)];
const SHIELDS_BANNER: &[(&str, u32)] = &[("flag", 1), ("dovetail", 1), ("gonfalon", 5)];
const SHIELDS_SIMPLE: &[(&str, u32)] = &[
    ("round", 12),
    ("oval", 6),
    ("vesicaPiscis", 1),
    ("square", 1),
    ("diamond", 2),
];
const SHIELDS_FANTASY: &[(&str, u32)] = &[
    ("fantasy1", 2),
    ("fantasy2", 2),
    ("fantasy3", 1),
    ("fantasy4", 1),
    ("fantasy5", 3),
];

/// Selects a weighted random shield shape following FMG's `shields` table.
pub fn pick_shield(rng: &mut Alea) -> &'static str {
    match rw(rng, SHIELD_TYPE_WEIGHTS) {
        "regional" => rw(rng, SHIELDS_REGIONAL),
        "historical" => rw(rng, SHIELDS_HISTORICAL),
        "specific" => rw(rng, SHIELDS_SPECIFIC),
        "banner" => rw(rng, SHIELDS_BANNER),
        "simple" => rw(rng, SHIELDS_SIMPLE),
        "fantasy" => rw(rng, SHIELDS_FANTASY),
        _ => rw(rng, SHIELDS_BASIC),
    }
}

// ---- Tinctures & patterns ----

const METALS: &[(&str, u32)] = &[("argent", 3), ("or", 2)];
const COLOURS: &[(&str, u32)] = &[
    ("gules", 5),
    ("azure", 4),
    ("sable", 3),
    ("purpure", 3),
    ("vert", 2),
];
const STAINS: &[(&str, u32)] = &[("murrey", 1), ("sanguine", 1), ("tenné", 1)];

const PATTERNS: &[(&str, u32)] = &[
    ("semy", 8),
    ("ermine", 6),
    ("vair", 4),
    ("counterVair", 1),
    ("vairInPale", 1),
    ("vairEnPointe", 2),
    ("vairAncien", 2),
    ("potent", 2),
    ("counterPotent", 1),
    ("potentInPale", 1),
    ("potentEnPointe", 1),
    ("chequy", 8),
    ("lozengy", 5),
    ("fusily", 2),
    ("pally", 8),
    ("barry", 10),
    ("gemelles", 1),
    ("bendy", 8),
    ("bendySinister", 4),
    ("palyBendy", 2),
    ("barryBendy", 1),
    ("pappellony", 2),
    ("pappellony2", 3),
    ("scaly", 1),
    ("plumetty", 1),
    ("masoned", 6),
    ("fretty", 3),
    ("grillage", 1),
    ("chainy", 1),
    ("maily", 2),
    ("honeycombed", 1),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum TinctureElement {
    Field,
    Division,
    Charge,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TinctureKind {
    Metal,
    Colour,
    Stain,
    Pattern,
}

fn tincture_kind(t: &str) -> TinctureKind {
    let base = t.split('-').nth(1).unwrap_or(t);
    if METALS.iter().any(|(m, _)| *m == base) {
        TinctureKind::Metal
    } else if COLOURS.iter().any(|(c, _)| *c == base) {
        TinctureKind::Colour
    } else if STAINS.iter().any(|(s, _)| *s == base) {
        TinctureKind::Stain
    } else {
        TinctureKind::Pattern
    }
}

fn pick_tincture_of_kind(rng: &mut Alea, kind: TinctureKind) -> &'static str {
    match kind {
        TinctureKind::Metal => rw(rng, METALS),
        TinctureKind::Colour => rw(rng, COLOURS),
        TinctureKind::Stain => rw(rng, STAINS),
        TinctureKind::Pattern => rw(rng, PATTERNS),
    }
}

fn replace_tincture(rng: &mut Alea, t: &str) -> &'static str {
    let kind = tincture_kind(t);
    for _ in 0..16 {
        let candidate = pick_tincture_of_kind(rng, kind);
        if candidate != t {
            return candidate;
        }
    }
    pick_tincture_of_kind(rng, kind)
}

fn define_pattern(
    rng: &mut Alea,
    pattern: &str,
    element: TinctureElement,
    used_tinctures: &mut Vec<String>,
) -> String {
    let size = if rng.p(0.1) {
        "-small"
    } else if rng.p(0.1) {
        "-smaller"
    } else if rng.p(0.01) {
        "-big"
    } else if rng.p(0.005) {
        "-smallest"
    } else {
        ""
    };

    let mut pattern_name = pattern.to_string();
    let mut t1: Option<&'static str> = None;
    let mut t2: Option<&'static str> = None;

    if matches!(pattern, "vair" | "vairInPale" | "vairEnPointe") && rng.p(0.5) {
        t1 = Some("azure");
        t2 = Some("argent");
    } else if pattern == "ermine" && rng.p(0.8) {
        t1 = Some("argent");
        t2 = Some("sable");
    } else if pattern == "pappellony" {
        if rng.p(0.2) {
            t1 = Some("gules");
            t2 = Some("or");
        } else if rng.p(0.2) {
            t1 = Some("argent");
            t2 = Some("sable");
        } else if rng.p(0.2) {
            t1 = Some("azure");
            t2 = Some("argent");
        }
    } else if pattern == "masoned" {
        if rng.p(0.3) {
            t1 = Some("gules");
            t2 = Some("argent");
        } else if rng.p(0.3) {
            t1 = Some("argent");
            t2 = Some("sable");
        } else if rng.p(0.1) {
            t1 = Some("or");
            t2 = Some("sable");
        }
    } else if pattern == "fretty" {
        if rng.p(0.35) {
            t1 = Some("argent");
            t2 = Some("gules");
        } else if rng.p(0.25) {
            t1 = Some("sable");
            t2 = Some("or");
        } else if rng.p(0.15) {
            t1 = Some("gules");
            t2 = Some("argent");
        }
    } else if pattern == "semy" {
        let semy_charge = select_semy_charge(rng);
        pattern_name = format!("semy_of_{semy_charge}");
    }

    let (mut c1, mut c2) = match (t1, t2) {
        (Some(a), Some(b)) => (a, b),
        _ => {
            if rng.p(0.7) {
                (rw(rng, METALS), rw(rng, COLOURS))
            } else {
                (rw(rng, COLOURS), rw(rng, METALS))
            }
        }
    };

    if element == TinctureElement::Division {
        if used_tinctures.iter().any(|u| u == c1) {
            c1 = replace_tincture(rng, c1);
        }
        if used_tinctures.iter().any(|u| u == c2) {
            c2 = replace_tincture(rng, c2);
        }
    }

    used_tinctures.push(c1.to_string());
    used_tinctures.push(c2.to_string());
    format!("{pattern_name}-{c1}-{c2}{size}")
}

fn get_tincture(
    rng: &mut Alea,
    element: TinctureElement,
    used_tinctures: &mut Vec<String>,
    rot: Option<&str>,
) -> String {
    let base = rot.map(|r| r.split('-').nth(1).unwrap_or(r));
    let stain_w = match element {
        TinctureElement::Field | TinctureElement::Division => u32::from(rng.p(0.03)),
        TinctureElement::Charge => u32::from(rng.p(0.05)),
    };
    let weights: &[(&str, u32)] = match element {
        TinctureElement::Field => &[
            ("metals", 3),
            ("colours", 4),
            ("stains", stain_w),
            ("patterns", 1),
        ],
        TinctureElement::Division => &[
            ("metals", 5),
            ("colours", 8),
            ("stains", stain_w),
            ("patterns", 1),
        ],
        TinctureElement::Charge => &[
            ("metals", 2),
            ("colours", 3),
            ("stains", stain_w),
            ("patterns", 0),
        ],
    };

    let mut kind = match rw(rng, weights) {
        "metals" => TinctureKind::Metal,
        "colours" => TinctureKind::Colour,
        "stains" => TinctureKind::Stain,
        _ => TinctureKind::Pattern,
    };

    // Follow Rule of Tincture (metal on colour / colour on metal)
    if let Some(b) = base {
        if kind != TinctureKind::Pattern {
            kind = if tincture_kind(b) == TinctureKind::Metal {
                TinctureKind::Colour
            } else {
                TinctureKind::Metal
            };
        }
    }
    if kind == TinctureKind::Metal
        && used_tinctures.iter().any(|u| u == "or")
        && used_tinctures.iter().any(|u| u == "argent")
    {
        kind = TinctureKind::Colour;
    }

    let mut tincture = pick_tincture_of_kind(rng, kind);
    for _ in 0..24 {
        let clashes_base = base.is_some_and(|b| b == tincture);
        let clashes_used = used_tinctures.iter().any(|u| u == tincture);
        if !clashes_base && !clashes_used {
            break;
        }
        tincture = pick_tincture_of_kind(rng, kind);
    }

    if kind != TinctureKind::Pattern && element != TinctureElement::Charge {
        used_tinctures.push(tincture.to_string());
    }

    if kind == TinctureKind::Pattern {
        define_pattern(rng, tincture, element, used_tinctures)
    } else {
        tincture.to_string()
    }
}

// ---- Divisions & Lines ----

const DIVISIONS: &[(&str, u32)] = &[
    ("perPale", 5),
    ("perFess", 5),
    ("perBend", 2),
    ("perBendSinister", 1),
    ("perChevron", 1),
    ("perChevronReversed", 1),
    ("perCross", 5),
    ("perPile", 1),
    ("perSaltire", 1),
    ("gyronny", 1),
    ("chevronny", 1),
];

const LINE_WEIGHTS: &[(&str, u32)] = &[
    ("straight", 50),
    ("wavy", 8),
    ("engrailed", 4),
    ("invecked", 3),
    ("rayonne", 3),
    ("embattled", 1),
    ("raguly", 1),
    ("urdy", 1),
    ("dancetty", 1),
    ("indented", 2),
    ("dentilly", 1),
    ("bevilled", 1),
    ("angled", 1),
    ("flechy", 1),
    ("barby", 1),
    ("enclavy", 1),
    ("escartely", 1),
    ("arched", 2),
    ("archedReversed", 1),
    ("nowy", 1),
    ("nowyReversed", 1),
    ("embattledGhibellin", 1),
    ("embattledNotched", 1),
    ("embattledGrady", 1),
    ("dovetailedIndented", 1),
    ("dovetailed", 1),
    ("potenty", 1),
    ("potentyDexter", 1),
    ("potentySinister", 1),
    ("nebuly", 2),
    ("seaWaves", 1),
    ("dragonTeeth", 1),
    ("firTrees", 1),
];

const PER_CROSS_LINES: &[(&str, u32)] = &[
    ("straight", 20),
    ("wavy", 5),
    ("engrailed", 4),
    ("invecked", 3),
    ("rayonne", 1),
    ("embattled", 1),
    ("raguly", 1),
    ("urdy", 1),
    ("indented", 2),
    ("dentilly", 1),
    ("bevilled", 1),
    ("angled", 1),
    ("embattledGhibellin", 1),
    ("embattledGrady", 1),
    ("dovetailedIndented", 1),
    ("dovetailed", 1),
    ("potenty", 1),
    ("potentyDexter", 1),
    ("potentySinister", 1),
    ("nebuly", 1),
];

fn division_supports_line(division: &str) -> bool {
    matches!(
        division,
        "perPale"
            | "perFess"
            | "perBend"
            | "perBendSinister"
            | "perChevron"
            | "perChevronReversed"
            | "perCross"
            | "perPile"
    )
}

// ---- Ordinaries ----

const ORDINARIES_LINED: &[(&str, u32)] = &[
    ("pale", 7),
    ("fess", 5),
    ("bend", 3),
    ("bendSinister", 2),
    ("chief", 5),
    ("bar", 2),
    ("gemelle", 1),
    ("fessCotissed", 1),
    ("fessDoubleCotissed", 1),
    ("bendlet", 2),
    ("bendletSinister", 1),
    ("terrace", 3),
    ("cross", 6),
    ("crossParted", 1),
    ("saltire", 2),
    ("saltireParted", 1),
];

const ORDINARIES_STRAIGHT: &[(&str, u32)] = &[
    ("bordure", 8),
    ("orle", 4),
    ("mount", 1),
    ("point", 2),
    ("flaunches", 1),
    ("gore", 1),
    ("gyron", 1),
    ("quarter", 1),
    ("canton", 2),
    ("pall", 3),
    ("pallReversed", 2),
    ("chevron", 4),
    ("chevronReversed", 3),
    ("pile", 2),
    ("pileInBend", 2),
    ("pileInBendSinister", 1),
    ("piles", 1),
    ("pilesInPoint", 2),
    ("label", 1),
];

fn ordinary_positions_on(ord: &str) -> Option<&'static [(&'static str, u32)]> {
    match ord {
        "bar" => Some(&[("defdefdef", 1)]),
        "bend" => Some(&[("ee", 2), ("jo", 1), ("joe", 1)]),
        "bendSinister" => Some(&[("ee", 1), ("lm", 1), ("lem", 4)]),
        "bendlet" => Some(&[("joejoejoe", 1)]),
        "bendletSinister" => Some(&[("lemlemlem", 1)]),
        "bordure" => Some(&[("ABCDEFGHIJKL", 1)]),
        "canton" => Some(&[("yyyy", 1)]),
        "chevron" => Some(&[("ach", 3), ("hhh", 1)]),
        "chief" => Some(&[("abc", 5), ("bbb", 1)]),
        "cross" => Some(&[("eeee", 1), ("behdfbehdf", 3), ("behbehbeh", 2)]),
        "crossParted" | "saltireParted" => Some(&[("e", 5), ("ee", 1)]),
        "fess" | "fessCotissed" => Some(&[("ee", 1), ("def", 3)]),
        "fessDoubleCotissed" => Some(&[("ee", 1), ("defdef", 3)]),
        "pale" => Some(&[("ee", 12), ("beh", 10), ("kn", 3), ("bb", 1)]),
        "pall" => Some(&[("ee", 1), ("jleh", 5), ("jlhh", 3)]),
        "pallReversed" => Some(&[("ee", 1), ("bemo", 5)]),
        "pile" => Some(&[("bbb", 1)]),
        "pileInBend" => Some(&[("eeee", 1), ("eeoo", 1)]),
        "pileInBendSinister" => Some(&[("eeee", 1), ("eemm", 1)]),
        "quarter" => Some(&[("jjj", 1)]),
        "saltire" => Some(&[("ee", 5), ("jlemo", 1)]),
        _ => None,
    }
}

fn ordinary_positions_off(ord: &str) -> Option<&'static [(&'static str, u32)]> {
    match ord {
        "bar" => Some(&[
            ("abc", 2),
            ("abcgzi", 1),
            ("jlh", 5),
            ("bgi", 2),
            ("ach", 1),
        ]),
        "bend" | "bendlet" => Some(&[("ccg", 2), ("ccc", 1)]),
        "bendSinister" | "bendletSinister" => Some(&[("aai", 2), ("aaa", 1)]),
        "bordure" => Some(&[("e", 4), ("jleh", 2), ("kenken", 1), ("peqpeq", 1)]),
        "canton" => Some(&[("e", 5), ("beh", 1), ("def", 1), ("bdefh", 1), ("kn", 1)]),
        "chevronReversed" => Some(&[("bbb", 1)]),
        "chief" => Some(&[("emo", 2), ("emoz", 1), ("ez", 2)]),
        "cross" => Some(&[("acgi", 1)]),
        "fess" => Some(&[("abc", 3), ("abcz", 1)]),
        "flaunches" => Some(&[("e", 3), ("kn", 1), ("beh", 3)]),
        "gemelle" => Some(&[("abc", 1)]),
        "gyron" => Some(&[("bh", 1)]),
        "label" => Some(&[
            ("defgzi", 2),
            ("eh", 3),
            ("defdefhmo", 1),
            ("egiegi", 1),
            ("pqn", 5),
        ]),
        "mount" | "terrace" => Some(&[("e", 5), ("def", 1), ("bdf", 3)]),
        "orle" => Some(&[("e", 4), ("jleh", 1), ("kenken", 1), ("peqpeq", 1)]),
        "pale" => Some(&[("yyy", 1)]),
        "pall" => Some(&[("BCKFEILGJbdmfo", 1)]),
        "pallReversed" => Some(&[("aczac", 1)]),
        "pile" => Some(&[("acdfgi", 1), ("acac", 1)]),
        "pileInBend" => Some(&[("cg", 1)]),
        "pileInBendSinister" => Some(&[("ai", 1)]),
        "point" => Some(&[("e", 2), ("def", 1), ("bdf", 3), ("acbdef", 1)]),
        "quarter" => Some(&[("e", 1)]),
        _ => None,
    }
}

// ---- Positions ----

const POS_CONVENTIONAL: &[(&str, u32)] = &[
    ("e", 20),
    ("abcdefgzi", 3),
    ("beh", 3),
    ("behdf", 2),
    ("acegi", 1),
    ("kn", 3),
    ("bhdf", 1),
    ("jeo", 1),
    ("abc", 3),
    ("jln", 6),
    ("jlh", 3),
    ("kmo", 2),
    ("jleh", 1),
    ("def", 3),
    ("abcpqh", 4),
    ("ABCDEFGHIJKL", 1),
];

const POS_COMPLEX: &[(&str, u32)] = &[
    ("e", 40),
    ("beh", 1),
    ("kn", 1),
    ("jeo", 1),
    ("abc", 2),
    ("jln", 7),
    ("jlh", 2),
    ("def", 1),
    ("abcpqh", 1),
];

fn division_positions(div: &str) -> Option<&'static [(&'static str, u32)]> {
    match div {
        "perPale" => Some(&[
            ("e", 15),
            ("pq", 5),
            ("jo", 2),
            ("jl", 2),
            ("ABCDEFGHIJKL", 1),
        ]),
        "perFess" => Some(&[
            ("e", 12),
            ("kn", 4),
            ("jkl", 2),
            ("gizgiz", 1),
            ("jlh", 3),
            ("kmo", 1),
            ("ABCDEFGHIJKL", 1),
        ]),
        "perBend" => Some(&[("e", 5), ("lm", 5), ("bcfdgh", 1)]),
        "perBendSinister" => Some(&[("e", 1), ("jo", 1)]),
        "perCross" => Some(&[("e", 4), ("jlmo", 1), ("j", 1), ("jo", 2), ("jl", 1)]),
        "perChevron" => Some(&[("e", 1), ("jlh", 1), ("dfk", 1), ("dfbh", 2), ("bdefh", 1)]),
        "perChevronReversed" => {
            Some(&[("e", 1), ("mok", 2), ("dfh", 2), ("dfbh", 1), ("bdefh", 1)])
        }
        "perSaltire" => Some(&[
            ("bhdf", 8),
            ("e", 3),
            ("abcdefgzi", 1),
            ("bh", 1),
            ("df", 1),
            ("ABCDEFGHIJKL", 1),
        ]),
        "perPile" => Some(&[
            ("ee", 3),
            ("be", 2),
            ("abceh", 1),
            ("abcabc", 1),
            ("jleh", 1),
        ]),
        _ => None,
    }
}

// ---- Charges (all verified against assets/charges/*.svg) ----

const CHARGE_TYPES_MULTI: &[(&str, u32)] = &[
    ("conventional", 33),
    ("crosses", 13),
    ("beasts", 7),
    ("beastHeads", 3),
    ("birds", 3),
    ("reptiles", 2),
    ("bugs", 2),
    ("fishes", 1),
    ("molluscs", 1),
    ("plants", 3),
    ("fantastic", 5),
    ("agriculture", 2),
    ("arms", 5),
    ("bodyparts", 2),
    ("people", 2),
    ("architecture", 3),
    ("seafaring", 3),
    ("tools", 3),
    ("miscellaneous", 5),
    ("inescutcheon", 3),
];

const CHARGE_TYPES_SINGLE: &[(&str, u32)] = &[
    ("conventional", 10),
    ("crosses", 8),
    ("beasts", 7),
    ("beastHeads", 3),
    ("birds", 3),
    ("reptiles", 2),
    ("bugs", 2),
    ("fishes", 1),
    ("molluscs", 1),
    ("plants", 3),
    ("fantastic", 5),
    ("agriculture", 2),
    ("arms", 5),
    ("bodyparts", 2),
    ("people", 2),
    ("architecture", 3),
    ("seafaring", 3),
    ("tools", 3),
    ("miscellaneous", 5),
    ("inescutcheon", 1),
];

const CHARGES_CONVENTIONAL: &[(&str, u32)] = &[
    ("annulet", 4),
    ("billet", 5),
    ("carreau", 1),
    ("comet", 1),
    ("compassRose", 1),
    ("crescent", 5),
    ("estoile", 1),
    ("fleurDeLis", 6),
    ("fountain", 1),
    ("fusil", 4),
    ("gear", 1),
    ("goutte", 4),
    ("heart", 4),
    ("lozenge", 2),
    ("lozengeFaceted", 3),
    ("lozengePloye", 1),
    ("mascle", 4),
    ("moonInCrescent", 1),
    ("mullet", 5),
    ("mullet10", 1),
    ("mullet4", 3),
    ("mullet6", 4),
    ("mullet6Faceted", 1),
    ("mullet6Pierced", 1),
    ("mullet7", 1),
    ("mullet8", 1),
    ("mulletFaceted", 1),
    ("mulletPierced", 1),
    ("pique", 2),
    ("roundel", 4),
    ("roundel2", 3),
    ("rustre", 2),
    ("spiral", 1),
    ("sun", 3),
    ("sunInSplendour", 1),
    ("sunInSplendour2", 1),
    ("trefle", 2),
    ("triangle", 3),
    ("trianglePierced", 1),
];

const CHARGES_CROSSES: &[(&str, u32)] = &[
    ("crossHummetty", 15),
    ("crossVoided", 1),
    ("crossPattee", 2),
    ("crossPatteeAlisee", 1),
    ("crossFormee", 1),
    ("crossFormee2", 2),
    ("crossPotent", 2),
    ("crossJerusalem", 1),
    ("crosslet", 1),
    ("crossClechy", 3),
    ("crossBottony", 1),
    ("crossFleury", 3),
    ("crossPatonce", 1),
    ("crossPommy", 1),
    ("crossGamma", 1),
    ("crossArrowed", 1),
    ("crossFitchy", 1),
    ("crossCercelee", 1),
    ("crossMoline", 2),
    ("crossFourchy", 1),
    ("crossAvellane", 1),
    ("crossErminee", 1),
    ("crossBiparted", 1),
    ("crossMaltese", 3),
    ("crossTemplar", 2),
    ("crossCeltic", 1),
    ("crossCeltic2", 1),
    ("crossTriquetra", 1),
    ("crossCarolingian", 1),
    ("crossOccitan", 1),
    ("crossSaltire", 3),
    ("crossBurgundy", 1),
    ("crossLatin", 3),
    ("crossPatriarchal", 1),
    ("crossOrthodox", 1),
    ("crossCalvary", 1),
    ("crossDouble", 1),
    ("crossTau", 1),
    ("crossSantiago", 1),
    ("crossAnkh", 1),
];

const CHARGES_BEASTS: &[(&str, u32)] = &[
    ("agnusDei", 1),
    ("badgerStatant", 1),
    ("bearPassant", 1),
    ("bearRampant", 3),
    ("boarRampant", 1),
    ("bullPassant", 1),
    ("camel", 1),
    ("catPassantGuardant", 1),
    ("cowStatant", 1),
    ("dolphin", 1),
    ("elephant", 1),
    ("goat", 1),
    ("greyhoundCourant", 1),
    ("greyhoundRampant", 1),
    ("greyhoundSejant", 1),
    ("hedgehog", 1),
    ("hindStatant", 1),
    ("horsePassant", 1),
    ("horseRampant", 2),
    ("horseSalient", 1),
    ("lamb", 1),
    ("lambPassantReguardant", 1),
    ("lionPassant", 3),
    ("lionPassantGuardant", 2),
    ("lionRampant", 7),
    ("lionSejant", 2),
    ("martenCourant", 1),
    ("mastiffStatant", 1),
    ("porcupine", 1),
    ("rabbitSejant", 1),
    ("ramPassant", 1),
    ("ratRampant", 1),
    ("rhinoceros", 1),
    ("squirrel", 1),
    ("stagLodgedRegardant", 1),
    ("stagPassant", 1),
    ("talbotPassant", 1),
    ("talbotSejant", 1),
    ("wolfPassant", 1),
    ("wolfRampant", 1),
    ("wolfStatant", 1),
];

const CHARGES_BEAST_HEADS: &[(&str, u32)] = &[
    ("boarHeadErased", 1),
    ("bullHeadCaboshed", 1),
    ("deerHeadCaboshed", 1),
    ("donkeyHeadCaboshed", 1),
    ("elephantHeadErased", 1),
    ("horseHeadCouped", 1),
    ("lionHeadCaboshed", 2),
    ("lionHeadErased", 2),
    ("ramHeadErased", 1),
    ("wolfHeadErased", 2),
];

const CHARGES_BIRDS: &[(&str, u32)] = &[
    ("cock", 3),
    ("dove", 2),
    ("doveDisplayed", 1),
    ("duck", 1),
    ("eagle", 9),
    ("falcon", 2),
    ("heron", 1),
    ("owl", 1),
    ("owlDisplayed", 1),
    ("parrot", 1),
    ("peacock", 1),
    ("peacockInPride", 1),
    ("raven", 2),
    ("swallow", 1),
    ("swan", 2),
    ("swanErased", 1),
];

const CHARGES_REPTILES: &[(&str, u32)] = &[
    ("crocodile", 1),
    ("frog", 1),
    ("lizard", 1),
    ("ouroboros", 1),
    ("snake", 1),
];

const CHARGES_BUGS: &[(&str, u32)] = &[
    ("bee", 1),
    ("butterfly", 1),
    ("cancer", 1),
    ("dragonfly", 1),
    ("fly", 1),
    ("ladybird", 1),
    ("scorpion", 1),
    ("wasp", 1),
];

const CHARGES_FISHES: &[(&str, u32)] = &[("pike", 1), ("plaice", 1), ("salmon", 1)];
const CHARGES_MOLLUSCS: &[(&str, u32)] = &[("escallop", 4), ("snail", 1)];

const CHARGES_PLANTS: &[(&str, u32)] = &[
    ("apple", 1),
    ("cinquefoil", 1),
    ("earOfWheat", 1),
    ("grapeBunch", 1),
    ("grapeBunch2", 1),
    ("mapleLeaf", 1),
    ("oak", 1),
    ("palmTree", 1),
    ("pear", 1),
    ("pineCone", 1),
    ("pineTree", 1),
    ("quatrefoil", 1),
    ("rose", 1),
    ("sextifoil", 1),
    ("thistle", 1),
    ("tree", 1),
    ("trefoil", 1),
    ("wheatStalk", 1),
];

const CHARGES_FANTASTIC: &[(&str, u32)] = &[
    ("angel", 3),
    ("basilisk", 1),
    ("centaur", 1),
    ("dragonPassant", 3),
    ("dragonRampant", 2),
    ("eagleTwoHeads", 2),
    ("griffinPassant", 1),
    ("griffinRampant", 2),
    ("pegasus", 1),
    ("sagittarius", 1),
    ("serpent", 1),
    ("unicornRampant", 1),
    ("wyvern", 1),
    ("wyvernWithWingsDisplayed", 1),
];

const CHARGES_AGRICULTURE: &[(&str, u32)] = &[
    ("garb", 2),
    ("millstone", 1),
    ("plough", 1),
    ("ploughshare", 1),
    ("rake", 1),
    ("scythe", 1),
    ("scythe2", 1),
    ("sickle", 1),
];

const CHARGES_ARMS: &[(&str, u32)] = &[
    ("arbalest", 1),
    ("arbalest2", 1),
    ("arrow", 1),
    ("arrowsSheaf", 1),
    ("axe", 3),
    ("bow", 1),
    ("bowWithArrow", 2),
    ("bowWithThreeArrows", 1),
    ("cannon", 1),
    ("falchion", 1),
    ("flamberge", 1),
    ("flangedMace", 1),
    ("gauntlet", 1),
    ("grenade", 1),
    ("hatchet", 3),
    ("helmet", 2),
    ("helmetCorinthian", 1),
    ("helmetGreat", 2),
    ("helmetZischagge", 1),
    ("lanceHead", 1),
    ("lanceWithBanner", 1),
    ("lochaberAxe", 1),
    ("mace", 1),
    ("maces", 1),
    ("mallet", 1),
    ("rapier", 1),
    ("sabre", 1),
    ("sabre2", 1),
    ("sabresCrossed", 1),
    ("shield", 1),
    ("spear", 1),
    ("sword", 4),
];

const CHARGES_BODYPARTS: &[(&str, u32)] = &[
    ("armEmbowedHoldingSabre", 1),
    ("armEmbowedVambraced", 1),
    ("armEmbowedVambracedHoldingSword", 1),
    ("bone", 1),
    ("crossedBones", 2),
    ("foot", 1),
    ("hand", 4),
    ("head", 1),
    ("headWreathed", 1),
    ("skeleton", 2),
    ("skull", 2),
    ("skull2", 1),
];

const CHARGES_PEOPLE: &[(&str, u32)] =
    &[("archer", 1), ("cavalier", 3), ("cossack", 1), ("monk", 1)];

const CHARGES_ARCHITECTURE: &[(&str, u32)] = &[
    ("bridge", 1),
    ("bridge2", 1),
    ("castle", 2),
    ("castle2", 1),
    ("column", 1),
    ("lighthouse", 1),
    ("palace", 1),
    ("pillar", 1),
    ("portcullis", 1),
    ("tower", 2),
    ("windmill", 1),
];

const CHARGES_SEAFARING: &[(&str, u32)] = &[
    ("anchor", 6),
    ("armillarySphere", 1),
    ("boat", 2),
    ("boat2", 1),
    ("caravel", 1),
    ("drakkar", 1),
    ("lymphad", 2),
    ("raft", 1),
    ("shipWheel", 1),
];

const CHARGES_TOOLS: &[(&str, u32)] = &[
    ("anvil", 2),
    ("drawingCompass", 2),
    ("fan", 1),
    ("hook", 1),
    ("ladder", 1),
    ("ladder2", 1),
    ("pincers", 1),
    ("saw", 1),
    ("scale", 1),
    ("scaleImbalanced", 1),
    ("scalesHanging", 1),
    ("scissors", 1),
    ("scissors2", 1),
    ("shears", 1),
    ("trowel", 1),
];

const CHARGES_MISC: &[(&str, u32)] = &[
    ("attire", 2),
    ("banner", 2),
    ("bell", 3),
    ("bookClosed", 1),
    ("bookClosed2", 1),
    ("bookOpen", 1),
    ("bucket", 1),
    ("buckle", 1),
    ("bugleHorn", 2),
    ("bugleHorn2", 1),
    ("chain", 2),
    ("chalice", 2),
    ("cowHorns", 3),
    ("crosier", 1),
    ("crown", 3),
    ("crown2", 2),
    ("drum", 1),
    ("fasces", 1),
    ("feather", 3),
    ("harp", 2),
    ("horseshoe", 3),
    ("hourglass", 2),
    ("key", 3),
    ("laurelWreath", 2),
    ("laurelWreath2", 1),
    ("log", 1),
    ("lute", 2),
    ("lyre", 1),
    ("mitre", 1),
    ("orb", 1),
    ("pot", 2),
    ("ramsHorn", 1),
    ("sceptre", 1),
    ("scrollClosed", 1),
    ("snowflake", 1),
    ("stagsAttires", 1),
    ("stirrup", 2),
    ("wheel", 3),
    ("wing", 2),
    ("wingSword", 1),
];

// Culture-type-specific charge tables (FMG typeMapping.ts)
const TYPE_NAVAL: &[(&str, u32)] = &[
    ("anchor", 3),
    ("drakkar", 1),
    ("lymphad", 2),
    ("caravel", 1),
    ("shipWheel", 1),
    ("armillarySphere", 1),
    ("escallop", 1),
    ("dolphin", 1),
    ("plaice", 1),
];

const TYPE_HIGHLAND: &[(&str, u32)] = &[
    ("tower", 1),
    ("raven", 1),
    ("wolfHeadErased", 1),
    ("wolfPassant", 1),
    ("goat", 1),
    ("axe", 1),
];

const TYPE_RIVER: &[(&str, u32)] = &[
    ("garb", 1),
    ("rake", 1),
    ("raft", 1),
    ("boat", 2),
    ("drakkar", 2),
    ("hook", 2),
    ("pike", 2),
    ("bullHeadCaboshed", 1),
    ("apple", 1),
    ("pear", 1),
    ("plough", 1),
    ("earOfWheat", 1),
    ("salmon", 1),
    ("cancer", 1),
    ("bridge", 1),
    ("bridge2", 2),
    ("sickle", 1),
    ("scythe", 1),
    ("grapeBunch", 1),
    ("wheatStalk", 1),
    ("windmill", 1),
    ("crocodile", 1),
];

const TYPE_LAKE: &[(&str, u32)] = &[
    ("hook", 3),
    ("cancer", 2),
    ("escallop", 1),
    ("pike", 2),
    ("heron", 1),
    ("boat", 1),
    ("boat2", 2),
    ("salmon", 1),
    ("sickle", 1),
    ("windmill", 1),
    ("swanErased", 1),
    ("swan", 1),
    ("frog", 1),
    ("wasp", 1),
];

const TYPE_NOMADIC: &[(&str, u32)] = &[
    ("pot", 1),
    ("buckle", 1),
    ("wheel", 2),
    ("sabre", 2),
    ("sabresCrossed", 1),
    ("bow", 2),
    ("arrow", 1),
    ("horseRampant", 1),
    ("horseSalient", 1),
    ("crescent", 1),
    ("camel", 3),
    ("scorpion", 1),
    ("falcon", 1),
];

const TYPE_HUNTING: &[(&str, u32)] = &[
    ("bugleHorn", 2),
    ("bugleHorn2", 1),
    ("stagsAttires", 2),
    ("attire", 2),
    ("hatchet", 1),
    ("bowWithArrow", 2),
    ("arrowsSheaf", 1),
    ("lanceHead", 1),
    ("saw", 1),
    ("deerHeadCaboshed", 1),
    ("wolfStatant", 1),
    ("oak", 1),
    ("pineCone", 1),
    ("pineTree", 1),
    ("owl", 1),
    ("falcon", 1),
    ("peacock", 1),
    ("boarHeadErased", 2),
    ("horseHeadCouped", 1),
    ("rabbitSejant", 1),
    ("wolfRampant", 1),
    ("wolfPassant", 1),
    ("greyhoundCourant", 1),
    ("greyhoundRampant", 1),
    ("greyhoundSejant", 1),
    ("mastiffStatant", 1),
    ("talbotPassant", 1),
    ("talbotSejant", 1),
    ("stagPassant", 21),
];

fn select_charge_from_category(rng: &mut Alea, category: &str) -> &'static str {
    match category {
        "conventional" => rw(rng, CHARGES_CONVENTIONAL),
        "crosses" => rw(rng, CHARGES_CROSSES),
        "beasts" => rw(rng, CHARGES_BEASTS),
        "beastHeads" => rw(rng, CHARGES_BEAST_HEADS),
        "birds" => rw(rng, CHARGES_BIRDS),
        "reptiles" => rw(rng, CHARGES_REPTILES),
        "bugs" => rw(rng, CHARGES_BUGS),
        "fishes" => rw(rng, CHARGES_FISHES),
        "molluscs" => rw(rng, CHARGES_MOLLUSCS),
        "plants" => rw(rng, CHARGES_PLANTS),
        "fantastic" => rw(rng, CHARGES_FANTASTIC),
        "agriculture" => rw(rng, CHARGES_AGRICULTURE),
        "arms" => rw(rng, CHARGES_ARMS),
        "bodyparts" => rw(rng, CHARGES_BODYPARTS),
        "people" => rw(rng, CHARGES_PEOPLE),
        "architecture" => rw(rng, CHARGES_ARCHITECTURE),
        "seafaring" => rw(rng, CHARGES_SEAFARING),
        "tools" => rw(rng, CHARGES_TOOLS),
        "miscellaneous" => rw(rng, CHARGES_MISC),
        "inescutcheon" => "inescutcheon",
        _ => rw(rng, CHARGES_CONVENTIONAL),
    }
}

fn select_charge(rng: &mut Alea, single: bool) -> &'static str {
    let cat = rw(
        rng,
        if single {
            CHARGE_TYPES_SINGLE
        } else {
            CHARGE_TYPES_MULTI
        },
    );
    select_charge_from_category(rng, cat)
}

fn select_semy_charge(rng: &mut Alea) -> &'static str {
    let cat = rw(rng, &[("conventional", 4), ("crosses", 1)]);
    select_charge_from_category(rng, cat)
}

fn is_conventional_charge(name: &str) -> bool {
    CHARGES_CONVENTIONAL.iter().any(|(k, _)| *k == name)
}

fn charge_colors(name: &str) -> u8 {
    match name {
        "arbalest"
        | "archer"
        | "armEmbowedHoldingSabre"
        | "armEmbowedVambracedHoldingSword"
        | "arrow"
        | "arrowsSheaf"
        | "basilisk"
        | "bearPassant"
        | "bearRampant"
        | "bee"
        | "boarHeadErased"
        | "boarRampant"
        | "bookClosed"
        | "bookOpen"
        | "bowWithArrow"
        | "bowWithThreeArrows"
        | "bullPassant"
        | "butterfly"
        | "caravel"
        | "castle2"
        | "cavalier"
        | "centaur"
        | "cock"
        | "cowStatant"
        | "cossack"
        | "crown2"
        | "dragonPassant"
        | "dragonRampant"
        | "drakkar"
        | "drum"
        | "duck"
        | "eagle"
        | "eagleTwoHeads"
        | "falcon"
        | "fasces"
        | "fly"
        | "goat"
        | "grapeBunch"
        | "grapeBunch2"
        | "greyhoundCourant"
        | "greyhoundSejant"
        | "griffinPassant"
        | "griffinRampant"
        | "headWreathed"
        | "hedgehog"
        | "helmetCorinthian"
        | "horseRampant"
        | "hourglass"
        | "ladybird"
        | "lanceWithBanner"
        | "lighthouse"
        | "lionPassant"
        | "lionPassantGuardant"
        | "lionRampant"
        | "lionSejant"
        | "lymphad"
        | "martenCourant"
        | "mastiffStatant"
        | "mitre"
        | "oak"
        | "orb"
        | "palmTree"
        | "peacock"
        | "peacockInPride"
        | "pegasus"
        | "ramHeadErased"
        | "ramPassant"
        | "rose"
        | "sagittarius"
        | "stagLodgedRegardant"
        | "swan"
        | "unicornRampant"
        | "wolfPassant"
        | "wolfRampant"
        | "wolfStatant"
        | "wyvern"
        | "wyvernWithWingsDisplayed" => 3,
        "agnusDei"
        | "angel"
        | "apple"
        | "axe"
        | "badgerStatant"
        | "banner"
        | "bell"
        | "boat"
        | "bucket"
        | "bugleHorn"
        | "bugleHorn2"
        | "bullHeadCaboshed"
        | "camel"
        | "cannon"
        | "castle"
        | "catPassantGuardant"
        | "chalice"
        | "crocodile"
        | "crown"
        | "deerHeadCaboshed"
        | "dolphin"
        | "donkeyHeadCaboshed"
        | "dove"
        | "doveDisplayed"
        | "dragonfly"
        | "elephant"
        | "elephantHeadErased"
        | "falchion"
        | "fan"
        | "flamberge"
        | "garb"
        | "grenade"
        | "greyhoundRampant"
        | "harp"
        | "hatchet"
        | "head"
        | "heron"
        | "hindStatant"
        | "horsePassant"
        | "horseSalient"
        | "lamb"
        | "lambPassantReguardant"
        | "laurelWreath"
        | "lionHeadCaboshed"
        | "lionHeadErased"
        | "lochaberAxe"
        | "lute"
        | "mace"
        | "maces"
        | "mallet"
        | "owl"
        | "owlDisplayed"
        | "parrot"
        | "pear"
        | "pike"
        | "pineTree"
        | "plaice"
        | "plough"
        | "porcupine"
        | "portcullis"
        | "rabbitSejant"
        | "rapier"
        | "ratRampant"
        | "raven"
        | "rhinoceros"
        | "sabre"
        | "sabre2"
        | "sabresCrossed"
        | "salmon"
        | "saw"
        | "scale"
        | "scaleImbalanced"
        | "scrollClosed"
        | "scythe"
        | "serpent"
        | "shield"
        | "sickle"
        | "snail"
        | "snake"
        | "spear"
        | "stagPassant"
        | "stirrup"
        | "swallow"
        | "swanErased"
        | "sword"
        | "talbotPassant"
        | "talbotSejant"
        | "thistle"
        | "tower"
        | "tree"
        | "wasp"
        | "wolfHeadErased" => 2,
        _ => 1,
    }
}

fn charge_natural_tincture(name: &str) -> Option<&'static str> {
    match name {
        "dove" | "doveDisplayed" => Some("argent"),
        "fountain" => Some("azure"),
        "garb" => Some("or"),
        "raven" => Some("sable"),
        _ => None,
    }
}

fn charge_allows_sinister(name: &str) -> bool {
    matches!(
        name,
        "lionRampant"
            | "lionPassant"
            | "lionPassantGuardant"
            | "lionSejant"
            | "eagle"
            | "dragonPassant"
            | "dragonRampant"
            | "griffinPassant"
            | "griffinRampant"
            | "wolfPassant"
            | "wolfRampant"
            | "wolfStatant"
            | "bearPassant"
            | "bearRampant"
            | "boarRampant"
            | "horseRampant"
            | "horsePassant"
            | "horseSalient"
            | "stagPassant"
            | "raven"
            | "falcon"
            | "dove"
            | "axe"
            | "sabre"
            | "cavalier"
            | "archer"
    )
}

fn charge_allows_reversed(name: &str) -> bool {
    matches!(
        name,
        "crescent"
            | "horseshoe"
            | "mullet"
            | "goutte"
            | "sword"
            | "spear"
            | "arrow"
            | "crossLatin"
            | "crossTau"
            | "scorpion"
            | "bee"
            | "butterfly"
    )
}

fn charge_size(p: &str, ordinary: Option<&str>, division: Option<&str>) -> f64 {
    if p == "e" && matches!(ordinary, Some("bordure" | "orle")) {
        return 1.1;
    }
    if p == "e" {
        return 1.5;
    }
    if matches!(p, "jln" | "jlh") {
        return 0.7;
    }
    if matches!(p, "abcpqh" | "ez" | "be") {
        return 0.5;
    }
    if matches!(
        p,
        "a" | "b" | "c" | "d" | "f" | "g" | "h" | "i" | "bh" | "df"
    ) {
        return 0.5;
    }
    if matches!(p, "j" | "l" | "m" | "o" | "jlmo") && division == Some("perCross") {
        return 0.6;
    }
    let len = p.len();
    if len > 10 {
        0.18
    } else if len > 7 {
        0.3
    } else if len > 4 {
        0.4
    } else if len > 2 {
        0.5
    } else {
        0.7
    }
}

fn dedup_positions(p: &str) -> String {
    let mut out = String::with_capacity(p.len());
    for ch in p.chars() {
        if !out.contains(ch) {
            out.push(ch);
        }
    }
    out
}

#[derive(Clone)]
struct ChargeDraft {
    charge: String,
    t: String,
    p: String,
    t2: Option<String>,
    t3: Option<String>,
    size: Option<f64>,
    sinister: Option<u8>,
    reversed: Option<u8>,
    divided: Option<String>,
}

impl ChargeDraft {
    fn to_json(&self) -> Value {
        let mut map = Map::new();
        map.insert("charge".into(), json!(self.charge));
        map.insert("t".into(), json!(self.t));
        map.insert("p".into(), json!(self.p));
        if let Some(t2) = &self.t2 {
            map.insert("t2".into(), json!(t2));
        }
        if let Some(t3) = &self.t3 {
            map.insert("t3".into(), json!(t3));
        }
        if let Some(size) = self.size {
            map.insert("size".into(), json!(size));
        }
        if let Some(sin) = self.sinister {
            map.insert("sinister".into(), json!(sin));
        }
        if let Some(rev) = self.reversed {
            map.insert("reversed".into(), json!(rev));
        }
        if let Some(div) = &self.divided {
            map.insert("divided".into(), json!(div));
        }
        Value::Object(map)
    }
}

/// Generates a single Armoria/FMG-compatible Coat of Arms JSON object.
pub fn generate_coa(
    rng: &mut Alea,
    parent: Option<&Value>,
    kinship: f64,
    culture_type: CultureType,
    shield_override: Option<&str>,
) -> Value {
    let parent = parent
        .filter(|p| p.is_object() && !p.get("custom").and_then(Value::as_bool).unwrap_or(false));
    let kinship = if parent.is_some() { kinship } else { 0.0 };

    let mut used_tinctures: Vec<String> = Vec::new();
    let t1 = if rng.p(kinship) {
        parent
            .and_then(|p| p.get("t1"))
            .and_then(Value::as_str)
            .map(ToString::to_string)
            .unwrap_or_else(|| get_tincture(rng, TinctureElement::Field, &mut used_tinctures, None))
    } else {
        get_tincture(rng, TinctureElement::Field, &mut used_tinctures, None)
    };
    let used_pattern = t1.contains('-');

    let shield = shield_override
        .filter(|s| !s.is_empty())
        .or_else(|| parent.and_then(|p| p.get("shield")).and_then(Value::as_str))
        .unwrap_or_else(|| pick_shield(rng));

    let add_charge = rng.p(if used_pattern { 0.5 } else { 0.93 });
    let lined_ordinary: Option<String> = if (add_charge && rng.p(0.3)) || rng.p(0.5) {
        if rng.p(kinship) {
            parent
                .and_then(|p| p.get("ordinaries"))
                .and_then(Value::as_array)
                .and_then(|a| a.first())
                .and_then(|o| o.get("ordinary"))
                .and_then(Value::as_str)
                .map(ToString::to_string)
                .or_else(|| Some(rw(rng, ORDINARIES_LINED).to_string()))
        } else {
            Some(rw(rng, ORDINARIES_LINED).to_string())
        }
    } else {
        None
    };

    let ordinary: Option<String> = if (!add_charge && rng.p(0.65)) || rng.p(0.3) {
        if let Some(ref lo) = lined_ordinary {
            Some(lo.clone())
        } else {
            Some(rw(rng, ORDINARIES_STRAIGHT).to_string())
        }
    } else {
        None
    };

    let rare_divided = matches!(
        ordinary.as_deref(),
        Some("chief" | "terrace" | "chevron" | "quarter" | "flaunches")
    );
    let divisioned = if rare_divided || (add_charge && ordinary.is_some()) {
        rng.p(0.03)
    } else if add_charge {
        rng.p(0.3)
    } else if ordinary.is_some() {
        rng.p(0.7)
    } else {
        rng.p(0.995)
    };

    let division: Option<String> = if divisioned {
        if rng.p((kinship - 0.1).max(0.0)) {
            parent
                .and_then(|p| p.get("division"))
                .and_then(|d| d.get("division"))
                .and_then(Value::as_str)
                .map(ToString::to_string)
                .or_else(|| Some(rw(rng, DIVISIONS).to_string()))
        } else {
            Some(rw(rng, DIVISIONS).to_string())
        }
    } else {
        None
    };

    let mut root = Map::new();
    root.insert("t1".into(), json!(t1));
    root.insert("shield".into(), json!(shield));

    let mut div_t: Option<String> = None;
    let mut div_line: Option<String> = None;
    if let Some(ref div_name) = division {
        let rot = if rng.p(0.98) { Some(t1.as_str()) } else { None };
        let dt = get_tincture(rng, TinctureElement::Division, &mut used_tinctures, rot);
        let mut div_obj = Map::new();
        div_obj.insert("division".into(), json!(div_name));
        div_obj.insert("t".into(), json!(dt));
        if division_supports_line(div_name) {
            let line = if used_pattern || (ordinary.is_some() && rng.p(0.7)) {
                "straight"
            } else if div_name == "perCross" {
                rw(rng, PER_CROSS_LINES)
            } else {
                rw(rng, LINE_WEIGHTS)
            };
            div_obj.insert("line".into(), json!(line));
            div_line = Some(line.to_string());
        }
        div_t = Some(dt);
        root.insert("division".into(), Value::Object(div_obj));
    }

    let mut ord_t: Option<String> = None;
    if let Some(ref ord_name) = ordinary {
        let ot = get_tincture(rng, TinctureElement::Charge, &mut used_tinctures, Some(&t1));
        let mut ord_obj = Map::new();
        ord_obj.insert("ordinary".into(), json!(ord_name));
        ord_obj.insert("t".into(), json!(ot));
        if lined_ordinary.is_some() {
            let line = if used_pattern || (division.is_some() && rng.p(0.7)) {
                "straight"
            } else {
                rw(rng, LINE_WEIGHTS)
            };
            ord_obj.insert("line".into(), json!(line));
        }
        if division.is_some()
            && !add_charge
            && !used_pattern
            && rng.p(0.5)
            && ord_name != "bordure"
            && ord_name != "orle"
        {
            let divided = if rng.p(0.8) {
                "counter"
            } else if rng.p(0.6) {
                "field"
            } else {
                "division"
            };
            ord_obj.insert("divided".into(), json!(divided));
        }
        ord_t = Some(ot);
        root.insert(
            "ordinaries".into(),
            Value::Array(vec![Value::Object(ord_obj)]),
        );
    }

    if add_charge {
        let charge_name: String = if rng.p((kinship - 0.1).max(0.0)) {
            parent
                .and_then(|p| p.get("charges"))
                .and_then(Value::as_array)
                .and_then(|a| a.first())
                .and_then(|c| c.get("charge"))
                .and_then(Value::as_str)
                .map(ToString::to_string)
                .unwrap_or_else(|| {
                    select_charge(rng, ordinary.is_none() && !divisioned).to_string()
                })
        } else if culture_type != CultureType::Generic && rng.p(0.3) {
            let table = match culture_type {
                CultureType::Naval => TYPE_NAVAL,
                CultureType::Highland => TYPE_HIGHLAND,
                CultureType::River => TYPE_RIVER,
                CultureType::Lake => TYPE_LAKE,
                CultureType::Nomadic => TYPE_NOMADIC,
                CultureType::Hunting => TYPE_HUNTING,
                CultureType::Generic => CHARGES_CONVENTIONAL,
            };
            rw(rng, table).to_string()
        } else {
            select_charge(rng, ordinary.is_none() && !divisioned).to_string()
        };

        let (p, mut t) = if let Some(pos_on) = ordinary.as_deref().and_then(ordinary_positions_on) {
            if rng.p(0.8) {
                let p = rw(rng, pos_on).to_string();
                let t = if !used_pattern && rng.p(0.3) {
                    t1.clone()
                } else {
                    let mut empty = Vec::new();
                    get_tincture(rng, TinctureElement::Charge, &mut empty, ord_t.as_deref())
                };
                (p, t)
            } else if let Some(pos_off) = ordinary.as_deref().and_then(ordinary_positions_off) {
                let p = rw(rng, pos_off).to_string();
                let t = if !used_pattern && rng.p(0.3) {
                    ord_t.clone().unwrap_or_else(|| {
                        get_tincture(rng, TinctureElement::Charge, &mut used_tinctures, Some(&t1))
                    })
                } else {
                    get_tincture(rng, TinctureElement::Charge, &mut used_tinctures, Some(&t1))
                };
                (p, t)
            } else {
                let p = if used_pattern {
                    "e".to_string()
                } else if is_conventional_charge(&charge_name) {
                    rw(rng, POS_CONVENTIONAL).to_string()
                } else {
                    rw(rng, POS_COMPLEX).to_string()
                };
                let mut used_with_ord = used_tinctures.clone();
                if let Some(ref ot) = ord_t {
                    used_with_ord.push(ot.clone());
                }
                let t = get_tincture(rng, TinctureElement::Charge, &mut used_with_ord, Some(&t1));
                (p, t)
            }
        } else if let Some(pos_off) = ordinary.as_deref().and_then(ordinary_positions_off) {
            if rng.p(0.95) {
                let p = rw(rng, pos_off).to_string();
                let t = if !used_pattern && rng.p(0.3) {
                    ord_t.clone().unwrap_or_else(|| {
                        get_tincture(rng, TinctureElement::Charge, &mut used_tinctures, Some(&t1))
                    })
                } else {
                    get_tincture(rng, TinctureElement::Charge, &mut used_tinctures, Some(&t1))
                };
                (p, t)
            } else {
                let p = if used_pattern {
                    "e".to_string()
                } else {
                    rw(rng, POS_COMPLEX).to_string()
                };
                let t = get_tincture(rng, TinctureElement::Charge, &mut used_tinctures, Some(&t1));
                (p, t)
            }
        } else if let Some(div_pos) = division.as_deref().and_then(division_positions) {
            let p = rw(rng, div_pos).to_string();
            let mut used_with_ord = used_tinctures.clone();
            if let Some(ref ot) = ord_t {
                used_with_ord.push(ot.clone());
            }
            let t = get_tincture(rng, TinctureElement::Charge, &mut used_with_ord, Some(&t1));
            (p, t)
        } else {
            let p = if used_pattern {
                "e".to_string()
            } else if is_conventional_charge(&charge_name) {
                rw(rng, POS_CONVENTIONAL).to_string()
            } else {
                rw(rng, POS_COMPLEX).to_string()
            };
            let mut used_with_ord = used_tinctures.clone();
            if let Some(ref ot) = ord_t {
                used_with_ord.push(ot.clone());
            }
            let t = get_tincture(rng, TinctureElement::Charge, &mut used_with_ord, Some(&t1));
            (p, t)
        };

        if let Some(nat) = charge_natural_tincture(&charge_name) {
            if nat != t && ord_t.as_deref() != Some(nat) {
                t = nat.to_string();
            }
        }

        let colors = charge_colors(&charge_name);
        let t2 = if colors > 1 {
            if rng.p(0.25) {
                Some(get_tincture(
                    rng,
                    TinctureElement::Charge,
                    &mut used_tinctures,
                    Some(&t1),
                ))
            } else {
                Some(t.clone())
            }
        } else {
            None
        };
        let t3 = if colors > 2 && t2.is_some() {
            if rng.p(0.5) {
                Some(get_tincture(
                    rng,
                    TinctureElement::Charge,
                    &mut used_tinctures,
                    Some(&t1),
                ))
            } else {
                Some(t.clone())
            }
        } else {
            None
        };

        let mut charges = vec![ChargeDraft {
            charge: charge_name.clone(),
            t: t.clone(),
            p: p.clone(),
            t2,
            t3,
            size: None,
            sinister: None,
            reversed: None,
            divided: None,
        }];

        if p == "ABCDEFGHIJKL" && rng.p(0.95) {
            charges[0].charge = rw(rng, CHARGES_CONVENTIONAL).to_string();
            let c_new = select_charge(rng, true).to_string();
            let t_new = get_tincture(rng, TinctureElement::Charge, &mut used_tinctures, Some(&t1));
            charges.push(ChargeDraft {
                charge: c_new,
                t: t_new,
                p: "e".to_string(),
                t2: None,
                t3: None,
                size: None,
                sinister: None,
                reversed: None,
                divided: None,
            });
        } else if charge_name == "inescutcheon" && rng.p(0.8) {
            let c_new = select_charge(rng, false).to_string();
            let mut empty = Vec::new();
            let t_new = get_tincture(rng, TinctureElement::Charge, &mut empty, Some(&t));
            charges.push(ChargeDraft {
                charge: c_new,
                t: t_new,
                p: p.clone(),
                t2: None,
                t3: None,
                size: Some(0.5),
                sinister: None,
                reversed: None,
                divided: None,
            });
        } else if let Some(ref div_name) = division {
            if ordinary.is_none() {
                let allow_counter = !used_pattern
                    && (div_line.is_none() || div_line.as_deref() == Some("straight"));
                if matches!(div_name.as_str(), "perPale" | "perFess")
                    && div_line.as_deref() == Some("straight")
                    && rng.p(0.3)
                {
                    charges[0].divided = Some("field".to_string());
                    if rng.p(0.95) {
                        let p2 = if p == "e" || rng.p(0.5) {
                            "e".to_string()
                        } else if let Some(dp) = division_positions(div_name) {
                            rw(rng, dp).to_string()
                        } else {
                            "e".to_string()
                        };
                        let c_new = select_charge(rng, true).to_string();
                        let t_new = get_tincture(
                            rng,
                            TinctureElement::Charge,
                            &mut used_tinctures,
                            div_t.as_deref(),
                        );
                        charges.push(ChargeDraft {
                            charge: c_new,
                            t: t_new,
                            p: p2,
                            t2: None,
                            t3: None,
                            size: None,
                            sinister: None,
                            reversed: None,
                            divided: Some("division".to_string()),
                        });
                    }
                } else if allow_counter && rng.p(0.4) {
                    charges[0].divided = Some("counter".to_string());
                } else if matches!(
                    div_name.as_str(),
                    "perPale" | "perFess" | "perBend" | "perBendSinister"
                ) && rng.p(0.8)
                {
                    let (p1, p2) = match div_name.as_str() {
                        "perPale" => ("p", "q"),
                        "perFess" => ("k", "n"),
                        "perBend" => ("l", "m"),
                        _ => ("j", "o"),
                    };
                    charges[0].p = p1.to_string();
                    let c_new = select_charge(rng, true).to_string();
                    let t_new = get_tincture(
                        rng,
                        TinctureElement::Charge,
                        &mut used_tinctures,
                        div_t.as_deref(),
                    );
                    charges.push(ChargeDraft {
                        charge: c_new,
                        t: t_new,
                        p: p2.to_string(),
                        t2: None,
                        t3: None,
                        size: None,
                        sinister: None,
                        reversed: None,
                        divided: None,
                    });
                } else if matches!(div_name.as_str(), "perCross" | "perSaltire") && rng.p(0.5) {
                    let (p1, p2, p3, p4) = if div_name == "perCross" {
                        ("j", "l", "m", "o")
                    } else {
                        ("b", "d", "f", "h")
                    };
                    charges[0].p = p1.to_string();
                    let mut empty = Vec::new();
                    let c2 = select_charge(rng, true).to_string();
                    let t2_c =
                        get_tincture(rng, TinctureElement::Charge, &mut empty, div_t.as_deref());
                    let c3 = select_charge(rng, true).to_string();
                    let t3_c =
                        get_tincture(rng, TinctureElement::Charge, &mut empty, div_t.as_deref());
                    let c4 = select_charge(rng, true).to_string();
                    let t4_c = get_tincture(rng, TinctureElement::Charge, &mut empty, Some(&t1));
                    for (cn, tc, pc) in [(c2, t2_c, p2), (c3, t3_c, p3), (c4, t4_c, p4)] {
                        charges.push(ChargeDraft {
                            charge: cn,
                            t: tc,
                            p: pc.to_string(),
                            t2: None,
                            t3: None,
                            size: None,
                            sinister: None,
                            reversed: None,
                            divided: None,
                        });
                    }
                } else if allow_counter && p.len() > 1 {
                    charges[0].divided = Some("counter".to_string());
                }
            }
        }

        for c in &mut charges {
            let base_sz = c.size.unwrap_or(1.0);
            c.size = Some(base_sz * charge_size(&c.p, ordinary.as_deref(), division.as_deref()));
            c.p = dedup_positions(&c.p);
            if rng.p(0.02) && charge_allows_sinister(&c.charge) {
                c.sinister = Some(1);
            }
            if rng.p(0.02) && charge_allows_reversed(&c.charge) {
                c.reversed = Some(1);
            }
        }

        let arr: Vec<Value> = charges.iter().map(ChargeDraft::to_json).collect();
        root.insert("charges".into(), Value::Array(arr));
    }

    Value::Object(root)
}

/// Populates `Null` coat-of-arms payloads on cultures, states, and burgs.
///
/// Existing non-null payloads (e.g. from imported `.map` files) are preserved untouched.
/// Burgs inherit from their parent state with kinship `0.25`.
pub fn generate_world_emblems(world: &mut World, seed: &str) {
    let mut rng = Alea::new(&format!("{seed}-emblems"));

    // 1. Cultures: assign a shield shape string if Null
    for culture in &mut world.cultures {
        if culture.id == 0 || culture.removed {
            continue;
        }
        if culture.shield.payload.is_null() {
            let shield = pick_shield(&mut rng);
            culture.shield.payload = Value::String(shield.to_string());
        }
    }

    // 2. States: generate full COA if Null
    for state in &mut world.states {
        if state.id == 0 || state.removed {
            continue;
        }
        if state.coat_of_arms.payload.is_null() {
            let culture_shield = world
                .cultures
                .iter()
                .find(|c| c.id == state.culture)
                .and_then(|c| c.shield.payload.as_str());
            state.coat_of_arms.payload =
                generate_coa(&mut rng, None, 0.0, state.kind, culture_shield);
        }
    }

    // 3. Burgs: generate full COA if Null, inheriting from parent state (kinship 0.25)
    let state_coas: Vec<(u16, Value)> = world
        .states
        .iter()
        .filter(|s| s.id > 0 && !s.removed && s.coat_of_arms.payload.is_object())
        .map(|s| (s.id, s.coat_of_arms.payload.clone()))
        .collect();

    for burg in &mut world.burgs {
        if burg.id == 0 || burg.removed {
            continue;
        }
        if burg.coat_of_arms.payload.is_null() {
            let parent = state_coas
                .iter()
                .find(|(sid, _)| *sid == burg.state)
                .map(|(_, coa)| coa);
            let shield_override = parent
                .and_then(|p| p.get("shield"))
                .and_then(Value::as_str)
                .or_else(|| {
                    world
                        .cultures
                        .iter()
                        .find(|c| c.id == burg.culture)
                        .and_then(|c| c.shield.payload.as_str())
                });
            burg.coat_of_arms.payload =
                generate_coa(&mut rng, parent, 0.25, burg.kind, shield_override);
        }
    }
}

/// Builds the external Armoria editor URL for a Coat of Arms JSON object.
pub fn armoria_url(coa: &Value) -> String {
    let raw = serde_json::to_string(coa).unwrap_or_else(|_| "{}".to_string());
    let mut encoded = String::with_capacity(raw.len() * 2);
    for b in raw.bytes() {
        let unreserved = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~');
        if unreserved {
            encoded.push(b as char);
        } else {
            use std::fmt::Write;
            let _ = write!(encoded, "%{b:02X}");
        }
    }
    format!("https://armoria.herokuapp.com/?coa={encoded}&from=FMG")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn all_shields_has_43_entries() {
        assert_eq!(ALL_SHIELDS.len(), 43);
    }

    #[test]
    fn generate_coa_is_deterministic() {
        let mut r1 = Alea::new("emblem-seed-1");
        let mut r2 = Alea::new("emblem-seed-1");
        for kind in [
            CultureType::Generic,
            CultureType::Naval,
            CultureType::Highland,
            CultureType::Nomadic,
            CultureType::Hunting,
            CultureType::River,
            CultureType::Lake,
        ] {
            let a = generate_coa(&mut r1, None, 0.0, kind, None);
            let b = generate_coa(&mut r2, None, 0.0, kind, None);
            assert_eq!(a, b);
            assert!(a.get("t1").and_then(Value::as_str).is_some());
            assert!(a.get("shield").and_then(Value::as_str).is_some());
        }
    }

    #[test]
    fn armoria_url_encodes_json() {
        let coa = json!({"t1": "gules", "shield": "heater"});
        let url = armoria_url(&coa);
        assert!(url.starts_with("https://armoria.herokuapp.com/?coa="));
        assert!(url.ends_with("&from=FMG"));
        assert!(!url.contains('{'));
        assert!(!url.contains('"'));
        assert!(url.contains("%7B"));
    }

    #[test]
    fn generated_charges_exist_in_assets_dir() {
        let charges_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("assets")
            .join("charges");
        if !charges_dir.exists() {
            return;
        }
        let mut rng = Alea::new("verify-charges-42");
        for _ in 0..300 {
            let coa = generate_coa(&mut rng, None, 0.0, CultureType::Generic, None);
            if let Some(arr) = coa.get("charges").and_then(Value::as_array) {
                for c in arr {
                    if let Some(name) = c.get("charge").and_then(Value::as_str) {
                        if name == "inescutcheon" {
                            continue;
                        }
                        let path = charges_dir.join(format!("{name}.svg"));
                        assert!(path.exists(), "missing charge SVG: {}", path.display());
                    }
                }
            }
        }
    }
}
