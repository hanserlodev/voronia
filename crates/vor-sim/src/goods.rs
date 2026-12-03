//! Native goods generation — port of FMG `src/generators/goods-generator.ts`.
//!
//! The default catalog is extracted verbatim into `goods_data.rs`. Placement
//! uses FMG's distribution DSL (`biome(...) && elevation()`, ...) over a seeded
//! shuffle of cells, with the same per-good resource caps.

use std::collections::BTreeMap;

use vor_core::entities::biome::Biome;
use vor_core::entities::good::Good;
use vor_core::feature::FeatureType;
use vor_core::grid::Grid;
use vor_core::pack::Pack;

use crate::goods_data::GOODS_DATA;
use crate::rng::Alea;

/// `Goods.getDefault()` — builds the 1-based typed catalog with recipes resolved
/// from good names to ids (as FMG does in `defaultGoods`).
pub fn default_goods() -> Vec<Good> {
    let mut out = vec![Good::placeholder()];
    for (index, data) in GOODS_DATA.iter().enumerate() {
        let recipes = data
            .recipes
            .iter()
            .map(|recipe| {
                let mut map = BTreeMap::new();
                for (name, amount) in *recipe {
                    if let Some(id) = GOODS_DATA.iter().position(|g| g.name == *name) {
                        map.insert((id + 1).to_string(), *amount);
                    }
                }
                map
            })
            .collect();

        out.push(Good {
            id: (index + 1) as u16,
            name: data.name.to_string(),
            color: data.color.to_string(),
            icon: data.icon.to_string(),
            chance: data.chance,
            distribution: data.distribution.to_string(),
            biome_output: data
                .biome_output
                .iter()
                .map(|(biome, amount)| (biome.to_string(), *amount))
                .collect(),
            multipliers: serde_json::from_str(data.multipliers).unwrap_or(serde_json::Value::Null),
            tags: data.tags.iter().map(|t| t.to_string()).collect(),
            unit: data.unit.to_string(),
            value: data.value,
            recipes,
            demand_coverage: data
                .demand_coverage
                .iter()
                .map(|(category, value)| (category.to_string(), serde_json::Value::from(*value)))
                .collect::<serde_json::Map<String, serde_json::Value>>()
                .into(),
            visible: index == 0,
            removed: false,
        });
    }
    out
}

/// `Goods.getBiomesProduction()` — biome id → [(good id, units per pop point)].
pub fn biome_production(goods: &[Good]) -> Vec<Vec<(u16, f32)>> {
    let mut out: Vec<Vec<(u16, f32)>> = vec![Vec::new(); 13];
    for good in goods.iter().filter(|g| g.id != 0) {
        for (biome, production) in &good.biome_output {
            let Ok(biome) = biome.parse::<usize>() else {
                continue;
            };
            if *production != 0.0 {
                if let Some(slot) = out.get_mut(biome) {
                    slot.push((good.id, *production));
                }
            }
        }
    }
    out
}

/// `Goods.generate()` — places one bonus resource per eligible cell.
pub fn place_bonus_goods(pack: &mut Pack, grid: &Grid, biomes: &[Biome], seed: &str) {
    let n = pack.points.len();
    if n == 0 {
        return;
    }
    let mut rng = Alea::new(seed);
    let mut cells: Vec<usize> = (0..n).collect();
    shuffle(&mut cells, &mut rng);

    let resource_max = (200.0 * n as f64 / 5000.0).ceil() as usize;
    let mut resources: Vec<usize> = vec![0; GOODS_DATA.len() + 1];
    let mut goods: Vec<usize> = (0..GOODS_DATA.len()).collect();
    let mut result = vec![0u16; n];

    for (position, &cell) in cells.iter().enumerate() {
        if position % 10 == 0 {
            shuffle(&mut goods, &mut rng);
        }
        let biome = pack.cells.biome.get(cell).copied().unwrap_or(0) as usize;
        if biome == 11 && biomes.get(11).map(|b| b.habitability).unwrap_or(0.0) == 0.0 {
            continue;
        }
        let context = CellContext {
            pack,
            grid,
            biomes,
            cell,
        };
        for &good_index in &goods {
            let data = &GOODS_DATA[good_index];
            if data.distribution.is_empty() || data.chance <= 0.0 {
                continue;
            }
            if resources[good_index + 1] >= resource_max {
                continue;
            }
            if rng.next_f64() * 100.0 > data.chance as f64 {
                continue;
            }
            if !eval_distribution(data.distribution, &context, &mut rng) {
                continue;
            }
            result[cell] = (good_index + 1) as u16;
            resources[good_index + 1] += 1;
            break;
        }
    }

    pack.cells.good = result;
}

fn shuffle<T>(items: &mut [T], rng: &mut Alea) {
    for i in (1..items.len()).rev() {
        let j = (rng.next_f64() * (i + 1) as f64) as usize;
        items.swap(i, j.min(i));
    }
}

// ---------------------------------------------------------------------------
// Distribution DSL
// ---------------------------------------------------------------------------

struct CellContext<'a> {
    pack: &'a Pack,
    grid: &'a Grid,
    biomes: &'a [Biome],
    cell: usize,
}

impl CellContext<'_> {
    fn habitability(&self) -> f64 {
        let biome = self.pack.cells.biome.get(self.cell).copied().unwrap_or(0) as usize;
        self.biomes
            .get(biome)
            .map(|b| b.habitability as f64)
            .unwrap_or(0.0)
    }

    fn height(&self) -> f64 {
        self.pack.cells.height.get(self.cell).copied().unwrap_or(0) as f64
    }

    fn temperature(&self) -> f64 {
        let grid_id = self.pack.cells.grid_id.get(self.cell).copied().unwrap_or(0) as usize;
        self.grid
            .cells
            .temperature
            .get(grid_id)
            .copied()
            .unwrap_or(0) as f64
    }

    fn feature_name(&self) -> String {
        let feature_id = self
            .pack
            .cells
            .feature_id
            .get(self.cell)
            .copied()
            .unwrap_or(0) as usize;
        let Some(feature) = self.pack.features.get(feature_id) else {
            return String::new();
        };
        match feature.kind {
            FeatureType::Ocean => "ocean".to_string(),
            FeatureType::Lake => feature
                .lake_group
                .map(|g| format!("{g:?}").to_lowercase())
                .unwrap_or_else(|| "lake".to_string()),
            FeatureType::Island => feature
                .land_group
                .map(|g| format!("{g:?}").to_lowercase())
                .unwrap_or_else(|| "island".to_string()),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Ident(String),
    Number(f64),
    Str(String),
    Open,
    Close,
    Comma,
    And,
    Or,
    Not,
}

fn tokenize(source: &str) -> Vec<Token> {
    let chars: Vec<char> = source.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            ' ' | '\t' | '\n' | '\r' => i += 1,
            '(' => {
                tokens.push(Token::Open);
                i += 1;
            }
            ')' => {
                tokens.push(Token::Close);
                i += 1;
            }
            ',' => {
                tokens.push(Token::Comma);
                i += 1;
            }
            '&' if chars.get(i + 1) == Some(&'&') => {
                tokens.push(Token::And);
                i += 2;
            }
            '|' if chars.get(i + 1) == Some(&'|') => {
                tokens.push(Token::Or);
                i += 2;
            }
            '!' => {
                tokens.push(Token::Not);
                i += 1;
            }
            '"' | '\'' => {
                let quote = c;
                i += 1;
                let mut value = String::new();
                while i < chars.len() && chars[i] != quote {
                    value.push(chars[i]);
                    i += 1;
                }
                i += 1;
                tokens.push(Token::Str(value));
            }
            _ if c.is_ascii_digit() || c == '.' || c == '-' => {
                let start = i;
                i += 1;
                while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                    i += 1;
                }
                let text: String = chars[start..i].iter().collect();
                tokens.push(Token::Number(text.parse().unwrap_or(0.0)));
            }
            _ if c.is_alphabetic() || c == '_' => {
                let start = i;
                i += 1;
                while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                tokens.push(Token::Ident(chars[start..i].iter().collect()));
            }
            _ => i += 1,
        }
    }
    tokens
}

#[derive(Debug, Clone, PartialEq)]
enum Arg {
    Number(f64),
    Str(String),
}

struct Parser<'a> {
    tokens: &'a [Token],
    position: usize,
    context: &'a CellContext<'a>,
    rng: &'a mut Alea,
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.position)
    }

    fn advance(&mut self) -> Option<&Token> {
        let token = self.tokens.get(self.position);
        self.position += 1;
        token
    }

    fn parse_or(&mut self) -> bool {
        let mut value = self.parse_and();
        while matches!(self.peek(), Some(Token::Or)) {
            self.advance();
            let right = self.parse_and();
            value = value || right;
        }
        value
    }

    fn parse_and(&mut self) -> bool {
        let mut value = self.parse_unary();
        while matches!(self.peek(), Some(Token::And)) {
            self.advance();
            let right = self.parse_unary();
            value = value && right;
        }
        value
    }

    fn parse_unary(&mut self) -> bool {
        if matches!(self.peek(), Some(Token::Not)) {
            self.advance();
            return !self.parse_unary();
        }
        if matches!(self.peek(), Some(Token::Open)) {
            self.advance();
            let value = self.parse_or();
            if matches!(self.peek(), Some(Token::Close)) {
                self.advance();
            }
            return value;
        }
        self.parse_call()
    }

    fn parse_call(&mut self) -> bool {
        let Some(Token::Ident(name)) = self.advance().cloned() else {
            return false;
        };
        if !matches!(self.peek(), Some(Token::Open)) {
            return false;
        }
        self.advance();
        let mut args = Vec::new();
        while !matches!(self.peek(), Some(Token::Close)) && self.peek().is_some() {
            match self.advance().cloned() {
                Some(Token::Number(n)) => args.push(Arg::Number(n)),
                Some(Token::Str(s)) => args.push(Arg::Str(s)),
                _ => {}
            }
            if matches!(self.peek(), Some(Token::Comma)) {
                self.advance();
            }
        }
        if matches!(self.peek(), Some(Token::Close)) {
            self.advance();
        }
        evaluate_call(&name, &args, self.context, self.rng)
    }
}

fn eval_distribution(source: &str, context: &CellContext<'_>, rng: &mut Alea) -> bool {
    let tokens = tokenize(source);
    let mut parser = Parser {
        tokens: &tokens,
        position: 0,
        context,
        rng,
    };
    parser.parse_or()
}

fn number(args: &[Arg], index: usize) -> Option<f64> {
    match args.get(index) {
        Some(Arg::Number(n)) => Some(*n),
        _ => None,
    }
}

fn strings(args: &[Arg]) -> Vec<&str> {
    args.iter()
        .filter_map(|arg| match arg {
            Arg::Str(s) => Some(s.as_str()),
            Arg::Number(_) => None,
        })
        .collect()
}

fn evaluate_call(name: &str, args: &[Arg], context: &CellContext<'_>, rng: &mut Alea) -> bool {
    match name {
        "random" => {
            let n = number(args, 0).unwrap_or(0.0);
            n >= 100.0 || (n > 0.0 && n / 100.0 > rng.next_f64())
        }
        "nth" => {
            let n = number(args, 0).unwrap_or(1.0) as usize;
            n > 0 && context.cell.is_multiple_of(n)
        }
        "minHabitability" => context.habitability() >= number(args, 0).unwrap_or(0.0),
        "habitability" => context.habitability() > rng.next_f64() * 100.0,
        "elevation" => context.height() / 100.0 > rng.next_f64(),
        "biome" => {
            let biome = context
                .pack
                .cells
                .biome
                .get(context.cell)
                .copied()
                .unwrap_or(0) as f64;
            args.iter()
                .filter_map(|arg| match arg {
                    Arg::Number(n) => Some(*n),
                    Arg::Str(_) => None,
                })
                .any(|n| n == biome)
        }
        "minHeight" => context.height() >= number(args, 0).unwrap_or(0.0),
        "maxHeight" => context.height() <= number(args, 0).unwrap_or(100.0),
        "minTemp" => context.temperature() >= number(args, 0).unwrap_or(-100.0),
        "maxTemp" => context.temperature() <= number(args, 0).unwrap_or(100.0),
        "shore" => {
            let water_type = context
                .pack
                .cells
                .water_type
                .get(context.cell)
                .copied()
                .unwrap_or(0) as f64;
            args.iter()
                .filter_map(|arg| match arg {
                    Arg::Number(n) => Some(*n),
                    Arg::Str(_) => None,
                })
                .any(|n| n == water_type)
        }
        "type" => {
            let feature = context.feature_name();
            strings(args).iter().any(|t| *t == feature)
        }
        "river" => {
            context
                .pack
                .cells
                .river
                .get(context.cell)
                .copied()
                .unwrap_or(0)
                != 0
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_catalog_is_one_based() {
        let goods = default_goods();
        assert_eq!(goods.len(), GOODS_DATA.len() + 1);
        assert_eq!(goods[0].id, 0);
        assert_eq!(goods[1].name, "Wood");
        assert!(goods[1].value > 0.0);
        assert_eq!(goods[1].recipes.len(), 0);
    }

    #[test]
    fn recipes_resolve_good_ids() {
        let goods = default_goods();
        let with_recipe = goods
            .iter()
            .find(|g| !g.recipes.is_empty())
            .expect("a manufactured good");
        assert!(with_recipe
            .recipes
            .iter()
            .all(|r| r.keys().all(|k| k.parse::<u16>().is_ok())));
    }

    #[test]
    fn distribution_parser_handles_boolean_expressions() {
        // Pure parser test with a minimal pack.
        let pack = Pack::default();
        let grid = Grid::default();
        let biomes = crate::biomes::default_biomes();
        let context = CellContext {
            pack: &pack,
            grid: &grid,
            biomes: &biomes,
            cell: 0,
        };
        let mut rng = Alea::new("x");
        assert!(eval_distribution("random(100)", &context, &mut rng));
        assert!(!eval_distribution(
            "random(0) && random(0)",
            &context,
            &mut rng
        ));
        assert!(eval_distribution("!random(0)", &context, &mut rng));
    }
}
