//! Native economy: markets, stocks, prices, production and trade deals.
//!
//! Port of the parts of FMG's `markets-generator.ts` and
//! `production-generator.ts` that matter for a coherent generated world:
//! market centers + territory expansion, rural/urban production, price
//! initialization and global trade deals. The full worker-by-worker
//! manufacturing planner is simplified (greedy recipe execution), but the
//! resulting catalogs (`Market`, `Deal`, `Burg::production`) are the same shape
//! the renderers consume.

use vor_core::entities::burg::Burg;
use vor_core::entities::culture::CultureType;
use vor_core::entities::deal::Deal;
use vor_core::entities::good::Good;
use vor_core::entities::market::{Market, MarketGood};
use vor_core::pack::Pack;

use crate::goods::biome_production;
use crate::queue::MinQueue;
use crate::rng::{minmax, rn, Alea};

const BONUS_RURAL_PRODUCTION: f64 = 0.25;
const BONUS_URBAN_PRODUCTION: f64 = 1.0;
const MIN_BONUS_PRODUCTION: f64 = 1.0;
const MAX_BONUS_PRODUCTION: f64 = 5.0;
const PRICE_FLOOR_FACTOR: f64 = 0.1;
const PRICE_CEILING_FACTOR: f64 = 5.0;
const LAPLACE_PRICE_SMOOTHING: f64 = 5.0;

const C_12: [&str; 12] = [
    "#dababf", "#fb8072", "#80b1d3", "#fdb462", "#b3de69", "#fccde5", "#c6b9c1", "#bc80bd",
    "#ccebc5", "#ffed6f", "#8dd3c7", "#eb8de7",
];

fn market_color(index: usize) -> String {
    if index < C_12.len() {
        C_12[index].to_string()
    } else {
        // Deterministic rainbow-ish hue for the extras.
        let hue = (index as f64 * 0.618_033_988_75) % 1.0;
        hsl_to_hex(hue * 360.0, 0.55, 0.72)
    }
}

fn hsl_to_hex(h: f64, s: f64, l: f64) -> String {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = (h / 60.0) % 6.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    let to = |v: f64| ((v + m).clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", to(r), to(g), to(b))
}

/// `Markets.generate()` + `Production.produce()` (simplified planner).
pub fn generate_economy(
    pack: &mut Pack,
    burgs: &mut [Burg],
    goods: &[Good],
    states: &[vor_core::entities::state::State],
    seed: &str,
) -> (Vec<Market>, Vec<Deal>) {
    let mut markets = create_markets(pack, burgs, seed);
    expand_markets(pack, burgs, &markets);

    let biome_prod = biome_production(goods);
    collect_rural_production(pack, burgs, goods, &biome_prod, &mut markets);

    let consumer = collect_consumer_demand(goods);
    let industrial = collect_industrial_demand(goods, &consumer);
    let base_costs = calculate_average_base_cost(goods);
    initialize_prices(
        pack,
        goods,
        &mut markets,
        &consumer,
        &industrial,
        &base_costs,
    );

    let mut deals: Vec<Deal> = Vec::new();
    produce(pack, burgs, goods, states, &mut markets, &mut deals);
    let global = run_global_trade(pack, burgs, goods, &mut markets, &consumer, &industrial);
    deals.extend(global);
    fill_demand(pack, burgs, goods, &mut markets, &mut deals);
    (markets, deals)
}

fn create_markets(pack: &Pack, burgs: &[Burg], seed: &str) -> Vec<Market> {
    let mut rng = Alea::new(&format!("{seed}_markets"));
    let (width, height) = pack
        .points
        .iter()
        .fold((0.0f32, 0.0f32), |(w, h), p| (w.max(p[0]), h.max(p[1])));

    let mut scored: Vec<(f64, usize)> = burgs
        .iter()
        .enumerate()
        .filter(|(_, b)| b.id != 0 && !b.removed)
        .map(|(index, b)| {
            let mut score = b.population as f64;
            if b.is_capital {
                score *= 2.5;
            }
            if b.port_feature.is_some() {
                score *= 1.2;
            }
            score *= rng.next_f64() * 2.0 + 0.5;
            (score, index)
        })
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));

    let mut min_spacing =
        (((width + height) as f64) * 2.0 / (burgs.len().max(1) as f64).powf(0.6)).max(1.0);
    let mut markets: Vec<Market> = Vec::new();
    let mut centers: Vec<([f32; 2], u16)> = Vec::new();

    for (_, index) in scored {
        let burg = &burgs[index];
        let position = burg.position;
        let too_close = centers.iter().any(|(p, _)| {
            let dx = (position[0] - p[0]) as f64;
            let dy = (position[1] - p[1]) as f64;
            (dx * dx + dy * dy).sqrt() < min_spacing
        });
        if too_close {
            continue;
        }
        let id = (markets.len() + 1) as u16;
        markets.push(Market {
            id,
            center_burg_id: burg.id,
            color: market_color(markets.len()),
            name: burg.name.clone(),
            ..Market::default()
        });
        centers.push((position, id));
        min_spacing += 1.0;
    }

    markets
}

fn expand_markets(pack: &mut Pack, burgs: &mut [Burg], markets: &[Market]) {
    let n = pack.points.len();
    let mut cell_market = vec![0u16; n];
    let mut costs = vec![f64::INFINITY; n];
    let mut queue: MinQueue<(usize, u16, u16)> = MinQueue::new();

    const BASE_COST: f64 = 10.0;
    const WATER_COST: f64 = 50.0;
    const ISLAND_CHANGE_COST: f64 = 100.0;
    const DIFFERENT_STATE_COST: f64 = 100.0;

    for market in markets {
        let Some(center) = burgs.iter().find(|b| b.id == market.center_burg_id) else {
            continue;
        };
        let cell = center.cell as usize;
        if cell >= n {
            continue;
        }
        cell_market[cell] = market.id;
        costs[cell] = 1.0;
        queue.push((cell, market.id, center.id), 0.0);
    }

    while let Some((cell, market_id, center_burg)) = queue.pop() {
        let Some(center) = burgs.iter().find(|b| b.id == center_burg) else {
            continue;
        };
        let base_feature = pack
            .cells
            .feature_id
            .get(center.cell as usize)
            .copied()
            .unwrap_or(0);
        let base_state = center.state;
        let Some(neighbors) = pack.cells.adjacency.get(cell).cloned() else {
            continue;
        };
        for neighbor in neighbors {
            let neighbor = neighbor as usize;
            if neighbor >= n {
                continue;
            }
            let is_water = pack.cells.height.get(neighbor).copied().unwrap_or(0) < 20;
            let mut cost = BASE_COST;
            if is_water {
                cost += WATER_COST;
                let port = center.port_feature.map(|f| f as u16).unwrap_or(0);
                if port != pack.cells.feature_id.get(neighbor).copied().unwrap_or(0) {
                    cost += WATER_COST;
                }
            } else {
                if base_feature != pack.cells.feature_id.get(neighbor).copied().unwrap_or(0) {
                    cost += ISLAND_CHANGE_COST;
                }
                let state = pack.cells.state.get(neighbor).copied().unwrap_or(0);
                if state != 0 && base_state != state {
                    cost += DIFFERENT_STATE_COST;
                }
            }
            let total = costs[cell] + cost;
            if total < costs[neighbor] {
                costs[neighbor] = total;
                queue.push((neighbor, market_id, center_burg), total);
                let has_good = pack.cells.good.get(neighbor).copied().unwrap_or(0) != 0;
                if is_water && !has_good {
                    continue;
                }
                cell_market[neighbor] = market_id;
            }
        }
    }

    pack.cells.market = cell_market;

    for burg in burgs.iter_mut().filter(|b| b.id != 0 && !b.removed) {
        let mid = pack
            .cells
            .market
            .get(burg.cell as usize)
            .copied()
            .unwrap_or(0);
        if markets.iter().any(|m| m.id == mid) && m_center(markets, mid) == Some(burg.id) {
            burg.has_plaza = true;
        }
    }
}

fn m_center(markets: &[Market], id: u16) -> Option<u16> {
    markets
        .iter()
        .find(|m| m.id == id)
        .map(|m| m.center_burg_id)
}

fn get_market_good<'a>(market: &'a mut Market, good: &Good) -> &'a mut MarketGood {
    market
        .goods
        .entry(good.id.to_string())
        .or_insert(MarketGood {
            stock: 0.0,
            price: good.value,
        })
}

fn modifier(good: &Good, pack: &Pack, burgs: &[Burg], cell: usize) -> f64 {
    let Some(mult) = good.multipliers.as_object() else {
        return 1.0;
    };
    let biome = pack.cells.biome.get(cell).copied().unwrap_or(0);
    let culture = pack.cells.culture.get(cell).copied().unwrap_or(0);
    let state = pack.cells.state.get(cell).copied().unwrap_or(0);
    let religion = pack.cells.religion.get(cell).copied().unwrap_or(0);

    let burg_id = pack.cells.burg.get(cell).copied().unwrap_or(0);
    let culture_type = burgs
        .iter()
        .find(|b| b.id == burg_id)
        .map(|b| b.kind)
        .unwrap_or(CultureType::Generic);

    let lookup = |key: &str, id: u16| -> f64 {
        mult.get(key)
            .and_then(|v| v.get(id.to_string()))
            .and_then(|v| v.as_f64())
            .unwrap_or(1.0)
    };

    let mut result = 1.0;
    if let Some(map) = mult.get("cultureType").and_then(|v| v.as_object()) {
        let name = format!("{culture_type:?}");
        result *= map.get(&name).and_then(|v| v.as_f64()).unwrap_or(1.0);
    }
    result *= lookup("culture", culture);
    result *= lookup("state", state);
    result *= lookup("religion", religion);
    result *= lookup("biome", biome as u16);
    result
}

fn cell_production(
    pack: &Pack,
    burgs: &[Burg],
    goods: &[Good],
    biome_prod: &[Vec<(u16, f32)>],
    cell: usize,
) -> Vec<(u16, f64)> {
    let mut produced: Vec<(u16, f64)> = Vec::new();
    let is_water = pack.cells.height.get(cell).copied().unwrap_or(0) < 20;
    let pop = if is_water {
        pack.cells
            .adjacency
            .get(cell)
            .map(|ns| {
                ns.iter()
                    .map(|&n| {
                        pack.cells
                            .population
                            .get(n as usize)
                            .copied()
                            .unwrap_or(0.0) as f64
                    })
                    .sum()
            })
            .unwrap_or(0.0)
    } else {
        pack.cells.population.get(cell).copied().unwrap_or(0.0) as f64
    };
    if pop <= 0.0 {
        return produced;
    }

    let biome = pack.cells.biome.get(cell).copied().unwrap_or(0) as usize;
    if let Some(list) = biome_prod.get(biome) {
        for &(good_id, production) in list {
            if let Some(good) = goods.iter().find(|g| g.id == good_id) {
                let amount = pop * production as f64 * modifier(good, pack, burgs, cell);
                add_amount(&mut produced, good_id, amount);
            }
        }
    }

    let bonus_good = pack.cells.good.get(cell).copied().unwrap_or(0);
    if bonus_good != 0 {
        if let Some(good) = goods.iter().find(|g| g.id == bonus_good) {
            let bonus = (pop * BONUS_RURAL_PRODUCTION).min(MAX_BONUS_PRODUCTION);
            add_amount(
                &mut produced,
                bonus_good,
                bonus * modifier(good, pack, burgs, cell),
            );
        }
    }
    produced
}

fn add_amount(list: &mut Vec<(u16, f64)>, good_id: u16, amount: f64) {
    if amount <= 0.0 {
        return;
    }
    if let Some(entry) = list.iter_mut().find(|(id, _)| *id == good_id) {
        entry.1 = rn(entry.1 + amount, 2);
    } else {
        list.push((good_id, rn(amount, 2)));
    }
}

fn collect_rural_production(
    pack: &Pack,
    burgs: &[Burg],
    goods: &[Good],
    biome_prod: &[Vec<(u16, f32)>],
    markets: &mut [Market],
) {
    for cell in 0..pack.points.len() {
        let market_id = pack.cells.market.get(cell).copied().unwrap_or(0);
        if market_id == 0 {
            continue;
        }
        let produced = cell_production(pack, burgs, goods, biome_prod, cell);
        if produced.is_empty() {
            continue;
        }
        let Some(market) = markets.iter_mut().find(|m| m.id == market_id) else {
            continue;
        };
        for (good_id, amount) in produced {
            let Some(good) = goods.iter().find(|g| g.id == good_id) else {
                continue;
            };
            let market_good = get_market_good(market, good);
            market_good.stock = rn(market_good.stock as f64 + amount, 2) as f32;
        }
    }
}

fn collect_consumer_demand(goods: &[Good]) -> Vec<f64> {
    const CATEGORIES: [(&str, f64); 5] = [
        ("food", 0.2),
        ("utilities", 0.15),
        ("construction", 0.1),
        ("military", 0.08),
        ("luxury", 0.07),
    ];
    let max_id = goods.iter().map(|g| g.id as usize).max().unwrap_or(0);
    let mut totals = [1.0f64; 5];
    for (index, (category, _)) in CATEGORIES.iter().enumerate() {
        let sum: f64 = goods.iter().map(|g| coverage(g, category)).sum();
        totals[index] = if sum > 0.0 { sum } else { 1.0 };
    }

    let mut factors = vec![0.0; max_id + 1];
    for good in goods {
        let mut factor = 0.0;
        for (index, (category, weight)) in CATEGORIES.iter().enumerate() {
            factor += coverage(good, category) / totals[index] * weight;
        }
        factors[good.id as usize] = factor;
    }
    factors
}

fn coverage(good: &Good, category: &str) -> f64 {
    good.demand_coverage
        .get(category)
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0)
}

fn collect_industrial_demand(goods: &[Good], consumer: &[f64]) -> Vec<f64> {
    let max_id = goods.iter().map(|g| g.id as usize).max().unwrap_or(0);
    let mut factors = vec![0.0; max_id + 1];
    for good in goods {
        if good.recipes.is_empty() {
            continue;
        }
        let output_demand = consumer.get(good.id as usize).copied().unwrap_or(0.0);
        for recipe in &good.recipes {
            for (ingredient, amount) in recipe {
                if let Ok(id) = ingredient.parse::<usize>() {
                    if let Some(slot) = factors.get_mut(id) {
                        *slot += *amount as f64 * output_demand;
                    }
                }
            }
        }
    }
    factors
}

fn calculate_average_base_cost(goods: &[Good]) -> Vec<f64> {
    let max_id = goods.iter().map(|g| g.id as usize).max().unwrap_or(0);
    let mut result = vec![0.0; max_id + 1];
    for good in goods {
        if good.recipes.is_empty() {
            continue;
        }
        let mut total = 0.0;
        for recipe in &good.recipes {
            for (ingredient, amount) in recipe {
                if let Ok(id) = ingredient.parse::<usize>() {
                    if let Some(ing) = goods.iter().find(|g| g.id as usize == id) {
                        total += *amount as f64 * ing.value as f64;
                    }
                }
            }
        }
        result[good.id as usize] = total / good.recipes.len() as f64;
    }
    result
}

fn initialize_prices(
    pack: &Pack,
    goods: &[Good],
    markets: &mut [Market],
    consumer: &[f64],
    industrial: &[f64],
    base_costs: &[f64],
) {
    let populations = {
        let mut p = vec![0.0; markets.len() + 1];
        for cell in 0..pack.points.len() {
            let mid = pack.cells.market.get(cell).copied().unwrap_or(0) as usize;
            if mid < p.len() {
                p[mid] += pack.cells.population.get(cell).copied().unwrap_or(0.0) as f64;
            }
        }
        p
    };

    for market in markets.iter_mut() {
        let population = populations.get(market.id as usize).copied().unwrap_or(0.0);

        for good in goods.iter().filter(|g| !g.distribution.is_empty()) {
            let market_good = get_market_good(market, good);
            let demand = population
                * (consumer.get(good.id as usize).copied().unwrap_or(0.0)
                    + industrial.get(good.id as usize).copied().unwrap_or(0.0));
            let ratio = (demand + LAPLACE_PRICE_SMOOTHING)
                / (market_good.stock as f64 + LAPLACE_PRICE_SMOOTHING);
            market_good.price = rn(
                good.value as f64 * minmax(ratio, PRICE_FLOOR_FACTOR, PRICE_CEILING_FACTOR),
                2,
            ) as f32;
        }

        for good in goods.iter().filter(|g| !g.recipes.is_empty()) {
            let total_market_cost: f64 = good
                .recipes
                .iter()
                .flat_map(|r| r.iter())
                .filter_map(|(ing, amount)| {
                    let id = ing.parse::<usize>().ok()?;
                    let ing_good = goods.iter().find(|g| g.id as usize == id)?;
                    let price = market
                        .goods
                        .get(&ing_good.id.to_string())
                        .map(|mg| mg.price as f64)
                        .unwrap_or(ing_good.value as f64);
                    Some(*amount as f64 * price)
                })
                .sum();
            let avg_market_cost = total_market_cost / good.recipes.len().max(1) as f64;
            let avg_base_cost = base_costs.get(good.id as usize).copied().unwrap_or(0.0);
            let price = avg_market_cost + (good.value as f64 - avg_base_cost).max(0.0);
            let market_good = get_market_good(market, good);
            market_good.price = rn(
                minmax(
                    price,
                    good.value as f64 * PRICE_FLOOR_FACTOR,
                    good.value as f64 * PRICE_CEILING_FACTOR,
                ),
                2,
            ) as f32;
        }
    }
}

const DEMAND_FACTORS: [f64; 5] = [0.2, 0.15, 0.1, 0.08, 0.07];
const MARKET_MARGIN: f64 = 0.1;

#[derive(Clone)]
struct Recipe {
    ingredients: Vec<(u16, f32)>,
}

struct ProductionIndex {
    demand_coverage: Vec<Vec<f32>>,
    recipes_by_output: Vec<Vec<Recipe>>,
    productive: Vec<u16>,
}

struct WorkState {
    targets: [f64; 5],
    coverage: [f64; 5],
    inventory: Vec<f64>,
    ingredient_costs: f64,
    records: Vec<(u16, f32)>,
}

fn build_index(goods: &[Good]) -> ProductionIndex {
    let max_id = goods.iter().map(|g| g.id as usize).max().unwrap_or(0);
    let mut demand_coverage = vec![Vec::new(); max_id + 1];
    let mut recipes_by_output: Vec<Vec<Recipe>> = vec![Vec::new(); max_id + 1];

    for good in goods {
        let categories = ["food", "utilities", "construction", "military", "luxury"];
        demand_coverage[good.id as usize] = categories
            .iter()
            .map(|category| coverage(good, category) as f32)
            .collect();
        for recipe in &good.recipes {
            let ingredients: Vec<(u16, f32)> = recipe
                .iter()
                .filter_map(|(key, amount)| key.parse::<u16>().ok().map(|id| (id, *amount)))
                .collect();
            if !ingredients.is_empty() {
                recipes_by_output[good.id as usize].push(Recipe { ingredients });
            }
        }
    }

    let productive: Vec<u16> = goods
        .iter()
        .filter(|g| !recipes_by_output[g.id as usize].is_empty())
        .map(|g| g.id)
        .collect();

    ProductionIndex {
        demand_coverage,
        recipes_by_output,
        productive,
    }
}

fn add_coverage(state: &mut WorkState, index: &ProductionIndex, good_id: u16, amount: f64) {
    if amount == 0.0 {
        return;
    }
    let Some(coverage_by_good) = index.demand_coverage.get(good_id as usize) else {
        return;
    };
    for (cov, &w) in state.coverage.iter_mut().zip(coverage_by_good.iter()) {
        let weight = w as f64;
        if weight != 0.0 {
            *cov += amount * weight;
        }
    }
}

fn quote(market: &mut Market, good: &Good) -> (f64, f64, f64) {
    let row = get_market_good(market, good);
    (
        row.stock as f64,
        row.price as f64 * (1.0 + MARKET_MARGIN),
        row.price as f64 * (1.0 - MARKET_MARGIN),
    )
}

fn market_buy(
    market: &mut Market,
    good: &Good,
    burg_id: u16,
    units: f64,
    budget: f64,
    deals: &mut Vec<Deal>,
) -> Option<(f64, f64)> {
    let (stock, buy_price, _) = quote(market, good);
    if buy_price <= 0.0 {
        return None;
    }
    let actual = rn(units.min(stock).min(budget / buy_price), 2);
    if actual < 0.01 {
        return None;
    }
    let row = get_market_good(market, good);
    row.stock = rn((row.stock as f64 - actual).max(0.0), 2) as f32;
    row.price = rn(
        minmax(
            row.price as f64 + actual * good.value as f64 * 0.01,
            good.value as f64 * PRICE_FLOOR_FACTOR,
            good.value as f64 * PRICE_CEILING_FACTOR,
        ),
        2,
    ) as f32;
    deals.push(Deal {
        id: deals.len() as u32,
        seller: market.id as u32,
        seller_type: vor_core::entities::deal::DealEntityType::Market,
        buyer: burg_id as u32,
        buyer_type: vor_core::entities::deal::DealEntityType::Burg,
        good: good.id,
        units: actual as f32,
        price: buy_price as f32,
        tax: 0.0,
    });
    Some((actual, buy_price))
}

fn market_sell(
    market: &mut Market,
    good: &Good,
    burg_id: u16,
    units: f64,
    tax_rate: f64,
    deals: &mut Vec<Deal>,
) -> Option<(f64, f64, f64)> {
    if units <= 0.0 {
        return None;
    }
    let (_, _, sell_price) = quote(market, good);
    let row = get_market_good(market, good);
    row.stock = rn(row.stock as f64 + units, 2) as f32;
    row.price = rn(
        minmax(
            row.price as f64 - units * good.value as f64 * 0.01,
            good.value as f64 * PRICE_FLOOR_FACTOR,
            good.value as f64 * PRICE_CEILING_FACTOR,
        ),
        2,
    ) as f32;
    let tax = rn(units * sell_price * tax_rate, 2);
    deals.push(Deal {
        id: deals.len() as u32,
        seller: burg_id as u32,
        seller_type: vor_core::entities::deal::DealEntityType::Burg,
        buyer: market.id as u32,
        buyer_type: vor_core::entities::deal::DealEntityType::Market,
        good: good.id,
        units: units as f32,
        price: sell_price as f32,
        tax: tax as f32,
    });
    Some((units, sell_price, tax))
}

struct Decision {
    good_id: u16,
    recipe_index: usize,
    units: f64,
    ingredients: Vec<(u16, f32)>,
    score: f64,
}

fn decide(
    state: &WorkState,
    index: &ProductionIndex,
    goods: &[Good],
    market: &mut Market,
    pack: &Pack,
    burgs: &[Burg],
    cell: usize,
) -> Option<Decision> {
    // First unmet demand category.
    let mut focus: Option<(usize, f64)> = None;
    for category in 0..5 {
        let shortage = (state.targets[category] - state.coverage[category]).max(0.0);
        if shortage > 0.001 {
            focus = Some((category, shortage));
            break;
        }
    }

    let mut best: Option<Decision> = None;
    for &good_id in &index.productive {
        let Some(good) = goods.iter().find(|g| g.id == good_id) else {
            continue;
        };
        let demand_multiplier = focus
            .and_then(|(category, shortage)| {
                index
                    .demand_coverage
                    .get(good_id as usize)
                    .and_then(|coverage| coverage.get(category))
                    .map(|weight| *weight as f64 * shortage)
            })
            .map(|bonus| 1.0 + bonus)
            .unwrap_or(1.0);
        let culture_modifier = modifier(good, pack, burgs, cell);
        if culture_modifier <= 0.0 {
            continue;
        }
        let recipes = &index.recipes_by_output[good_id as usize];
        for (recipe_index, recipe) in recipes.iter().enumerate() {
            let mut max_yield = f64::INFINITY;
            for (ingredient, amount) in &recipe.ingredients {
                if *amount <= 0.0 {
                    max_yield = 0.0;
                    break;
                }
                let Some(ingredient_good) = goods.iter().find(|g| g.id == *ingredient) else {
                    max_yield = 0.0;
                    break;
                };
                let stock = market
                    .goods
                    .get(&ingredient_good.id.to_string())
                    .map(|mg| mg.stock as f64)
                    .unwrap_or(0.0);
                let inventory = state
                    .inventory
                    .get(*ingredient as usize)
                    .copied()
                    .unwrap_or(0.0);
                max_yield = max_yield.min((inventory + stock) / *amount as f64);
            }
            if !max_yield.is_finite() || max_yield <= 0.0 {
                continue;
            }
            let units = max_yield.min(1.0);
            let mut market_cost = 0.0;
            for (ingredient, amount) in &recipe.ingredients {
                let needed = units * *amount as f64;
                let inventory = state
                    .inventory
                    .get(*ingredient as usize)
                    .copied()
                    .unwrap_or(0.0);
                let from_market = (needed - inventory).max(0.0);
                let Some(ingredient_good) = goods.iter().find(|g| g.id == *ingredient) else {
                    market_cost = f64::INFINITY;
                    break;
                };
                let (_, buy_price, _) = quote(market, ingredient_good);
                market_cost += from_market * buy_price;
            }
            if !market_cost.is_finite() {
                continue;
            }
            let (_, _, sell_price) = quote(market, good);
            let sell_value = sell_price * culture_modifier;
            let net_per_unit = sell_value - market_cost / units.max(1e-6);
            let score = net_per_unit * demand_multiplier;
            if score <= 0.0 {
                continue;
            }
            if best.as_ref().is_none_or(|best| score > best.score) {
                best = Some(Decision {
                    good_id,
                    recipe_index,
                    units,
                    ingredients: recipe.ingredients.clone(),
                    score,
                });
            }
        }
    }
    best
}

#[allow(clippy::too_many_arguments)]
fn execute(
    state: &mut WorkState,
    index: &ProductionIndex,
    goods: &[Good],
    market: &mut Market,
    burgs: &[Burg],
    burg_id: u16,
    pack: &Pack,
    cell: usize,
    decision: &Decision,
    deals: &mut Vec<Deal>,
) -> bool {
    let Some(good) = goods.iter().find(|g| g.id == decision.good_id) else {
        return false;
    };
    let _ = decision.recipe_index;

    for (ingredient, amount) in &decision.ingredients {
        let needed = decision.units * *amount as f64;
        if needed <= 0.0 {
            continue;
        }
        let inventory = state
            .inventory
            .get(*ingredient as usize)
            .copied()
            .unwrap_or(0.0);
        let from_inventory = inventory.min(needed);
        state.inventory[*ingredient as usize] = inventory - from_inventory;
        add_coverage(state, index, *ingredient, -from_inventory);

        let from_market = needed - from_inventory;
        if from_market > 0.01 {
            let Some(ingredient_good) = goods.iter().find(|g| g.id == *ingredient) else {
                return false;
            };
            let Some((bought, price)) = market_buy(
                market,
                ingredient_good,
                burg_id,
                from_market,
                f64::INFINITY,
                deals,
            ) else {
                return false;
            };
            state.ingredient_costs += bought * price;
        }
    }

    let modifier = modifier(good, pack, burgs, cell);
    let produced = rn(decision.units * modifier, 2);
    if produced <= 0.0 {
        return false;
    }
    state.inventory[good.id as usize] += produced;
    add_coverage(state, index, good.id, produced);
    add_record(&mut state.records, good.id, produced as f32);
    true
}

fn produce(
    pack: &Pack,
    burgs: &mut [Burg],
    goods: &[Good],
    states: &[vor_core::entities::state::State],
    markets: &mut [Market],
    deals: &mut Vec<Deal>,
) {
    let index = build_index(goods);
    let max_id = goods.iter().map(|g| g.id as usize).max().unwrap_or(0);

    let mut order: Vec<usize> = burgs
        .iter()
        .enumerate()
        .filter(|(_, b)| b.id != 0 && !b.removed)
        .map(|(i, _)| i)
        .collect();
    order.sort_by(|&a, &b| burgs[a].population.total_cmp(&burgs[b].population));

    for burg_index in order {
        let burg = &burgs[burg_index];
        let cell = burg.cell as usize;
        let market_id = pack.cells.market.get(cell).copied().unwrap_or(0);
        let Some(market_index) = markets.iter().position(|m| m.id == market_id) else {
            continue;
        };
        let population = burg.population.max(0.01) as f64;
        let mut state = WorkState {
            targets: [
                population * DEMAND_FACTORS[0],
                population * DEMAND_FACTORS[1],
                population * DEMAND_FACTORS[2],
                population * DEMAND_FACTORS[3],
                population * DEMAND_FACTORS[4],
            ],
            coverage: [0.0; 5],
            inventory: vec![0.0; max_id + 1],
            ingredient_costs: 0.0,
            records: Vec::new(),
        };

        // Local bonus resource on the burg cell.
        let bonus_good = pack.cells.good.get(cell).copied().unwrap_or(0);
        if bonus_good != 0 {
            if let Some(good) = goods.iter().find(|g| g.id == bonus_good) {
                let bonus = minmax(
                    population * BONUS_URBAN_PRODUCTION,
                    MIN_BONUS_PRODUCTION,
                    MAX_BONUS_PRODUCTION,
                ) * modifier(good, pack, burgs, cell);
                if bonus > 0.0 {
                    state.inventory[bonus_good as usize] += bonus;
                    add_coverage(&mut state, &index, bonus_good, bonus);
                    add_record(&mut state.records, bonus_good, bonus as f32);
                }
            }
        }

        let mut workers_used = 0.0;
        let steps = population.ceil() as usize;
        for _ in 0..steps {
            let workers_left = population - workers_used;
            let fraction = workers_left.min(1.0);
            if fraction <= 0.0 {
                break;
            }
            let Some(decision) = decide(
                &state,
                &index,
                goods,
                &mut markets[market_index],
                pack,
                burgs,
                cell,
            ) else {
                break;
            };
            if !execute(
                &mut state,
                &index,
                goods,
                &mut markets[market_index],
                burgs,
                burg.id,
                pack,
                cell,
                &decision,
                deals,
            ) {
                break;
            }
            workers_used += fraction;
        }

        // Sell the inventory produced in this phase.
        let tax_rate = states
            .iter()
            .find(|s| s.id == burg.state)
            .map(|s| s.sales_tax as f64)
            .unwrap_or(0.1);
        let mut revenue = 0.0;
        let inventory: Vec<(u16, f64)> = state
            .inventory
            .iter()
            .enumerate()
            .skip(1)
            .filter(|(_, units)| **units > 0.0)
            .map(|(good_id, units)| (good_id as u16, *units))
            .collect();
        for (good_id, units) in inventory {
            let Some(good) = goods.iter().find(|g| g.id == good_id) else {
                continue;
            };
            if let Some((sold, price, tax)) = market_sell(
                &mut markets[market_index],
                good,
                burg.id,
                units,
                tax_rate,
                deals,
            ) {
                revenue += sold * price - tax;
            }
        }

        let burg = &mut burgs[burg_index];
        burg.treasury = rn(burg.treasury as f64 + revenue - state.ingredient_costs, 2) as f32;
        burg.product = rn((revenue - state.ingredient_costs).max(0.0), 2) as f32;
        burg.production = state
            .records
            .into_iter()
            .map(|(good_id, units)| vor_core::entities::burg::BurgProduction { good_id, units })
            .collect();
    }
}

fn fill_demand(
    pack: &Pack,
    burgs: &mut [Burg],
    goods: &[Good],
    markets: &mut [Market],
    deals: &mut Vec<Deal>,
) {
    let index = build_index(goods);
    let mut order: Vec<usize> = burgs
        .iter()
        .enumerate()
        .filter(|(_, b)| b.id != 0 && !b.removed)
        .map(|(i, _)| i)
        .collect();
    order.sort_by(|&a, &b| burgs[a].population.total_cmp(&burgs[b].population));

    for burg_index in order {
        let burg = &burgs[burg_index];
        let cell = burg.cell as usize;
        let market_id = pack.cells.market.get(cell).copied().unwrap_or(0);
        let Some(market_index) = markets.iter().position(|m| m.id == market_id) else {
            continue;
        };
        let population = burg.population.max(0.01) as f64;
        let targets = [
            population * DEMAND_FACTORS[0],
            population * DEMAND_FACTORS[1],
            population * DEMAND_FACTORS[2],
            population * DEMAND_FACTORS[3],
            population * DEMAND_FACTORS[4],
        ];
        let mut coverage = [0.0f64; 5];
        let mut budget = burg.treasury as f64;

        for category in 0..5 {
            let mut shortage = (targets[category] - coverage[category]).max(0.0);
            if shortage <= 0.001 {
                continue;
            }
            let mut candidates: Vec<(u16, f32, f64)> = goods
                .iter()
                .filter_map(|good| {
                    let weight = index
                        .demand_coverage
                        .get(good.id as usize)
                        .and_then(|c| c.get(category))
                        .copied()
                        .unwrap_or(0.0);
                    if weight <= 0.0 {
                        return None;
                    }
                    let stock = markets[market_index]
                        .goods
                        .get(&good.id.to_string())
                        .map(|mg| mg.stock as f64)
                        .unwrap_or(0.0);
                    if stock <= 0.01 {
                        return None;
                    }
                    let price = markets[market_index]
                        .goods
                        .get(&good.id.to_string())
                        .map(|mg| mg.price as f64 * (1.0 + MARKET_MARGIN))
                        .unwrap_or(good.value as f64);
                    Some((good.id, weight, price / weight as f64))
                })
                .collect();
            candidates.sort_by(|a, b| a.2.total_cmp(&b.2));

            for (good_id, weight, _) in candidates {
                if shortage <= 0.001 || budget <= 0.01 {
                    break;
                }
                let Some(good) = goods.iter().find(|g| g.id == good_id) else {
                    continue;
                };
                let units = shortage / weight as f64;
                let Some((bought, price)) = market_buy(
                    &mut markets[market_index],
                    good,
                    burg.id,
                    units,
                    budget,
                    deals,
                ) else {
                    continue;
                };
                let cost = bought * price;
                budget -= cost;
                coverage[category] += bought * weight as f64;
                shortage = (targets[category] - coverage[category]).max(0.0);
            }
        }

        burgs[burg_index].treasury = budget.max(0.0) as f32;
    }
}

fn add_record(records: &mut Vec<(u16, f32)>, good_id: u16, units: f32) {
    if let Some(entry) = records.iter_mut().find(|(id, _)| *id == good_id) {
        entry.1 += units;
    } else {
        records.push((good_id, units));
    }
}

#[allow(clippy::too_many_arguments)]
fn run_global_trade(
    pack: &Pack,
    burgs: &[Burg],
    goods: &[Good],
    markets: &mut [Market],
    consumer: &[f64],
    industrial: &[f64],
) -> Vec<Deal> {
    let (width, height) = pack
        .points
        .iter()
        .fold((0.0f32, 0.0f32), |(w, h), p| (w.max(p[0]), h.max(p[1])));
    let diagonal = ((width * width + height * height) as f64).sqrt().max(1.0);

    let mut populations = vec![0.0; markets.len() + 1];
    for cell in 0..pack.points.len() {
        let mid = pack.cells.market.get(cell).copied().unwrap_or(0) as usize;
        if mid < populations.len() {
            populations[mid] += pack.cells.population.get(cell).copied().unwrap_or(0.0) as f64;
        }
    }

    let position = |market: &Market| -> [f32; 2] {
        burgs
            .iter()
            .find(|b| b.id == market.center_burg_id)
            .map(|b| b.position)
            .unwrap_or([0.0, 0.0])
    };

    let mut deals: Vec<Deal> = Vec::new();
    const TRADE_RESERVE_FACTOR: f64 = 0.2;
    const MIN_UNIT: f64 = 0.1;
    const MIN_PROFIT: f64 = 1.0;
    const MAX_DEALS: usize = 50_000;

    for good in goods
        .iter()
        .filter(|g| !g.distribution.is_empty() || !g.recipes.is_empty())
    {
        let mut exporters: Vec<(usize, f64)> = Vec::new();
        let mut importers: Vec<(usize, f64)> = Vec::new();
        for (index, market) in markets.iter().enumerate() {
            let population = populations.get(market.id as usize).copied().unwrap_or(0.0);
            let demand = population
                * (consumer.get(good.id as usize).copied().unwrap_or(0.0)
                    + industrial.get(good.id as usize).copied().unwrap_or(0.0));
            let reserve = demand * (1.0 + TRADE_RESERVE_FACTOR);
            let stock = market
                .goods
                .get(&good.id.to_string())
                .map(|mg| mg.stock as f64)
                .unwrap_or(0.0);
            if stock > reserve {
                exporters.push((index, reserve));
            } else if stock < reserve {
                importers.push((index, reserve));
            }
        }
        if exporters.is_empty() || importers.is_empty() {
            continue;
        }

        let mut opportunities: Vec<(usize, usize, f64, f64)> = Vec::new(); // exp, imp, units, profit
        for &(exporter, exp_reserve) in &exporters {
            let exporter_good = markets[exporter]
                .goods
                .get(&good.id.to_string())
                .cloned()
                .unwrap_or_default();
            let available = (exporter_good.stock as f64 - exp_reserve).max(0.0);
            if available < MIN_UNIT {
                continue;
            }
            let p1 = position(&markets[exporter]);
            for &(importer, imp_reserve) in &importers {
                let importer_good = markets[importer]
                    .goods
                    .get(&good.id.to_string())
                    .cloned()
                    .unwrap_or_default();
                let needed = (imp_reserve - importer_good.stock as f64).max(0.0);
                let units = available.min(needed);
                if units < MIN_UNIT {
                    continue;
                }
                let p2 = position(&markets[importer]);
                let dx = (p1[0] - p2[0]).abs() as f64;
                let dy = (p1[1] - p2[1]).abs() as f64;
                let distance = if dx > dy {
                    dx + 0.414 * dy
                } else {
                    dy + 0.414 * dx
                };
                let transport = distance / diagonal * good.value as f64;
                let profit =
                    (importer_good.price as f64 - (exporter_good.price as f64 + transport)) * units;
                if profit < MIN_PROFIT {
                    continue;
                }
                opportunities.push((exporter, importer, units, profit));
            }
        }

        opportunities.sort_by(|a, b| b.3.total_cmp(&a.3).then(b.2.total_cmp(&a.2)));
        for (exporter, importer, units, _) in opportunities {
            if deals.len() >= MAX_DEALS {
                break;
            }
            let exp_reserve = exporters
                .iter()
                .find(|(i, _)| *i == exporter)
                .map(|(_, r)| *r)
                .unwrap_or(0.0);
            let imp_reserve = importers
                .iter()
                .find(|(i, _)| *i == importer)
                .map(|(_, r)| *r)
                .unwrap_or(0.0);
            let exp_stock = markets[exporter]
                .goods
                .get(&good.id.to_string())
                .map(|mg| mg.stock as f64)
                .unwrap_or(0.0);
            let imp_stock = markets[importer]
                .goods
                .get(&good.id.to_string())
                .map(|mg| mg.stock as f64)
                .unwrap_or(0.0);
            let available = (exp_stock - exp_reserve).max(0.0);
            let needed = (imp_reserve - imp_stock).max(0.0);
            let units = available.min(needed).min(units);
            if units < MIN_UNIT {
                continue;
            }

            let exporter_price = markets[exporter]
                .goods
                .get(&good.id.to_string())
                .map(|mg| mg.price as f64)
                .unwrap_or(good.value as f64);
            let importer_price = markets[importer]
                .goods
                .get(&good.id.to_string())
                .map(|mg| mg.price as f64)
                .unwrap_or(good.value as f64);
            let p1 = position(&markets[exporter]);
            let p2 = position(&markets[importer]);
            let dx = (p1[0] - p2[0]).abs() as f64;
            let dy = (p1[1] - p2[1]).abs() as f64;
            let distance = if dx > dy {
                dx + 0.414 * dy
            } else {
                dy + 0.414 * dx
            };
            let transport = distance / diagonal * good.value as f64;
            let landed = exporter_price + transport;
            if (importer_price - landed) * units < MIN_PROFIT {
                continue;
            }

            let seller_id = markets[exporter].id as u32;
            let buyer_id = markets[importer].id as u32;
            deals.push(Deal {
                id: deals.len() as u32,
                seller: seller_id,
                seller_type: vor_core::entities::deal::DealEntityType::Market,
                buyer: buyer_id,
                buyer_type: vor_core::entities::deal::DealEntityType::Market,
                good: good.id,
                units: rn(units, 2) as f32,
                price: rn(landed, 2) as f32,
                tax: 0.0,
            });

            let base = good.value as f64;
            if let Some(mg) = markets[exporter].goods.get_mut(&good.id.to_string()) {
                mg.stock = rn((mg.stock as f64 - units).max(0.0), 2) as f32;
                mg.price = rn(
                    minmax(
                        mg.price as f64 + units * base * 0.01,
                        base * PRICE_FLOOR_FACTOR,
                        base * PRICE_CEILING_FACTOR,
                    ),
                    2,
                ) as f32;
            }
            if let Some(mg) = markets[importer].goods.get_mut(&good.id.to_string()) {
                mg.stock = rn(mg.stock as f64 + units, 2) as f32;
                mg.price = rn(
                    minmax(
                        mg.price as f64 - units * base * 0.01,
                        base * PRICE_FLOOR_FACTOR,
                        base * PRICE_CEILING_FACTOR,
                    ),
                    2,
                ) as f32;
            }
        }
    }

    deals
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_colors_are_hex() {
        for index in 0..40 {
            let color = market_color(index);
            assert!(color.starts_with('#'));
            assert_eq!(color.len(), 7);
        }
    }

    #[test]
    fn consumer_demand_is_seeded_by_coverage() {
        let goods = crate::goods::default_goods();
        let consumer = collect_consumer_demand(&goods);
        assert!(consumer.iter().any(|v| *v > 0.0));
    }
}
