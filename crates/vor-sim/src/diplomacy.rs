//! Deterministic diplomacy & campaign generator and mutators.
//!
//! Port of Azgaar FMG's `StatesGenerator.generateDiplomacy()` (`states-generator.ts`),
//! using seeded `Alea` PRNG so identical seeds produce identical diplomacy matrices,
//! chronicles, and campaigns.

use serde_json::Value;
use vor_core::entities::culture::CultureType;
use vor_core::military::{
    campaigns_from_value, campaigns_to_value, diplomacy_row_from_value, diplomacy_row_to_value,
    Campaign, DiplomacyRelation,
};
use vor_core::World;

use crate::rng::Alea;

/// Extracts the world's current year from `settings.options["year"]`, defaulting to 1000.
pub fn world_year(world: &World) -> i32 {
    world
        .settings
        .options
        .as_object()
        .and_then(|o| o.get("year"))
        .and_then(|v| v.as_i64())
        .map(|y| y as i32)
        .unwrap_or(1000)
}

/// Generates diplomatic relations, chronicles, and initial war campaigns if active
/// states do not already have diplomacy data (imported `.map` files keep theirs).
pub fn generate_diplomacy(world: &mut World, seed: &str) {
    let has_existing = world
        .states
        .iter()
        .skip(1)
        .any(|s| !s.removed && s.diplomacy.as_array().is_some_and(|a| !a.is_empty()));
    if has_existing {
        return;
    }
    generate_diplomacy_inner(world, seed);
}

/// Clears existing diplomacy & campaigns and regenerates them deterministically.
pub fn regenerate_diplomacy(world: &mut World, seed: &str) {
    for st in &mut world.states {
        st.diplomacy = Value::Null;
        st.campaigns = Value::Array(Vec::new());
    }
    generate_diplomacy_inner(world, seed);
}

fn generate_diplomacy_inner(world: &mut World, seed: &str) {
    let n_states = world.states.len();
    if n_states < 2 {
        return;
    }

    let mut rng = Alea::new(&format!("{seed}-diplomacy"));

    // Pre-calculate state areas (use area_px if populated, else sum pack cell areas).
    let mut state_areas = vec![0.0_f64; n_states];
    let mut any_area = false;
    for st in world.states.iter().skip(1) {
        if !st.removed && st.area_px > 0 {
            let idx = st.id as usize;
            if idx < n_states {
                state_areas[idx] = st.area_px as f64;
                any_area = true;
            }
        }
    }
    if !any_area {
        let cell_count = world.pack.cells.state.len();
        for ci in 0..cell_count {
            let h = world.pack.cells.height.get(ci).copied().unwrap_or(0);
            let sid = world.pack.cells.state.get(ci).copied().unwrap_or(0) as usize;
            if h >= 20 && sid > 0 && sid < n_states {
                let a = world.pack.cells.area_px.get(ci).copied().unwrap_or(1) as f64;
                state_areas[sid] += a.max(1.0);
            }
        }
    }

    // Ensure every active state has a non-zero area fallback.
    let mut valid_ids: Vec<usize> = Vec::new();
    for st in world.states.iter().skip(1) {
        let idx = st.id as usize;
        if !st.removed && idx > 0 && idx < n_states {
            if state_areas[idx] <= 0.0 {
                state_areas[idx] = (st.cell_count.max(1) as f64) * 10.0;
            }
            valid_ids.push(idx);
        }
    }

    // Initialize N x N matrix filled with SelfX ("x").
    let mut matrix = vec![vec![DiplomacyRelation::SelfX; n_states]; n_states];
    let mut chronicle: Vec<Vec<String>> = Vec::new();

    if valid_ids.len() < 2 {
        write_matrix_and_chronicle(world, &matrix, &chronicle);
        return;
    }

    let area_mean: f64 =
        valid_ids.iter().map(|&i| state_areas[i]).sum::<f64>() / valid_ids.len() as f64;

    // Base FMG weight tables.
    const NEIBS: &[(DiplomacyRelation, f64)] = &[
        (DiplomacyRelation::Ally, 1.0),
        (DiplomacyRelation::Friendly, 2.0),
        (DiplomacyRelation::Neutral, 1.0),
        (DiplomacyRelation::Suspicion, 10.0),
        (DiplomacyRelation::Rival, 9.0),
    ];
    const NEIBS_OF_NEIBS: &[(DiplomacyRelation, f64)] = &[
        (DiplomacyRelation::Ally, 10.0),
        (DiplomacyRelation::Friendly, 8.0),
        (DiplomacyRelation::Neutral, 5.0),
        (DiplomacyRelation::Suspicion, 1.0),
    ];
    const FAR: &[(DiplomacyRelation, f64)] = &[
        (DiplomacyRelation::Friendly, 1.0),
        (DiplomacyRelation::Neutral, 12.0),
        (DiplomacyRelation::Suspicion, 2.0),
        (DiplomacyRelation::Unknown, 6.0),
    ];
    const NAVALS: &[(DiplomacyRelation, f64)] = &[
        (DiplomacyRelation::Neutral, 1.0),
        (DiplomacyRelation::Suspicion, 2.0),
        (DiplomacyRelation::Rival, 1.0),
        (DiplomacyRelation::Unknown, 1.0),
    ];

    // Generic relations pass.
    for f in 1..n_states {
        let Some(st_f) = world.states.get(f) else {
            continue;
        };
        if st_f.removed {
            continue;
        }

        // Vassals copy relations from their suzerain.
        if let Some(suzerain) = matrix[f]
            .iter()
            .position(|&r| r == DiplomacyRelation::Vassal)
        {
            for i in 1..n_states {
                if i == f || i == suzerain {
                    continue;
                }
                let mut rel = matrix[suzerain][i];
                if rel == DiplomacyRelation::Suzerain {
                    rel = DiplomacyRelation::Ally;
                }
                matrix[f][i] = rel;
                for (e, row_e) in matrix.iter_mut().enumerate().take(n_states).skip(1) {
                    if e == f || e == suzerain {
                        continue;
                    }
                    let e_to_suz = row_e[suzerain];
                    if e_to_suz == DiplomacyRelation::Suzerain
                        || e_to_suz == DiplomacyRelation::Vassal
                    {
                        continue;
                    }
                    row_e[f] = e_to_suz;
                }
            }
            continue;
        }

        for t in (f + 1)..n_states {
            let Some(st_t) = world.states.get(t) else {
                continue;
            };
            if st_t.removed {
                continue;
            }

            if let Some(suzerain) = matrix[t]
                .iter()
                .position(|&r| r == DiplomacyRelation::Vassal)
            {
                matrix[f][t] = matrix[f][suzerain];
                matrix[t][f] = matrix[f][suzerain].reciprocal();
                continue;
            }

            let f_feat = world
                .pack
                .cells
                .feature_id
                .get(st_f.center_cell as usize)
                .copied()
                .unwrap_or(0);
            let t_feat = world
                .pack
                .cells
                .feature_id
                .get(st_t.center_cell as usize)
                .copied()
                .unwrap_or(0);

            let naval = st_f.kind == CultureType::Naval
                && st_t.kind == CultureType::Naval
                && f_feat != t_feat;
            let neib = !naval && st_f.neighbors.contains(&(t as u16));
            let neib_of_neib = !naval
                && !neib
                && st_f.neighbors.iter().any(|&nid| {
                    world
                        .states
                        .get(nid as usize)
                        .is_some_and(|ns| ns.neighbors.contains(&(t as u16)))
                });

            let base_table = if naval {
                NAVALS
            } else if neib {
                NEIBS
            } else if neib_of_neib {
                NEIBS_OF_NEIBS
            } else {
                FAR
            };

            // Culture & religion affinity gently shifts weights toward friendly/ally
            // when states share culture or religion.
            let f_rel = world
                .pack
                .cells
                .religion
                .get(st_f.center_cell as usize)
                .copied()
                .unwrap_or(0);
            let t_rel = world
                .pack
                .cells
                .religion
                .get(st_t.center_cell as usize)
                .copied()
                .unwrap_or(0);
            let same_culture = st_f.culture > 0 && st_f.culture == st_t.culture;
            let same_religion = f_rel > 0 && f_rel == t_rel;

            let mut status = pick_weighted(base_table, same_culture, same_religion, &mut rng);

            // Vassalage for much smaller neighbor.
            if neib
                && rng.p(0.8)
                && state_areas[f] > area_mean
                && state_areas[t] < area_mean
                && state_areas[t] > 0.0
                && state_areas[f] / state_areas[t] > 2.0
            {
                status = DiplomacyRelation::Vassal;
            }

            matrix[f][t] = status.reciprocal();
            matrix[t][f] = status;
        }
    }

    // Declare initial wars between Rivals and record campaigns + chronicle.
    let year = world_year(world);
    let mut campaigns_by_state: Vec<Vec<Campaign>> = vec![Vec::new(); n_states];

    for attacker in 1..n_states {
        if world.states.get(attacker).is_none_or(|s| s.removed) {
            continue;
        }
        let ad = &matrix[attacker];
        if !ad.contains(&DiplomacyRelation::Rival)
            || ad.contains(&DiplomacyRelation::Vassal)
            || ad.contains(&DiplomacyRelation::Enemy)
        {
            continue;
        }

        let rivals: Vec<usize> = ad
            .iter()
            .enumerate()
            .filter_map(|(d, &r)| {
                if d > 0
                    && r == DiplomacyRelation::Rival
                    && !matrix[d].contains(&DiplomacyRelation::Vassal)
                {
                    Some(d)
                } else {
                    None
                }
            })
            .collect();
        let Some(&defender) = rng.ra(&rivals) else {
            continue;
        };

        let exp_a = world
            .states
            .get(attacker)
            .map(|s| s.expansionism.max(0.1) as f64)
            .unwrap_or(1.0);
        let exp_d = world
            .states
            .get(defender)
            .map(|s| s.expansionism.max(0.1) as f64)
            .unwrap_or(1.0);
        let mut ap = state_areas[attacker] * exp_a;
        let mut dp = state_areas[defender] * exp_d;
        if ap < dp * rng.gauss(1.6, 0.8, 0.0, 10.0, 2) {
            continue;
        }

        let an = world
            .states
            .get(attacker)
            .map(|s| s.name.clone())
            .unwrap_or_else(|| format!("State {attacker}"));
        let dn = world
            .states
            .get(defender)
            .map(|s| s.name.clone())
            .unwrap_or_else(|| format!("State {defender}"));

        let mut attackers = vec![attacker];
        let mut defenders = vec![defender];

        let war_name = format!("{an}-{}ian War", trim_vowels(&dn));
        let start = year - rng.gauss(2.0, 3.0, 0.0, 10.0, 0) as i32;
        let mut war_log = vec![
            war_name.clone(),
            format!("{an} declared a war on its rival {dn}"),
        ];
        let campaign = Campaign {
            name: war_name,
            start,
            end: 0,
            attacker: attacker as u16,
            defender: defender as u16,
        };
        campaigns_by_state[attacker].push(campaign.clone());
        campaigns_by_state[defender].push(campaign);

        // Attacker vassals join.
        for (d, &rel) in matrix[attacker].iter().enumerate().take(n_states).skip(1) {
            if rel == DiplomacyRelation::Suzerain {
                attackers.push(d);
                let vn = state_name(world, d);
                war_log.push(format!(
                    "{an}'s vassal {vn} joined the war on attackers side"
                ));
            }
        }
        // Defender vassals join.
        for (d, &rel) in matrix[defender].iter().enumerate().take(n_states).skip(1) {
            if rel == DiplomacyRelation::Suzerain {
                defenders.push(d);
                let vn = state_name(world, d);
                war_log.push(format!(
                    "{dn}'s vassal {vn} joined the war on defenders side"
                ));
            }
        }

        ap = attackers
            .iter()
            .map(|&a| state_areas[a] * state_exp(world, a))
            .sum();
        dp = defenders
            .iter()
            .map(|&d| state_areas[d] * state_exp(world, d))
            .sum();

        // Defender allies join (or sever pact if frightened).
        let def_allies: Vec<usize> = (1..n_states)
            .filter(|&d| {
                matrix[defender][d] == DiplomacyRelation::Ally
                    && !matrix[d].contains(&DiplomacyRelation::Vassal)
            })
            .collect();
        for d in def_allies {
            let ally_name = state_name(world, d);
            if matrix[d][attacker] != DiplomacyRelation::Rival
                && dp > 0.0
                && ap / dp > 2.0 * rng.gauss(1.6, 0.8, 0.0, 10.0, 2)
            {
                let reason = if matrix[d].contains(&DiplomacyRelation::Enemy) {
                    "Being already at war,".to_string()
                } else {
                    format!("Frightened by {an},")
                };
                war_log.push(format!(
                    "{reason} {ally_name} severed the defense pact with {dn}"
                ));
                matrix[defender][d] = DiplomacyRelation::Suspicion;
                matrix[d][defender] = DiplomacyRelation::Suspicion;
                continue;
            }
            defenders.push(d);
            dp += state_areas[d] * state_exp(world, d);
            war_log.push(format!(
                "{dn}'s ally {ally_name} joined the war on defenders side"
            ));
            for v in 1..n_states {
                if matrix[d][v] == DiplomacyRelation::Suzerain {
                    defenders.push(v);
                    dp += state_areas[v] * state_exp(world, v);
                    let vn = state_name(world, v);
                    war_log.push(format!(
                        "{ally_name}'s vassal {vn} joined the war on defenders side"
                    ));
                }
            }
        }

        // Attacker allies join if conditions hold.
        let att_allies: Vec<usize> = (1..n_states)
            .filter(|&d| {
                matrix[attacker][d] == DiplomacyRelation::Ally
                    && !matrix[d].contains(&DiplomacyRelation::Vassal)
                    && !defenders.contains(&d)
            })
            .collect();
        for d in att_allies {
            let ally_name = state_name(world, d);
            if matrix[d][defender] != DiplomacyRelation::Rival && (rng.p(0.2) || ap <= dp * 1.2) {
                war_log.push(format!("{an}'s ally {ally_name} avoided entering the war"));
                continue;
            }
            let has_defender_ally = (1..n_states)
                .any(|a| matrix[d][a] == DiplomacyRelation::Ally && defenders.contains(&a));
            if has_defender_ally {
                war_log.push(format!(
                    "{an}'s ally {ally_name} did not join the war as its allies are in war on both sides"
                ));
                continue;
            }
            attackers.push(d);
            ap += state_areas[d] * state_exp(world, d);
            war_log.push(format!(
                "{an}'s ally {ally_name} joined the war on attackers side"
            ));
            for v in 1..n_states {
                if matrix[d][v] == DiplomacyRelation::Suzerain {
                    attackers.push(v);
                    ap += state_areas[v] * state_exp(world, v);
                    let vn = state_name(world, v);
                    war_log.push(format!(
                        "{ally_name}'s vassal {vn} joined the war on attackers side"
                    ));
                }
            }
        }

        // Mark all attacker-defender pairs as Enemy.
        for &a in &attackers {
            for &d in &defenders {
                if a != d {
                    matrix[a][d] = DiplomacyRelation::Enemy;
                    matrix[d][a] = DiplomacyRelation::Enemy;
                }
            }
        }
        chronicle.push(war_log);
    }

    write_matrix_and_chronicle(world, &matrix, &chronicle);
    for (idx, camps) in campaigns_by_state.into_iter().enumerate().skip(1) {
        if let Some(st) = world.states.get_mut(idx) {
            st.campaigns = campaigns_to_value(&camps);
        }
    }
}

/// Updates the diplomatic relation between `state_a` and `state_b` symmetrically
/// (`Vassal` ↔ `Suzerain`, identical for all other relations), appends a record
/// to the diplomacy chronicle in `states[0].diplomacy`, and creates or ends
/// war campaigns on `Enemy` transitions.
pub fn set_relation(world: &mut World, state_a: u16, state_b: u16, rel: DiplomacyRelation) {
    let a = state_a as usize;
    let b = state_b as usize;
    let n = world.states.len();
    if a == 0 || b == 0 || a == b || a >= n || b >= n {
        return;
    }

    ensure_diplomacy_row_len(world, a, n);
    ensure_diplomacy_row_len(world, b, n);

    let prev = world
        .states
        .get(a)
        .map(|s| diplomacy_row_from_value(&s.diplomacy))
        .and_then(|row| row.get(b).copied())
        .unwrap_or(DiplomacyRelation::Neutral);

    if prev == rel {
        return;
    }

    if let Some(st_a) = world.states.get_mut(a) {
        let mut row = diplomacy_row_from_value(&st_a.diplomacy);
        if b < row.len() {
            row[b] = rel;
        }
        st_a.diplomacy = diplomacy_row_to_value(&row);
    }
    if let Some(st_b) = world.states.get_mut(b) {
        let mut row = diplomacy_row_from_value(&st_b.diplomacy);
        if a < row.len() {
            row[a] = rel.reciprocal();
        }
        st_b.diplomacy = diplomacy_row_to_value(&row);
    }

    let name_a = state_name(world, a);
    let name_b = state_name(world, b);
    let year = world_year(world);

    // Update campaigns on Enemy transitions.
    if rel == DiplomacyRelation::Enemy && prev != DiplomacyRelation::Enemy {
        let war_name = format!("{name_a}-{}ian War", trim_vowels(&name_b));
        let campaign = Campaign {
            name: war_name.clone(),
            start: year,
            end: 0,
            attacker: state_a,
            defender: state_b,
        };
        push_campaign(world, a, campaign.clone());
        push_campaign(world, b, campaign);
        append_chronicle(
            world,
            vec![
                war_name,
                format!("{name_a} declared war on {name_b} in year {year}"),
            ],
        );
    } else if prev == DiplomacyRelation::Enemy && rel != DiplomacyRelation::Enemy {
        end_ongoing_campaigns(world, a, state_a, state_b, year);
        end_ongoing_campaigns(world, b, state_a, state_b, year);
        append_chronicle(
            world,
            vec![
                format!("Peace of {name_a}-{name_b}"),
                format!(
                    "{name_a} and {name_b} ended hostilities ({}) in year {year}",
                    rel.as_fmg_str()
                ),
            ],
        );
    } else {
        append_chronicle(
            world,
            vec![
                format!("{name_a}–{name_b} Treaty"),
                format!(
                    "{name_a} set diplomatic status with {name_b} to {} ({} reciprocal)",
                    rel.as_fmg_str(),
                    rel.reciprocal().as_fmg_str()
                ),
            ],
        );
    }
}

/// Resets all non-self active diplomatic relations of `state_id` to `Neutral`.
pub fn reset_state_diplomacy(world: &mut World, state_id: u16) {
    let a = state_id as usize;
    let n = world.states.len();
    if a == 0 || a >= n {
        return;
    }
    let year = world_year(world);
    ensure_diplomacy_row_len(world, a, n);

    for b in 1..n {
        if b == a || world.states.get(b).is_none_or(|s| s.removed) {
            continue;
        }
        ensure_diplomacy_row_len(world, b, n);

        if let Some(st_a) = world.states.get_mut(a) {
            let mut row = diplomacy_row_from_value(&st_a.diplomacy);
            if b < row.len() {
                row[b] = DiplomacyRelation::Neutral;
            }
            st_a.diplomacy = diplomacy_row_to_value(&row);
        }
        if let Some(st_b) = world.states.get_mut(b) {
            let mut row = diplomacy_row_from_value(&st_b.diplomacy);
            if a < row.len() {
                row[a] = DiplomacyRelation::Neutral;
            }
            st_b.diplomacy = diplomacy_row_to_value(&row);
        }
        end_ongoing_campaigns(world, a, state_id, b as u16, year);
        end_ongoing_campaigns(world, b, state_id, b as u16, year);
    }

    let name_a = state_name(world, a);
    append_chronicle(
        world,
        vec![
            format!("{name_a} Neutrality"),
            format!("{name_a} reset all diplomatic relations to Neutral"),
        ],
    );
}

fn ensure_diplomacy_row_len(world: &mut World, idx: usize, n: usize) {
    let Some(st) = world.states.get_mut(idx) else {
        return;
    };
    let mut row = diplomacy_row_from_value(&st.diplomacy);
    if row.len() < n {
        row.resize(n, DiplomacyRelation::Neutral);
        if !row.is_empty() {
            row[0] = DiplomacyRelation::SelfX;
        }
        if idx < row.len() {
            row[idx] = DiplomacyRelation::SelfX;
        }
        st.diplomacy = diplomacy_row_to_value(&row);
    }
}

fn write_matrix_and_chronicle(
    world: &mut World,
    matrix: &[Vec<DiplomacyRelation>],
    chronicle: &[Vec<String>],
) {
    if let Some(neutral) = world.states.first_mut() {
        neutral.diplomacy = Value::Array(
            chronicle
                .iter()
                .map(|entry| Value::Array(entry.iter().map(|s| Value::from(s.clone())).collect()))
                .collect(),
        );
    }
    for (idx, row) in matrix.iter().enumerate().skip(1) {
        if let Some(st) = world.states.get_mut(idx) {
            if !st.removed {
                st.diplomacy = diplomacy_row_to_value(row);
            }
        }
    }
}

fn append_chronicle(world: &mut World, entry: Vec<String>) {
    let Some(neutral) = world.states.first_mut() else {
        return;
    };
    if !neutral.diplomacy.is_array() {
        neutral.diplomacy = Value::Array(Vec::new());
    }
    if let Some(arr) = neutral.diplomacy.as_array_mut() {
        arr.push(Value::Array(entry.into_iter().map(Value::from).collect()));
    }
}

fn push_campaign(world: &mut World, state_idx: usize, campaign: Campaign) {
    let Some(st) = world.states.get_mut(state_idx) else {
        return;
    };
    let mut camps = campaigns_from_value(&st.campaigns);
    let already_active = camps.iter().any(|c| {
        c.end == 0
            && ((c.attacker == campaign.attacker && c.defender == campaign.defender)
                || (c.attacker == campaign.defender && c.defender == campaign.attacker))
    });
    if !already_active {
        camps.push(campaign);
        st.campaigns = campaigns_to_value(&camps);
    }
}

fn end_ongoing_campaigns(
    world: &mut World,
    state_idx: usize,
    state_a: u16,
    state_b: u16,
    end_year: i32,
) {
    let Some(st) = world.states.get_mut(state_idx) else {
        return;
    };
    let mut camps = campaigns_from_value(&st.campaigns);
    let mut changed = false;
    for c in &mut camps {
        if c.end == 0
            && ((c.attacker == state_a && c.defender == state_b)
                || (c.attacker == state_b && c.defender == state_a))
        {
            c.end = end_year.max(c.start);
            changed = true;
        }
    }
    if changed {
        st.campaigns = campaigns_to_value(&camps);
    }
}

fn pick_weighted(
    table: &[(DiplomacyRelation, f64)],
    same_culture: bool,
    same_religion: bool,
    rng: &mut Alea,
) -> DiplomacyRelation {
    let mut total = 0.0_f64;
    let mut weights = Vec::with_capacity(table.len());
    for &(rel, w) in table {
        let mut adj = w;
        if same_culture && matches!(rel, DiplomacyRelation::Ally | DiplomacyRelation::Friendly) {
            adj *= 1.35;
        }
        if same_religion && matches!(rel, DiplomacyRelation::Ally | DiplomacyRelation::Friendly) {
            adj *= 1.2;
        }
        if !same_religion && matches!(rel, DiplomacyRelation::Suspicion | DiplomacyRelation::Rival)
        {
            adj *= 1.1;
        }
        total += adj;
        weights.push((rel, adj));
    }
    if total <= 0.0 {
        return DiplomacyRelation::Neutral;
    }
    let mut roll = rng.next_f64() * total;
    for (rel, w) in weights {
        roll -= w;
        if roll <= 0.0 {
            return rel;
        }
    }
    table
        .last()
        .map(|&(r, _)| r)
        .unwrap_or(DiplomacyRelation::Neutral)
}

fn state_name(world: &World, idx: usize) -> String {
    world
        .states
        .get(idx)
        .map(|s| s.name.clone())
        .unwrap_or_else(|| format!("State {idx}"))
}

fn state_exp(world: &World, idx: usize) -> f64 {
    world
        .states
        .get(idx)
        .map(|s| s.expansionism.max(0.1) as f64)
        .unwrap_or(1.0)
}

fn trim_vowels(name: &str) -> String {
    let trimmed = name.trim_end_matches(|c: char| {
        matches!(c.to_ascii_lowercase(), 'a' | 'e' | 'i' | 'o' | 'u' | 'y')
    });
    if trimmed.is_empty() {
        name.to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vor_core::entities::state::State;

    fn sample_world() -> World {
        let mut w = World::default();
        w.states.push(State::placeholder());
        for i in 1..=5u16 {
            let mut s = State::placeholder();
            s.id = i;
            s.name = format!("Realm{i}");
            s.area_px = (i as u32) * 500;
            s.expansionism = 1.0 + (i as f32) * 0.25;
            s.culture = if i <= 2 { 1 } else { 2 };
            s.neighbors = (1..=5u16).filter(|&n| n != i).collect();
            w.states.push(s);
        }
        w
    }

    #[test]
    fn generate_diplomacy_is_deterministic_and_symmetric() {
        let mut w1 = sample_world();
        let mut w2 = sample_world();
        generate_diplomacy(&mut w1, "seed-42");
        generate_diplomacy(&mut w2, "seed-42");

        for i in 0..w1.states.len() {
            assert_eq!(w1.states[i].diplomacy, w2.states[i].diplomacy);
            assert_eq!(w1.states[i].campaigns, w2.states[i].campaigns);
        }

        // Verify symmetry / reciprocity across all pairs.
        for a in 1..w1.states.len() {
            let row_a = diplomacy_row_from_value(&w1.states[a].diplomacy);
            assert_eq!(row_a.len(), w1.states.len());
            assert_eq!(row_a[a], DiplomacyRelation::SelfX);
            for (b, &rel_ab) in row_a.iter().enumerate().skip(1) {
                if a == b {
                    continue;
                }
                let row_b = diplomacy_row_from_value(&w1.states[b].diplomacy);
                assert_eq!(
                    rel_ab.reciprocal(),
                    row_b[a],
                    "asymmetric relation between {a} and {b}"
                );
            }
        }
    }

    #[test]
    fn set_relation_updates_reciprocals_vassal_suzerain_and_campaigns() {
        let mut w = sample_world();
        generate_diplomacy(&mut w, "seed-99");

        set_relation(&mut w, 1, 2, DiplomacyRelation::Vassal);
        assert_eq!(
            diplomacy_row_from_value(&w.states[1].diplomacy)[2],
            DiplomacyRelation::Vassal
        );
        assert_eq!(
            diplomacy_row_from_value(&w.states[2].diplomacy)[1],
            DiplomacyRelation::Suzerain
        );

        set_relation(&mut w, 1, 3, DiplomacyRelation::Enemy);
        assert_eq!(
            diplomacy_row_from_value(&w.states[1].diplomacy)[3],
            DiplomacyRelation::Enemy
        );
        assert_eq!(
            diplomacy_row_from_value(&w.states[3].diplomacy)[1],
            DiplomacyRelation::Enemy
        );
        assert!(campaigns_from_value(&w.states[1].campaigns)
            .iter()
            .any(|c| c.end == 0 && c.attacker == 1 && c.defender == 3));

        reset_state_diplomacy(&mut w, 1);
        for other in 2..w.states.len() {
            assert_eq!(
                diplomacy_row_from_value(&w.states[1].diplomacy)[other],
                DiplomacyRelation::Neutral
            );
            assert_eq!(
                diplomacy_row_from_value(&w.states[other].diplomacy)[1],
                DiplomacyRelation::Neutral
            );
        }
    }
}
