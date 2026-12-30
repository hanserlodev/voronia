//! Deterministic military force generator & Battle Simulator.
//!
//! Ports Azgaar FMG's `MilitaryModule` (`military-generator.ts`) and
//! `BattleScreen` (`battle-screen.ts`) using seeded `Alea` PRNG.

use std::collections::BTreeMap;

use serde_json::Value;
use vor_core::entities::culture::CultureType;
use vor_core::entities::state::GovernmentForm;
use vor_core::military::{
    default_military_options, diplomacy_row_from_value, regiments_from_value, regiments_to_value,
    DiplomacyRelation, MilitaryUnitOption, Regiment,
};
use vor_core::World;

use crate::rng::{js_round, minmax, rn, Alea};

#[derive(Debug, Clone)]
struct Platoon {
    cell: u32,
    a: u32,
    t: u32,
    x: f32,
    y: f32,
    unit_name: String,
    naval: u8,
    separate: u8,
    merged_units: BTreeMap<String, u32>,
}

/// Generates military regiments and naval fleets for every active state whose
/// `state.military` is currently empty/null (preserving imported `.map` armies).
pub fn generate_military(world: &mut World, seed: &str) {
    let options = default_military_options();
    let active_states: Vec<usize> = world
        .states
        .iter()
        .enumerate()
        .skip(1)
        .filter(|(_, s)| !s.removed && regiments_from_value(&s.military).is_empty())
        .map(|(idx, _)| idx)
        .collect();
    if active_states.is_empty() {
        return;
    }
    generate_military_for_states(world, &active_states, &options, seed);
}

/// Clears and regenerates military forces for all active states.
pub fn regenerate_military(world: &mut World, seed: &str) {
    let options = default_military_options();
    let active_states: Vec<usize> = world
        .states
        .iter()
        .enumerate()
        .skip(1)
        .filter(|(_, s)| !s.removed)
        .map(|(idx, _)| idx)
        .collect();
    for &idx in &active_states {
        if let Some(st) = world.states.get_mut(idx) {
            st.military = Value::Array(Vec::new());
        }
    }
    generate_military_for_states(world, &active_states, &options, seed);
}

fn generate_military_for_states(
    world: &mut World,
    target_states: &[usize],
    options: &[MilitaryUnitOption],
    seed: &str,
) {
    let _rng = Alea::new(&format!("{seed}-military"));
    let n_states = world.states.len();
    let pop_rate = world.settings.population_rate.max(1.0) as f64;
    let urbanization = world.settings.urbanization.max(0.1) as f64;

    let valid_all: Vec<usize> = world
        .states
        .iter()
        .enumerate()
        .skip(1)
        .filter(|(_, s)| !s.removed)
        .map(|(i, _)| i)
        .collect();
    if valid_all.is_empty() {
        return;
    }

    let total_expn: f64 = valid_all
        .iter()
        .map(|&i| world.states[i].expansionism.max(0.1) as f64)
        .sum::<f64>()
        .max(0.1);
    let total_area: f64 = valid_all
        .iter()
        .map(|&i| world.states[i].area_px.max(1) as f64)
        .sum::<f64>()
        .max(1.0);

    // Precompute per-state unit modifiers (stateModifier * alert).
    let mut state_unit_mods: Vec<BTreeMap<String, f64>> = vec![BTreeMap::new(); n_states];
    for &sid in target_states {
        let Some(st) = world.states.get(sid) else {
            continue;
        };
        let dip = diplomacy_row_from_value(&st.diplomacy);
        let expansion_rate = minmax(
            (st.expansionism.max(0.1) as f64 / total_expn)
                / (st.area_px.max(1) as f64 / total_area),
            0.25,
            4.0,
        );
        let diplomacy_rate = if dip.contains(&DiplomacyRelation::Enemy) {
            1.0
        } else if dip.contains(&DiplomacyRelation::Rival) {
            0.8
        } else if dip.contains(&DiplomacyRelation::Suspicion) {
            0.5
        } else {
            0.1
        };
        let neighbors_rate_raw: f64 = st
            .neighbors
            .iter()
            .map(|&nid| {
                let rel = if nid == 0 {
                    DiplomacyRelation::Suspicion
                } else {
                    world
                        .states
                        .get(nid as usize)
                        .map(|ns| diplomacy_row_from_value(&ns.diplomacy))
                        .and_then(|row| row.get(sid).copied())
                        .unwrap_or(DiplomacyRelation::Neutral)
                };
                diplomacy_alert_rate(rel)
            })
            .fold(0.5_f64, |acc, v| acc + v);
        let neighbors_rate = minmax(neighbors_rate_raw, 0.3, 3.0);
        let alert = minmax(
            rn(expansion_rate * diplomacy_rate * neighbors_rate, 2),
            0.1,
            5.0,
        );

        let mut mods = BTreeMap::new();
        for unit in options {
            let mut m = state_culture_modifier(unit.unit_type(), st.kind);
            if unit.unit_type() == "mounted" && st.full_name.contains("Horde") {
                m *= 2.0;
            } else if unit.unit_type() == "naval" && st.form == GovernmentForm::Republic {
                m *= 1.2;
            }
            mods.insert(unit.name.clone(), m * alert);
        }
        state_unit_mods[sid] = mods;
    }

    let mut is_target = vec![false; n_states];
    for &sid in target_states {
        if sid < n_states {
            is_target[sid] = true;
        }
    }

    let mut platoons_by_state: Vec<Vec<Platoon>> = vec![Vec::new(); n_states];

    // 1. Rural cells.
    let n_cells = world.pack.cells.population.len();
    for ci in 0..n_cells {
        let pop = world.pack.cells.population[ci] as f64;
        if pop <= 0.0 {
            continue;
        }
        let sid = world.pack.cells.state.get(ci).copied().unwrap_or(0) as usize;
        if sid == 0 || sid >= n_states || !is_target[sid] {
            continue;
        }
        let Some(st) = world.states.get(sid) else {
            continue;
        };
        if st.removed {
            continue;
        }

        let biome = world.pack.cells.biome.get(ci).copied().unwrap_or(0);
        let h = world.pack.cells.height.get(ci).copied().unwrap_or(20);
        let culture = world.pack.cells.culture.get(ci).copied().unwrap_or(0);
        let religion = world.pack.cells.religion.get(ci).copied().unwrap_or(0);
        let center_rel = world
            .pack
            .cells
            .religion
            .get(st.center_cell as usize)
            .copied()
            .unwrap_or(0);
        let feat = world.pack.cells.feature_id.get(ci).copied().unwrap_or(0);
        let center_feat = world
            .pack
            .cells
            .feature_id
            .get(st.center_cell as usize)
            .copied()
            .unwrap_or(0);

        let mut modifier = pop / 100.0;
        if culture != st.culture {
            modifier /= if st.form == GovernmentForm::Union {
                1.2
            } else {
                2.0
            };
        }
        if religion != center_rel {
            modifier /= if st.form == GovernmentForm::Theocracy {
                2.2
            } else {
                1.4
            };
        }
        if feat != center_feat {
            modifier /= if st.kind == CultureType::Naval {
                1.2
            } else {
                1.8
            };
        }

        let cell_kind = classify_cell(biome, h);
        let haven = find_haven_cell(world, ci);

        for unit in options {
            if unit.rural <= 0.0 {
                continue;
            }
            let Some(&st_mod) = state_unit_mods[sid].get(&unit.name) else {
                continue;
            };
            if unit.naval && haven.is_none() {
                continue;
            }
            let c_mod = cell_type_modifier(cell_kind, unit.unit_type(), false);
            let total = js_round(modifier * unit.rural as f64 * c_mod * st_mod * pop_rate) as u32;
            if total == 0 {
                continue;
            }
            let pos = if unit.naval {
                haven
                    .and_then(|hv| world.pack.points.get(hv).copied())
                    .or_else(|| world.pack.points.get(ci).copied())
                    .unwrap_or([0.0, 0.0])
            } else {
                world.pack.points.get(ci).copied().unwrap_or([0.0, 0.0])
            };
            let mut merged = BTreeMap::new();
            merged.insert(unit.name.clone(), total);
            platoons_by_state[sid].push(Platoon {
                cell: ci as u32,
                a: total,
                t: total,
                x: pos[0],
                y: pos[1],
                unit_name: unit.name.clone(),
                naval: u8::from(unit.naval),
                separate: u8::from(unit.separate),
                merged_units: merged,
            });
        }
    }

    // 2. Urban burgs.
    for burg in world.burgs.iter().skip(1) {
        if burg.id == 0 || burg.removed || burg.population <= 0.0 {
            continue;
        }
        let sid = burg.state as usize;
        if sid == 0 || sid >= n_states || !is_target[sid] {
            continue;
        }
        let Some(st) = world.states.get(sid) else {
            continue;
        };
        if st.removed {
            continue;
        }
        let ci = burg.cell as usize;
        let biome = world.pack.cells.biome.get(ci).copied().unwrap_or(0);
        let h = world.pack.cells.height.get(ci).copied().unwrap_or(20);
        let religion = world.pack.cells.religion.get(ci).copied().unwrap_or(0);
        let center_rel = world
            .pack
            .cells
            .religion
            .get(st.center_cell as usize)
            .copied()
            .unwrap_or(0);
        let feat = world.pack.cells.feature_id.get(ci).copied().unwrap_or(0);
        let center_feat = world
            .pack
            .cells
            .feature_id
            .get(st.center_cell as usize)
            .copied()
            .unwrap_or(0);

        let mut m = (burg.population as f64 * urbanization) / 100.0;
        if burg.is_capital {
            m *= 1.2;
        }
        if burg.culture != st.culture {
            m /= if st.form == GovernmentForm::Union {
                1.2
            } else {
                2.0
            };
        }
        if religion != center_rel {
            m /= if st.form == GovernmentForm::Theocracy {
                2.2
            } else {
                1.4
            };
        }
        if feat != center_feat {
            m /= if st.kind == CultureType::Naval {
                1.2
            } else {
                1.8
            };
        }

        let cell_kind = classify_cell(biome, h);
        let haven = find_haven_cell(world, ci);

        for unit in options {
            if unit.urban <= 0.0 {
                continue;
            }
            let Some(&st_mod) = state_unit_mods[sid].get(&unit.name) else {
                continue;
            };
            if unit.naval && (burg.port_feature.is_none() || haven.is_none()) {
                continue;
            }
            let c_mod = cell_type_modifier(cell_kind, unit.unit_type(), true);
            let total = js_round(m * unit.urban as f64 * c_mod * st_mod * pop_rate) as u32;
            if total == 0 {
                continue;
            }
            let pos = if unit.naval {
                haven
                    .and_then(|hv| world.pack.points.get(hv).copied())
                    .unwrap_or(burg.position)
            } else {
                world.pack.points.get(ci).copied().unwrap_or(burg.position)
            };
            let mut merged = BTreeMap::new();
            merged.insert(unit.name.clone(), total);
            platoons_by_state[sid].push(Platoon {
                cell: burg.cell,
                a: total,
                t: total,
                x: pos[0],
                y: pos[1],
                unit_name: unit.name.clone(),
                naval: u8::from(unit.naval),
                separate: u8::from(unit.separate),
                merged_units: merged,
            });
        }
    }

    let expected = (3.0 * pop_rate).max(100.0);

    // 3. Merge platoons into regiments per state and serialize into `state.military`.
    for &sid in target_states {
        let mut nodes = std::mem::take(&mut platoons_by_state[sid]);

        // Fallback garrison at capital/center cell if population data was absent in a synthetic world.
        if nodes.is_empty() {
            if let Some(st) = world.states.get(sid) {
                let fallback_pop = ((st.rural_pop + st.urban_pop).max(5.0) * 20.0) as u32;
                let pos = world
                    .burgs
                    .iter()
                    .find(|b| !b.removed && b.state == st.id && b.is_capital)
                    .map(|b| (b.cell, b.position))
                    .unwrap_or_else(|| {
                        let p = world
                            .pack
                            .points
                            .get(st.center_cell as usize)
                            .copied()
                            .unwrap_or(st.pole_of_inaccessibility);
                        (st.center_cell, p)
                    });
                let mut u = BTreeMap::new();
                let inf = (fallback_pop * 6 / 10).max(50);
                let arc = (fallback_pop * 3 / 10).max(20);
                let cav = (fallback_pop / 10).max(10);
                u.insert("infantry".to_string(), inf);
                u.insert("archers".to_string(), arc);
                u.insert("cavalry".to_string(), cav);
                let tot = inf + arc + cav;
                nodes.push(Platoon {
                    cell: pos.0,
                    a: tot,
                    t: tot,
                    x: pos.1[0],
                    y: pos.1[1],
                    unit_name: "infantry".into(),
                    naval: 0,
                    separate: 0,
                    merged_units: u,
                });
            }
        }

        let regiments =
            cluster_platoons_into_regiments(world, sid as u16, nodes, expected, options);
        if let Some(st) = world.states.get_mut(sid) {
            st.military = regiments_to_value(&regiments);
        }
    }
}

fn cluster_platoons_into_regiments(
    world: &World,
    state_id: u16,
    mut nodes: Vec<Platoon>,
    expected: f64,
    options: &[MilitaryUnitOption],
) -> Vec<Regiment> {
    if nodes.is_empty() {
        return Vec::new();
    }

    // Form regiments starting from cells with fewest troops (FMG `nodes.sort((a,b) => a.a - b.a)`).
    nodes.sort_by_key(|p| p.a);

    let len = nodes.len();
    for idx in 0..len {
        if nodes[idx].t == 0 {
            continue;
        }
        let nx = nodes[idx].x;
        let ny = nodes[idx].y;
        let nt = nodes[idx].t;
        let ns = nodes[idx].separate;
        let nu = nodes[idx].unit_name.clone();

        // First look for overlapping mergeable node within radius 20.
        let mut target: Option<usize> = None;
        let mut best_d2 = 20.0_f32 * 20.0_f32;
        for (j, other) in nodes.iter().enumerate().take(len).skip(idx + 1) {
            if other.t == 0 || !mergeable(ns, &nu, other.separate, &other.unit_name) {
                continue;
            }
            let dx = other.x - nx;
            let dy = other.y - ny;
            let d2 = dx * dx + dy * dy;
            if d2 <= best_d2 {
                best_d2 = d2;
                target = Some(j);
            }
        }

        // Otherwise search within radius `(expected - nt) / (s ? 40 : 20)` if below expected size.
        if target.is_none() && (nt as f64) <= expected {
            let r = ((expected - nt as f64) / if ns != 0 { 40.0 } else { 20.0 }).max(1.0) as f32;
            let r2 = r * r;
            let mut best = f32::MAX;
            for (j, other) in nodes.iter().enumerate().take(len).skip(idx + 1) {
                if other.t == 0
                    || (other.t as f64) >= expected
                    || !mergeable(ns, &nu, other.separate, &other.unit_name)
                {
                    continue;
                }
                let dx = other.x - nx;
                let dy = other.y - ny;
                let d2 = dx * dx + dy * dy;
                if d2 <= r2 && d2 < best {
                    best = d2;
                    target = Some(j);
                }
            }
        }

        if let Some(t_idx) = target {
            let moved_units = std::mem::take(&mut nodes[idx].merged_units);
            let moved_t = nodes[idx].t;
            nodes[idx].t = 0;
            nodes[t_idx].t = nodes[t_idx].t.saturating_add(moved_t);
            for (k, v) in moved_units {
                *nodes[t_idx].merged_units.entry(k).or_insert(0) += v;
            }
        }
    }

    let mut survivors: Vec<Platoon> = nodes.into_iter().filter(|n| n.t > 0).collect();
    survivors.sort_by_key(|a| std::cmp::Reverse(a.t));

    let mut regiments: Vec<Regiment> = survivors
        .into_iter()
        .enumerate()
        .map(|(i, p)| {
            let x = rn(p.x as f64, 2) as f32;
            let y = rn(p.y as f64, 2) as f32;
            let dominant_type = dominant_unit_type(&p.merged_units, options, p.naval != 0);
            Regiment {
                i: i as u32,
                t: p.t,
                name: String::new(),
                a: p.t,
                s: p.separate,
                cell: p.cell,
                x,
                y,
                bx: x,
                by: y,
                u: p.merged_units,
                n: p.naval,
                unit_type: dominant_type,
                icon: String::new(),
                state: state_id,
                angle: 0.0,
            }
        })
        .collect();

    let mut land_counter = 0usize;
    let mut naval_counter = 0usize;
    for reg in &mut regiments {
        if reg.is_naval() {
            naval_counter += 1;
            reg.name = format!("{} Fleet", ordinal(naval_counter));
        } else {
            land_counter += 1;
            let proper = regiment_station_name(world, reg.cell);
            reg.name = match proper {
                Some(place) => format!("{} ({place}) Regiment", ordinal(land_counter)),
                None => format!("{} Regiment", ordinal(land_counter)),
            };
        }
        reg.icon = regiment_icon(world, reg, options);
    }

    regiments
}

fn find_haven_cell(world: &World, ci: usize) -> Option<usize> {
    if let Some(neibs) = world.pack.cells.adjacency.get(ci) {
        for &n in neibs {
            let ni = n as usize;
            if world.pack.cells.height.get(ni).copied().unwrap_or(20) < 20 {
                return Some(ni);
            }
        }
    }
    None
}

fn mergeable(s0: u8, u0: &str, s1: u8, u1: &str) -> bool {
    (s0 == 0 && s1 == 0) || u0 == u1
}

fn regiment_station_name(world: &World, cell: u32) -> Option<String> {
    let ci = cell as usize;
    let prov_id = world.pack.cells.province.get(ci).copied().unwrap_or(0);
    if prov_id > 0 {
        if let Some(p) = world.provinces.get(prov_id as usize) {
            if !p.removed && !p.name.is_empty() {
                return Some(p.name.clone());
            }
        }
    }
    let burg_id = world.pack.cells.burg.get(ci).copied().unwrap_or(0);
    if burg_id > 0 {
        if let Some(b) = world.burgs.get(burg_id as usize) {
            if !b.removed && !b.name.is_empty() {
                return Some(b.name.clone());
            }
        }
    }
    None
}

fn regiment_icon(world: &World, reg: &Regiment, options: &[MilitaryUnitOption]) -> String {
    if !reg.is_naval() && reg.u.is_empty() {
        return "🔰".to_string();
    }
    if !reg.is_naval() {
        let is_monarchy = world
            .states
            .get(reg.state as usize)
            .is_some_and(|s| s.form == GovernmentForm::Monarchy);
        let in_capital = world
            .pack
            .cells
            .burg
            .get(reg.cell as usize)
            .copied()
            .and_then(|bid| world.burgs.get(bid as usize))
            .is_some_and(|b| b.is_capital);
        if is_monarchy && in_capital {
            return "👑".to_string();
        }
    }
    let main_unit = reg
        .u
        .iter()
        .max_by_key(|(_, &count)| count)
        .map(|(name, _)| name.as_str());
    if let Some(name) = main_unit {
        if let Some(opt) = options.iter().find(|o| o.name == name) {
            return opt.icon.clone();
        }
    }
    if reg.is_naval() {
        "🌊".to_string()
    } else {
        "⚔️".to_string()
    }
}

fn dominant_unit_type(
    units: &BTreeMap<String, u32>,
    options: &[MilitaryUnitOption],
    is_naval: bool,
) -> String {
    if is_naval {
        return "naval".to_string();
    }
    let main_unit = units
        .iter()
        .max_by_key(|(_, &count)| count)
        .map(|(name, _)| name.as_str());
    if let Some(name) = main_unit {
        if let Some(opt) = options.iter().find(|o| o.name == name) {
            return opt.unit_type().to_string();
        }
    }
    "melee".to_string()
}

fn ordinal(n: usize) -> String {
    let rem100 = n % 100;
    let suffix = if (11..=13).contains(&rem100) {
        "th"
    } else {
        match n % 10 {
            1 => "st",
            2 => "nd",
            3 => "rd",
            _ => "th",
        }
    };
    format!("{n}{suffix}")
}

fn diplomacy_alert_rate(rel: DiplomacyRelation) -> f64 {
    match rel {
        DiplomacyRelation::Ally => -0.2,
        DiplomacyRelation::Friendly => -0.1,
        DiplomacyRelation::Neutral | DiplomacyRelation::Unknown | DiplomacyRelation::SelfX => 0.0,
        DiplomacyRelation::Suspicion => 0.1,
        DiplomacyRelation::Enemy => 1.0,
        DiplomacyRelation::Rival | DiplomacyRelation::Vassal => 0.5,
        DiplomacyRelation::Suzerain => -0.5,
    }
}

fn state_culture_modifier(unit_type: &str, kind: CultureType) -> f64 {
    match (unit_type, kind) {
        ("melee", CultureType::Nomadic) => 0.5,
        ("melee", CultureType::Highland) => 1.2,
        ("melee", CultureType::Naval) => 0.7,
        ("melee", CultureType::Hunting) => 1.2,
        ("melee", CultureType::River) => 1.1,

        ("ranged", CultureType::Nomadic) => 0.9,
        ("ranged", CultureType::Highland) => 1.3,
        ("ranged", CultureType::Naval) => 0.8,
        ("ranged", CultureType::Hunting) => 2.0,
        ("ranged", CultureType::River) => 0.8,

        ("mounted", CultureType::Nomadic) => 2.3,
        ("mounted", CultureType::Highland) => 0.6,
        ("mounted", CultureType::Lake) => 0.7,
        ("mounted", CultureType::Naval) => 0.3,
        ("mounted", CultureType::Hunting) => 0.7,
        ("mounted", CultureType::River) => 0.8,

        ("machinery", CultureType::Nomadic) => 0.8,
        ("machinery", CultureType::Highland) => 1.4,
        ("machinery", CultureType::Lake) => 1.1,
        ("machinery", CultureType::Naval) => 1.4,
        ("machinery", CultureType::Hunting) => 0.4,
        ("machinery", CultureType::River) => 1.1,

        ("naval", CultureType::Nomadic | CultureType::Highland) => 0.5,
        ("naval", CultureType::Lake | CultureType::River) => 1.2,
        ("naval", CultureType::Naval) => 1.8,
        ("naval", CultureType::Hunting) => 0.7,

        _ => 1.0,
    }
}

#[derive(Clone, Copy)]
enum CellKind {
    Generic,
    Nomadic,
    Wetland,
    Highland,
}

fn classify_cell(biome: u8, height: u8) -> CellKind {
    if matches!(biome, 1..=4) {
        CellKind::Nomadic
    } else if matches!(biome, 7..=9 | 12) {
        CellKind::Wetland
    } else if height >= 70 {
        CellKind::Highland
    } else {
        CellKind::Generic
    }
}

fn cell_type_modifier(kind: CellKind, unit_type: &str, is_burg: bool) -> f64 {
    match (kind, unit_type) {
        (CellKind::Generic, _) => 1.0,
        (CellKind::Nomadic, "melee") => {
            if is_burg {
                0.3
            } else {
                0.2
            }
        }
        (CellKind::Nomadic, "ranged") => {
            if is_burg {
                0.8
            } else {
                0.5
            }
        }
        (CellKind::Nomadic, "mounted") => 3.0,
        (CellKind::Nomadic, "machinery") => 0.4,
        (CellKind::Nomadic, "naval") => {
            if is_burg {
                1.0
            } else {
                0.3
            }
        }

        (CellKind::Wetland, "melee") => {
            if is_burg {
                1.0
            } else {
                0.8
            }
        }
        (CellKind::Wetland, "ranged") => {
            if is_burg {
                1.6
            } else {
                2.0
            }
        }
        (CellKind::Wetland, "mounted") => {
            if is_burg {
                0.2
            } else {
                0.3
            }
        }
        (CellKind::Wetland, "machinery") => 1.2,
        (CellKind::Wetland, "naval") => 1.0,

        (CellKind::Highland, "melee") => 1.2,
        (CellKind::Highland, "ranged") => {
            if is_burg {
                2.0
            } else {
                1.6
            }
        }
        (CellKind::Highland, "mounted") => 0.3,
        (CellKind::Highland, "machinery") => 3.0,
        (CellKind::Highland, "naval") => 1.0,

        _ => 1.0,
    }
}

// ---------------------------------------------------------------------------
// Battle Simulator (deterministic port of FMG `battle-screen.ts`)
// ---------------------------------------------------------------------------

/// Type of military engagement simulated by [`resolve_battle`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BattleType {
    Field,
    Siege,
    Naval,
    Ambush,
    Skirmish,
}

impl BattleType {
    pub const ALL: [BattleType; 5] = [
        BattleType::Field,
        BattleType::Siege,
        BattleType::Naval,
        BattleType::Ambush,
        BattleType::Skirmish,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Field => "Field Battle",
            Self::Siege => "Siege",
            Self::Naval => "Naval Battle",
            Self::Ambush => "Ambush",
            Self::Skirmish => "Skirmish",
        }
    }
}

/// Per-regiment outcome of a simulated battle.
#[derive(Debug, Clone, PartialEq)]
pub struct RegimentBattleOutcome {
    pub state_id: u16,
    pub regiment_id: u32,
    pub regiment_name: String,
    pub initial: BTreeMap<String, u32>,
    pub casualties: BTreeMap<String, u32>,
    pub survivors: BTreeMap<String, u32>,
    pub initial_total: u32,
    pub casualties_total: u32,
    pub survivors_total: u32,
}

/// Complete deterministic result of a simulated battle.
#[derive(Debug, Clone, PartialEq)]
pub struct BattleResult {
    pub battle_type: BattleType,
    pub rounds: u32,
    pub attacker_initial_power: f32,
    pub defender_initial_power: f32,
    pub attacker_morale: f32,
    pub defender_morale: f32,
    pub attacker_casualties_pct: f32,
    pub defender_casualties_pct: f32,
    pub outcome_summary: String,
    pub attackers: Vec<RegimentBattleOutcome>,
    pub defenders: Vec<RegimentBattleOutcome>,
    pub phase_log: Vec<String>,
}

/// Computes the effective combat power of a side's regiments for a given
/// [`BattleType`] (used for live power comparison bars in the UI).
pub fn compute_side_power(
    regiments: &[Regiment],
    battle_type: BattleType,
    is_attacker: bool,
) -> f32 {
    let phase = initial_phase(battle_type, is_attacker);
    let options = default_military_options();
    let mut joined: BTreeMap<String, u32> = BTreeMap::new();
    for r in regiments {
        for (k, &v) in &r.u {
            *joined.entry(k.clone()).or_insert(0) += v;
        }
    }
    phase_power(&joined, phase, &options) as f32
}

/// Deterministically resolves a multi-round battle between `attackers` and
/// `defenders` using `Alea(seed)`.
pub fn resolve_battle(
    attackers: &[Regiment],
    defenders: &[Regiment],
    battle_type: BattleType,
    seed: &str,
) -> BattleResult {
    let options = default_military_options();
    let mut rng = Alea::new(&format!("{seed}-battle"));

    let mut att_surv: Vec<BTreeMap<String, u32>> = attackers.iter().map(|r| r.u.clone()).collect();
    let mut def_surv: Vec<BTreeMap<String, u32>> = defenders.iter().map(|r| r.u.clone()).collect();

    let mut att_phase = initial_phase(battle_type, true);
    let mut def_phase = initial_phase(battle_type, false);

    let att_init_power = phase_power(&join_maps(&att_surv), att_phase, &options);
    let def_init_power = phase_power(&join_maps(&def_surv), def_phase, &options);

    // Initial morale from power ratio (FMG `getInitialMorale`).
    let power_diff = if att_init_power > 0.0 {
        def_init_power / att_init_power
    } else {
        10.0
    };
    let inv_diff = if def_init_power > 0.0 {
        att_init_power / def_init_power
    } else {
        10.0
    };
    let mut att_morale = minmax(100.0 - power_diff.powf(1.5) * 10.0 + 10.0, 50.0, 100.0);
    let mut def_morale = minmax(100.0 - inv_diff.powf(1.5) * 10.0 + 10.0, 50.0, 100.0);

    let mut att_cas_frac = 0.0_f64;
    let mut def_cas_frac = 0.0_f64;
    let mut phase_log: Vec<String> = Vec::new();
    let max_rounds: u32 = match battle_type {
        BattleType::Skirmish => 3,
        BattleType::Ambush => 5,
        BattleType::Field | BattleType::Naval => 6,
        BattleType::Siege => 8,
    };

    let mut rounds = 0u32;
    for round in 0..max_rounds {
        let att_power = phase_power(&join_maps(&att_surv), att_phase, &options);
        let def_power = phase_power(&join_maps(&def_surv), def_phase, &options);
        if att_power <= 0.0 || def_power <= 0.0 {
            break;
        }
        rounds = round + 1;

        let die_a = rng.rand(1.0, 6.0);
        let die_d = rng.rand(1.0, 6.0);
        let attack = att_power * (die_a / 10.0 + 0.4);
        let defense = def_power * (die_d / 10.0 + 0.4);
        let denom = (attack + defense).max(1e-6);

        let rate = phase_casualty_rate(att_phase).max(phase_casualty_rate(def_phase));
        let total_cas = (0.35 + rng.next_f64() * 0.65) * rate;
        let cas_a = (total_cas * defense) / denom;
        let cas_d = (total_cas * attack) / denom;

        apply_round_casualties(attackers, &mut att_surv, cas_a, &mut rng);
        apply_round_casualties(defenders, &mut def_surv, cas_d, &mut rng);
        att_cas_frac += cas_a;
        def_cas_frac += cas_d;

        att_morale = (att_morale - cas_a * 100.0 - 1.0).max(0.0);
        def_morale = (def_morale - cas_d * 100.0 - 1.0).max(0.0);

        phase_log.push(format!(
            "Round {rounds}: Attackers ({att_phase}, d6={die_a:.0}) vs Defenders ({def_phase}, d6={die_d:.0})"
        ));

        if att_morale <= 10.0 || def_morale <= 10.0 {
            break;
        }

        let next_att_power = phase_power(&join_maps(&att_surv), att_phase, &options);
        let next_def_power = phase_power(&join_maps(&def_surv), def_phase, &options);
        let ratio = if next_def_power > 0.0 {
            next_att_power / next_def_power
        } else {
            10.0
        };
        let (na, nd) = next_phases(
            battle_type,
            round + 1,
            att_phase,
            def_phase,
            att_morale,
            def_morale,
            ratio,
            &mut rng,
        );
        att_phase = na;
        def_phase = nd;
    }

    let att_outcomes = build_outcomes(attackers, &att_surv);
    let def_outcomes = build_outcomes(defenders, &def_surv);

    let att_init_tot: u32 = att_outcomes.iter().map(|o| o.initial_total).sum();
    let att_cas_tot: u32 = att_outcomes.iter().map(|o| o.casualties_total).sum();
    let def_init_tot: u32 = def_outcomes.iter().map(|o| o.initial_total).sum();
    let def_cas_tot: u32 = def_outcomes.iter().map(|o| o.casualties_total).sum();

    let att_pct = if att_init_tot > 0 {
        (att_cas_tot as f32 / att_init_tot as f32) * 100.0
    } else {
        0.0
    };
    let def_pct = if def_init_tot > 0 {
        (def_cas_tot as f32 / def_init_tot as f32) * 100.0
    } else {
        0.0
    };

    let outcome_summary = summarize_outcome(att_cas_frac, def_cas_frac);

    BattleResult {
        battle_type,
        rounds,
        attacker_initial_power: att_init_power as f32,
        defender_initial_power: def_init_power as f32,
        attacker_morale: att_morale as f32,
        defender_morale: def_morale as f32,
        attacker_casualties_pct: att_pct,
        defender_casualties_pct: def_pct,
        outcome_summary,
        attackers: att_outcomes,
        defenders: def_outcomes,
        phase_log,
    }
}

/// Applies a [`BattleResult`]'s casualties back into `world.states[*].military`.
pub fn apply_battle_result(world: &mut World, result: &BattleResult) {
    for outcome in result.attackers.iter().chain(result.defenders.iter()) {
        let Some(st) = world.states.get_mut(outcome.state_id as usize) else {
            continue;
        };
        let mut regs = regiments_from_value(&st.military);
        let mut changed = false;
        for reg in &mut regs {
            if reg.i == outcome.regiment_id {
                reg.u = outcome.survivors.clone();
                reg.recompute_total();
                changed = true;
                break;
            }
        }
        if changed {
            st.military = regiments_to_value(&regs);
        }
    }
}

fn build_outcomes(regs: &[Regiment], surv: &[BTreeMap<String, u32>]) -> Vec<RegimentBattleOutcome> {
    regs.iter()
        .enumerate()
        .map(|(i, r)| {
            let s = surv.get(i).cloned().unwrap_or_default();
            let mut casualties = BTreeMap::new();
            for (unit, &init_count) in &r.u {
                let left = s.get(unit).copied().unwrap_or(0);
                casualties.insert(unit.clone(), init_count.saturating_sub(left));
            }
            let initial_total: u32 = r.u.values().copied().sum();
            let survivors_total: u32 = s.values().copied().sum();
            let casualties_total = initial_total.saturating_sub(survivors_total);
            RegimentBattleOutcome {
                state_id: r.state,
                regiment_id: r.i,
                regiment_name: r.name.clone(),
                initial: r.u.clone(),
                casualties,
                survivors: s,
                initial_total,
                casualties_total,
                survivors_total,
            }
        })
        .collect()
}

fn apply_round_casualties(
    initial: &[Regiment],
    survivors: &mut [BTreeMap<String, u32>],
    casualties_frac: f64,
    rng: &mut Alea,
) {
    for (idx, reg) in initial.iter().enumerate() {
        let Some(surv_map) = survivors.get_mut(idx) else {
            continue;
        };
        for (unit, &init_count) in &reg.u {
            let cur = surv_map.get(unit).copied().unwrap_or(0);
            if cur == 0 {
                continue;
            }
            let randomness = 0.8 + rng.next_f64() * 0.4;
            let raw = (init_count as f64) * casualties_frac * randomness;
            let base = raw.floor();
            let died = (base + if rng.p(raw - base) { 1.0 } else { 0.0 }) as u32;
            let next = cur.saturating_sub(died);
            surv_map.insert(unit.clone(), next);
        }
    }
}

fn join_maps(maps: &[BTreeMap<String, u32>]) -> BTreeMap<String, u32> {
    let mut joined = BTreeMap::new();
    for m in maps {
        for (k, &v) in m {
            *joined.entry(k.clone()).or_insert(0) += v;
        }
    }
    joined
}

fn phase_power(forces: &BTreeMap<String, u32>, phase: &str, options: &[MilitaryUnitOption]) -> f64 {
    let mut total = 0.0_f64;
    for opt in options {
        let count = forces.get(&opt.name).copied().unwrap_or(0) as f64;
        if count > 0.0 {
            total += count * opt.power as f64 * phase_unit_modifier(phase, opt.unit_type());
        }
    }
    total / 100.0
}

fn initial_phase(battle_type: BattleType, is_attacker: bool) -> &'static str {
    match battle_type {
        BattleType::Field | BattleType::Skirmish => "skirmish",
        BattleType::Naval => "shelling",
        BattleType::Siege => {
            if is_attacker {
                "bombardment"
            } else {
                "defense"
            }
        }
        BattleType::Ambush => {
            if is_attacker {
                "shock"
            } else {
                "surprise"
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn next_phases(
    battle_type: BattleType,
    round: u32,
    prev_a: &'static str,
    prev_d: &'static str,
    morale_a: f64,
    morale_d: f64,
    power_ratio: f64,
    rng: &mut Alea,
) -> (&'static str, &'static str) {
    if rng.p(1.0 - morale_a / 25.0) {
        return ("retreat", "pursue");
    }
    if rng.p(1.0 - morale_d / 25.0) {
        return ("pursue", "retreat");
    }
    match battle_type {
        BattleType::Skirmish => ("skirmish", "skirmish"),
        BattleType::Field => {
            if prev_a == "skirmish" && rng.p(0.6 - (round as f64) * 0.15) {
                ("skirmish", "skirmish")
            } else {
                ("melee", "melee")
            }
        }
        BattleType::Naval => {
            if prev_a == "boarding" || rng.p((round as f64) * 0.25) {
                ("boarding", "boarding")
            } else {
                ("shelling", "shelling")
            }
        }
        BattleType::Siege => {
            if power_ratio > 1.2 || round >= 2 {
                ("storming", "defense")
            } else {
                ("bombardment", "defense")
            }
        }
        BattleType::Ambush => {
            if prev_d == "surprise" && round < 2 {
                ("shock", "surprise")
            } else {
                ("melee", "melee")
            }
        }
    }
}

fn phase_casualty_rate(phase: &str) -> f64 {
    match phase {
        "skirmish" | "shelling" | "sortie" => 0.1,
        "melee" | "boarding" | "storming" | "defense" => 0.2,
        "pursue" | "retreat" | "surprise" | "shock" => 0.3,
        "bombardment" => 0.08,
        _ => 0.15,
    }
}

fn phase_unit_modifier(phase: &str, unit_type: &str) -> f64 {
    match (phase, unit_type) {
        ("skirmish", "melee") => 0.2,
        ("skirmish", "ranged") => 2.4,
        ("skirmish", "mounted") => 0.1,
        ("skirmish", "machinery") => 3.0,
        ("skirmish", "naval") => 1.0,

        ("melee", "melee") => 2.0,
        ("melee", "ranged") => 1.2,
        ("melee", "mounted") => 1.5,
        ("melee", "machinery") => 0.5,
        ("melee", "naval") => 0.2,

        ("pursue", "melee") => 1.0,
        ("pursue", "ranged") => 1.0,
        ("pursue", "mounted") => 4.0,
        ("pursue", "machinery") => 0.05,
        ("pursue", "naval") => 1.0,

        ("retreat", "melee") => 0.1,
        ("retreat", "ranged") => 0.01,
        ("retreat", "mounted") => 0.5,
        ("retreat", "machinery") => 0.01,
        ("retreat", "naval") => 0.2,

        ("shelling", "machinery" | "naval") => 2.0,
        ("shelling", "ranged") => 0.2,
        ("shelling", _) => 0.05,

        ("boarding", "melee") => 1.0,
        ("boarding", "ranged" | "mounted" | "naval") => 0.5,
        ("boarding", _) => 0.1,

        ("bombardment", "machinery") => 3.0,
        ("bombardment", "naval") => 1.0,
        ("bombardment", "ranged") => 0.5,
        ("bombardment", _) => 0.2,

        ("storming", "melee" | "machinery") => 1.0,
        ("storming", "ranged") => 0.6,
        ("storming", "mounted") => 0.5,
        ("storming", _) => 0.1,

        ("defense", "ranged") => 3.0,
        ("defense", "melee") => 2.0,
        ("defense", "mounted" | "machinery") => 1.0,
        ("defense", _) => 0.1,

        ("surprise", "ranged") => 2.4,
        ("surprise", "melee") => 2.0,
        ("surprise", _) => 1.0,

        ("shock", "melee" | "ranged" | "mounted") => 0.5,
        ("shock", "machinery") => 0.4,
        ("shock", _) => 0.3,

        _ => 1.0,
    }
}

fn summarize_outcome(att_cas: f64, def_cas: f64) -> String {
    let max_c = att_cas.max(def_cas);
    let total = att_cas + def_cas;
    if total <= 1e-6 {
        return "Standoff".to_string();
    }
    if max_c < 0.05 {
        return "Minor skirmishes".to_string();
    }
    let rel = def_cas / total;
    if rel > 0.85 {
        "Attackers decisive victory".to_string()
    } else if rel > 0.6 {
        "Attackers victory".to_string()
    } else if rel > 0.4 {
        "Stalemate".to_string()
    } else if rel > 0.15 {
        "Defenders victory".to_string()
    } else {
        "Defenders decisive victory".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vor_core::entities::burg::Burg;
    use vor_core::entities::state::State;

    fn sample_world_with_pop() -> World {
        let mut w = World::default();
        w.settings.population_rate = 1000.0;
        w.settings.urbanization = 1.0;

        w.pack.points = vec![
            [100.0, 100.0],
            [110.0, 105.0],
            [300.0, 200.0],
            [310.0, 205.0],
        ];
        w.pack.cells.height = vec![35, 10, 40, 10];
        w.pack.cells.population = vec![12.0, 0.0, 15.0, 0.0];
        w.pack.cells.state = vec![1, 0, 2, 0];
        w.pack.cells.biome = vec![5, 0, 5, 0];
        w.pack.cells.culture = vec![1, 0, 2, 0];
        w.pack.cells.religion = vec![1, 0, 2, 0];
        w.pack.cells.feature_id = vec![1, 2, 1, 2];
        w.pack.cells.adjacency = vec![vec![1], vec![0], vec![3], vec![2]];
        w.pack.cells.province = vec![0, 0, 0, 0];
        w.pack.cells.burg = vec![1, 0, 2, 0];

        w.states.push(State::placeholder());
        for i in 1..=2u16 {
            let mut s = State::placeholder();
            s.id = i;
            s.name = format!("Kingdom{i}");
            s.form = GovernmentForm::Monarchy;
            s.area_px = 1000;
            s.expansionism = 1.5;
            s.center_cell = if i == 1 { 0 } else { 2 };
            s.culture = i;
            s.neighbors = vec![if i == 1 { 2 } else { 1 }];
            w.states.push(s);
        }

        w.burgs.push(Burg::default());
        for i in 1..=2u16 {
            let mut b = Burg::default();
            b.id = i;
            b.name = format!("Capital{i}");
            b.state = i;
            b.culture = i;
            b.cell = if i == 1 { 0 } else { 2 };
            b.position = w.pack.points[b.cell as usize];
            b.is_capital = true;
            b.population = 20.0;
            b.port_feature = Some(2);
            w.burgs.push(b);
        }

        w
    }

    #[test]
    fn generate_military_is_deterministic_and_creates_regiments() {
        let mut w1 = sample_world_with_pop();
        let mut w2 = sample_world_with_pop();
        crate::diplomacy::generate_diplomacy(&mut w1, "mil-seed");
        crate::diplomacy::generate_diplomacy(&mut w2, "mil-seed");
        generate_military(&mut w1, "mil-seed");
        generate_military(&mut w2, "mil-seed");

        assert_eq!(w1.states[1].military, w2.states[1].military);
        assert_eq!(w1.states[2].military, w2.states[2].military);

        let regs1 = regiments_from_value(&w1.states[1].military);
        assert!(!regs1.is_empty());
        assert!(regs1.iter().any(|r| !r.is_naval() && r.a > 0));
        assert!(regs1.iter().any(|r| r.is_naval() && r.a > 0));
    }

    #[test]
    fn resolve_battle_is_deterministic_and_applies_casualties() {
        let mut w = sample_world_with_pop();
        crate::diplomacy::generate_diplomacy(&mut w, "bat-seed");
        generate_military(&mut w, "bat-seed");

        let att = regiments_from_value(&w.states[1].military);
        let def = regiments_from_value(&w.states[2].military);
        let r1 = resolve_battle(&att[..1], &def[..1], BattleType::Field, "battle-77");
        let r2 = resolve_battle(&att[..1], &def[..1], BattleType::Field, "battle-77");
        assert_eq!(r1, r2);
        assert!(r1.rounds > 0);
        assert!(r1.attackers[0].casualties_total > 0 || r1.defenders[0].casualties_total > 0);

        let before_total = att[0].a;
        apply_battle_result(&mut w, &r1);
        let after = regiments_from_value(&w.states[1].military);
        assert_eq!(after[0].a, before_total - r1.attackers[0].casualties_total);
    }
}
