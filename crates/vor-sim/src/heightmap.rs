//! Native heightmap generation — port of FMG `src/generators/heightmap-generator.ts`
//! (`HeightmapModule`), including the 14 built-in templates from
//! `src/data/heightmap-templates.ts`.
//!
//! The algorithm is intentionally a 1:1 port: same tools (`Hill`, `Pit`, `Range`,
//! `Trough`, `Strait`, `Mask`, `Invert`, `Add`, `Multiply`, `Smooth`), same step
//! order, same `Uint8Array` truncation points and same PRNG consumption order.
//! With the same `seed` string + template this reproduces Azgaar's heightmap.
//!
//! Geometry comes from the caller (`vor-import::geometry` builds the jittered grid
//! and its Voronoi neighbourhood); this module only writes `heights`.

use std::collections::VecDeque;

use crate::rng::{find_grid_cell, get_number_in_range, get_point_in_range, lim, Alea};

/// One of Azgaar's built-in heightmap templates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeightmapTemplate {
    Volcano,
    HighIsland,
    LowIsland,
    Continents,
    Archipelago,
    Atoll,
    Mediterranean,
    Peninsula,
    Pangea,
    Isthmus,
    Shattered,
    Taklamakan,
    OldWorld,
    Fractious,
}

impl HeightmapTemplate {
    /// All templates, ordered by their Azgaar id.
    pub const ALL: [HeightmapTemplate; 14] = [
        Self::Volcano,
        Self::HighIsland,
        Self::LowIsland,
        Self::Continents,
        Self::Archipelago,
        Self::Atoll,
        Self::Mediterranean,
        Self::Peninsula,
        Self::Pangea,
        Self::Isthmus,
        Self::Shattered,
        Self::Taklamakan,
        Self::OldWorld,
        Self::Fractious,
    ];

    /// Stable id (`0..14`) matching `heightmapTemplates` in FMG.
    pub fn id(self) -> u8 {
        match self {
            Self::Volcano => 0,
            Self::HighIsland => 1,
            Self::LowIsland => 2,
            Self::Continents => 3,
            Self::Archipelago => 4,
            Self::Atoll => 5,
            Self::Mediterranean => 6,
            Self::Peninsula => 7,
            Self::Pangea => 8,
            Self::Isthmus => 9,
            Self::Shattered => 10,
            Self::Taklamakan => 11,
            Self::OldWorld => 12,
            Self::Fractious => 13,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Volcano => "Volcano",
            Self::HighIsland => "High Island",
            Self::LowIsland => "Low Island",
            Self::Continents => "Continents",
            Self::Archipelago => "Archipelago",
            Self::Atoll => "Atoll",
            Self::Mediterranean => "Mediterranean",
            Self::Peninsula => "Peninsula",
            Self::Pangea => "Pangea",
            Self::Isthmus => "Isthmus",
            Self::Shattered => "Shattered",
            Self::Taklamakan => "Taklamakan",
            Self::OldWorld => "Old World",
            Self::Fractious => "Fractious",
        }
    }

    /// The template DSL, copied verbatim from FMG `heightmap-templates.ts`.
    pub fn script(self) -> &'static str {
        match self {
            Self::Volcano => {
                "Hill 1 90-100 44-56 40-60
  Multiply 0.8 50-100 0 0
  Range 1.5 30-55 45-55 40-60
  Smooth 3 0 0 0
  Hill 1.5 35-45 25-30 20-75
  Hill 1 35-55 75-80 25-75
  Hill 0.5 20-25 10-15 20-25
  Mask 3 0 0 0"
            }
            Self::HighIsland => {
                "Hill 1 90-100 65-75 47-53
  Add 7 all 0 0
  Hill 5-6 20-30 25-55 45-55
  Range 1 40-50 45-55 45-55
  Multiply 0.8 land 0 0
  Mask 3 0 0 0
  Smooth 2 0 0 0
  Trough 2-3 20-30 20-30 20-30
  Trough 2-3 20-30 60-80 70-80
  Hill 1 10-15 60-60 50-50
  Hill 1.5 13-16 15-20 20-75
  Range 1.5 30-40 15-85 30-40
  Range 1.5 30-40 15-85 60-70
  Pit 3-5 10-30 15-85 20-80"
            }
            Self::LowIsland => {
                "Hill 1 90-99 60-80 45-55
  Hill 1-2 20-30 10-30 10-90
  Smooth 2 0 0 0
  Hill 6-7 25-35 20-70 30-70
  Range 1 40-50 45-55 45-55
  Trough 2-3 20-30 15-85 20-30
  Trough 2-3 20-30 15-85 70-80
  Hill 1.5 10-15 5-15 20-80
  Hill 1 10-15 85-95 70-80
  Pit 5-7 15-25 15-85 20-80
  Multiply 0.4 20-100 0 0
  Mask 4 0 0 0"
            }
            Self::Continents => {
                "Hill 1 80-85 60-80 40-60
  Hill 1 80-85 20-30 40-60
  Hill 6-7 15-30 25-75 15-85
  Multiply 0.6 land 0 0
  Hill 8-10 5-10 15-85 20-80
  Range 1-2 30-60 5-15 25-75
  Range 1-2 30-60 80-95 25-75
  Range 0-3 30-60 80-90 20-80
  Strait 2 vertical 0 0
  Strait 1 vertical 0 0
  Smooth 3 0 0 0
  Trough 3-4 15-20 15-85 20-80
  Trough 3-4 5-10 45-55 45-55
  Pit 3-4 10-20 15-85 20-80
  Mask 4 0 0 0"
            }
            Self::Archipelago => {
                "Add 11 all 0 0
  Range 2-3 40-60 20-80 20-80
  Hill 5 15-20 10-90 30-70
  Hill 2 10-15 10-30 20-80
  Hill 2 10-15 60-90 20-80
  Smooth 3 0 0 0
  Trough 10 20-30 5-95 5-95
  Strait 2 vertical 0 0
  Strait 2 horizontal 0 0"
            }
            Self::Atoll => {
                "Hill 1 75-80 50-60 45-55
  Hill 1.5 30-50 25-75 30-70
  Hill .5 30-50 25-35 30-70
  Smooth 1 0 0 0
  Multiply 0.2 25-100 0 0
  Hill 0.5 10-20 50-55 48-52"
            }
            Self::Mediterranean => {
                "Range 4-6 30-80 0-100 0-10
  Range 4-6 30-80 0-100 90-100
  Hill 6-8 30-50 10-90 0-5
  Hill 6-8 30-50 10-90 95-100
  Multiply 0.9 land 0 0
  Mask -2 0 0 0
  Smooth 1 0 0 0
  Hill 2-3 30-70 0-5 20-80
  Hill 2-3 30-70 95-100 20-80
  Trough 3-6 40-50 0-100 0-10
  Trough 3-6 40-50 0-100 90-100"
            }
            Self::Peninsula => {
                "Range 2-3 20-35 40-50 0-15
  Add 5 all 0 0
  Hill 1 90-100 10-90 0-5
  Add 13 all 0 0
  Hill 3-4 3-5 5-95 80-100
  Hill 1-2 3-5 5-95 40-60
  Trough 5-6 10-25 5-95 5-95
  Smooth 3 0 0 0
  Invert 0.4 both 0 0"
            }
            Self::Pangea => {
                "Hill 1-2 25-40 15-50 0-10
  Hill 1-2 5-40 50-85 0-10
  Hill 1-2 25-40 50-85 90-100
  Hill 1-2 5-40 15-50 90-100
  Hill 8-12 20-40 20-80 48-52
  Smooth 2 0 0 0
  Multiply 0.7 land 0 0
  Trough 3-4 25-35 5-95 10-20
  Trough 3-4 25-35 5-95 80-90
  Range 5-6 30-40 10-90 35-65"
            }
            Self::Isthmus => {
                "Hill 5-10 15-30 0-30 0-20
  Hill 5-10 15-30 10-50 20-40
  Hill 5-10 15-30 30-70 40-60
  Hill 5-10 15-30 50-90 60-80
  Hill 5-10 15-30 70-100 80-100
  Smooth 2 0 0 0
  Trough 4-8 15-30 0-30 0-20
  Trough 4-8 15-30 10-50 20-40
  Trough 4-8 15-30 30-70 40-60
  Trough 4-8 15-30 50-90 60-80
  Trough 4-8 15-30 70-100 80-100
  Invert 0.25 x 0 0"
            }
            Self::Shattered => {
                "Hill 8 35-40 15-85 30-70
  Trough 10-20 40-50 5-95 5-95
  Range 5-7 30-40 10-90 20-80
  Pit 12-20 30-40 15-85 20-80"
            }
            Self::Taklamakan => {
                "Hill 1-3 20-30 30-70 30-70
  Hill 2-4 60-85 0-5 0-100
  Hill 2-4 60-85 95-100 0-100
  Hill 3-4 60-85 20-80 0-5
  Hill 3-4 60-85 20-80 95-100
  Smooth 3 0 0 0"
            }
            Self::OldWorld => {
                "Range 3 70 15-85 20-80
  Hill 2-3 50-70 15-45 20-80
  Hill 2-3 50-70 65-85 20-80
  Hill 4-6 20-25 15-85 20-80
  Multiply 0.5 land 0 0
  Smooth 2 0 0 0
  Range 3-4 20-50 15-35 20-45
  Range 2-4 20-50 65-85 45-80
  Strait 3-7 vertical 0 0
  Trough 6-8 20-50 15-85 45-65
  Pit 5-6 20-30 10-90 10-90"
            }
            Self::Fractious => {
                "Hill 12-15 50-80 5-95 5-95
  Mask -1.5 0 0 0
  Mask 3 0 0 0
  Add -20 30-100 0 0
  Range 6-8 40-50 5-95 10-90"
            }
        }
    }
}

/// `getBlobPower(cells)` / `getLinePower(cells)` (`heightmap-generator.ts:23-60`).
fn blob_power(cells: u32) -> f64 {
    match cells {
        1000 => 0.93,
        2000 => 0.95,
        5000 => 0.97,
        10000 => 0.98,
        20000 => 0.99,
        30000 => 0.991,
        40000 => 0.993,
        50000 => 0.994,
        60000 => 0.995,
        70000 => 0.9955,
        80000 => 0.996,
        90000 => 0.9964,
        100000 => 0.9973,
        _ => 0.98,
    }
}

fn line_power(cells: u32) -> f64 {
    match cells {
        1000 => 0.75,
        2000 => 0.77,
        5000 => 0.79,
        10000 => 0.81,
        20000 => 0.82,
        30000 => 0.83,
        40000 => 0.84,
        50000 => 0.86,
        60000 => 0.87,
        70000 => 0.88,
        80000 => 0.91,
        90000 => 0.92,
        100000 => 0.93,
        _ => 0.81,
    }
}

/// Heightmap generator operating on an existing jittered grid.
pub struct HeightmapGenerator<'a> {
    pub points: &'a [[f64; 2]],
    pub neighbors: &'a [Vec<u32>],
    pub cells_x: u32,
    pub cells_y: u32,
    pub spacing: f64,
    pub width: f64,
    pub height: f64,
    pub heights: Vec<u8>,
    blob_power: f64,
    line_power: f64,
    rng: Alea,
}

impl<'a> HeightmapGenerator<'a> {
    /// `setGraph(graph)` + `Math.random = Alea(seed)`.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        points: &'a [[f64; 2]],
        neighbors: &'a [Vec<u32>],
        cells_x: u32,
        cells_y: u32,
        spacing: f64,
        width: f64,
        height: f64,
        cells_desired: u32,
        seed: &str,
    ) -> Self {
        Self {
            points,
            neighbors,
            cells_x,
            cells_y,
            spacing,
            width,
            height,
            heights: vec![0; points.len()],
            blob_power: blob_power(cells_desired),
            line_power: line_power(cells_desired),
            rng: Alea::new(seed),
        }
    }

    /// Seeds the generator with an existing height array (for interactive editing tools).
    pub fn with_heights(mut self, heights: Vec<u8>) -> Self {
        if heights.len() == self.points.len() {
            self.heights = heights;
        }
        self
    }

    /// Consumes the generator and returns the resulting heights.
    pub fn into_heights(self) -> Vec<u8> {
        self.heights
    }

    /// `HeightmapGenerator.generate(graph)` for a built-in template.
    pub fn from_template(mut self, template: HeightmapTemplate) -> Vec<u8> {
        for step in template.script().lines() {
            let mut parts = step.split_whitespace();
            let Some(tool) = parts.next() else { continue };
            let a2 = parts.next().unwrap_or("0");
            let a3 = parts.next().unwrap_or("0");
            let a4 = parts.next().unwrap_or("0");
            let a5 = parts.next().unwrap_or("0");
            self.add_step(tool, a2, a3, a4, a5);
        }
        self.heights
    }

    /// `addStep(tool, ...)`.
    pub fn add_step(&mut self, tool: &str, a2: &str, a3: &str, a4: &str, a5: &str) {
        match tool {
            "Hill" => self.add_hill(a2, a3, a4, a5),
            "Pit" => self.add_pit(a2, a3, a4, a5),
            "Range" => self.add_range(a2, a3, a4, a5),
            "Trough" => self.add_trough(a2, a3, a4, a5),
            "Strait" => self.add_strait(a2, a3),
            "Mask" => self.mask(a2.parse::<f64>().unwrap_or(1.0)),
            "Invert" => self.invert(a2.parse::<f64>().unwrap_or(0.0), a3),
            "Add" => self.modify(a3, a2.parse::<f64>().unwrap_or(0.0), 1.0),
            "Multiply" => self.modify(a3, 0.0, a2.parse::<f64>().unwrap_or(1.0)),
            "Smooth" => self.smooth(a2.parse::<f64>().unwrap_or(2.0), 0.0),
            _ => {}
        }
    }

    /// `addHill(count, height, rangeX, rangeY)`.
    pub fn add_hill(&mut self, count: &str, height: &str, range_x: &str, range_y: &str) {
        let desired = get_number_in_range(count, &mut self.rng);
        for _ in 0..(desired.max(0.0) as usize) {
            if !self.add_one_hill(height, range_x, range_y) {
                break;
            }
        }
    }

    fn add_one_hill(&mut self, height: &str, range_x: &str, range_y: &str) -> bool {
        let mut change = vec![0u8; self.heights.len()];
        let h = lim(get_number_in_range(height, &mut self.rng));
        let mut limit = 0;
        let start = loop {
            let x = get_point_in_range(range_x, self.width, &mut self.rng);
            let y = get_point_in_range(range_y, self.height, &mut self.rng);
            let start = find_grid_cell(x, y, self.spacing, self.cells_x, self.cells_y);
            limit += 1;
            if !(self.heights[start] as f64 + h > 90.0 && limit < 50) {
                break start;
            }
        };

        change[start] = h as u8;
        let mut queue: VecDeque<usize> = VecDeque::new();
        queue.push_back(start);
        while let Some(q) = queue.pop_front() {
            let base = change[q] as f64;
            for &c in &self.neighbors[q] {
                let c = c as usize;
                if change[c] != 0 {
                    continue;
                }
                let next = base.powf(self.blob_power) * (self.rng.next_f64() * 0.2 + 0.9);
                change[c] = next as u8;
                if change[c] > 1 {
                    queue.push_back(c);
                }
            }
        }

        for (h, &delta) in self.heights.iter_mut().zip(change.iter()) {
            *h = lim(*h as f64 + delta as f64) as u8;
        }
        true
    }

    /// `addPit(count, height, rangeX, rangeY)`.
    pub fn add_pit(&mut self, count: &str, height: &str, range_x: &str, range_y: &str) {
        let desired = get_number_in_range(count, &mut self.rng);
        for _ in 0..(desired.max(0.0) as usize) {
            // `addOnePit` may bail out mid-way (h < 1); the outer count loop continues,
            // matching the JS `return` inside the closure.
            self.add_one_pit(height, range_x, range_y);
        }
    }

    fn add_one_pit(&mut self, height: &str, range_x: &str, range_y: &str) -> bool {
        let mut used = vec![false; self.heights.len()];
        let mut h = lim(get_number_in_range(height, &mut self.rng));
        let mut limit = 0;
        let start = loop {
            let x = get_point_in_range(range_x, self.width, &mut self.rng);
            let y = get_point_in_range(range_y, self.height, &mut self.rng);
            let start = find_grid_cell(x, y, self.spacing, self.cells_x, self.cells_y);
            limit += 1;
            if !(self.heights[start] < 20 && limit < 50) {
                break start;
            }
        };

        let mut queue: VecDeque<usize> = VecDeque::new();
        queue.push_back(start);
        while let Some(q) = queue.pop_front() {
            h = h.powf(self.blob_power) * (self.rng.next_f64() * 0.2 + 0.9);
            if h < 1.0 {
                return false;
            }
            for &c in &self.neighbors[q] {
                let c = c as usize;
                if used[c] {
                    continue;
                }
                let delta = h * (self.rng.next_f64() * 0.2 + 0.9);
                self.heights[c] = lim(self.heights[c] as f64 - delta) as u8;
                used[c] = true;
                queue.push_back(c);
            }
        }
        true
    }

    /// `addRange(count, height, rangeX, rangeY)`.
    pub fn add_range(&mut self, count: &str, height: &str, range_x: &str, range_y: &str) {
        let desired = get_number_in_range(count, &mut self.rng);
        for _ in 0..(desired.max(0.0) as usize) {
            self.add_one_ridge(height, range_x, range_y, 0.15, true);
        }
    }

    /// `addTrough(count, height, rangeX, rangeY)`.
    pub fn add_trough(&mut self, count: &str, height: &str, range_x: &str, range_y: &str) {
        let desired = get_number_in_range(count, &mut self.rng);
        for _ in 0..(desired.max(0.0) as usize) {
            self.add_one_ridge(height, range_x, range_y, 0.2, false);
        }
    }

    fn add_one_ridge(
        &mut self,
        height: &str,
        range_x: &str,
        range_y: &str,
        randomness: f64,
        raise: bool,
    ) {
        let mut used = vec![false; self.heights.len()];
        let mut h = lim(get_number_in_range(height, &mut self.rng));
        // JS strings are always truthy, so `if (rangeX && rangeY)` runs even for "0".
        let (start_cell, end_cell) = if raise {
            let start_x = get_point_in_range(range_x, self.width, &mut self.rng);
            let start_y = get_point_in_range(range_y, self.height, &mut self.rng);
            let (end_x, end_y) = self.pick_end_point(start_x, start_y, 8.0, 3.0);
            (
                find_grid_cell(start_x, start_y, self.spacing, self.cells_x, self.cells_y),
                find_grid_cell(end_x, end_y, self.spacing, self.cells_x, self.cells_y),
            )
        } else {
            let mut limit = 0;
            let (start_x, start_y, start_cell) = loop {
                let x = get_point_in_range(range_x, self.width, &mut self.rng);
                let y = get_point_in_range(range_y, self.height, &mut self.rng);
                let cell = find_grid_cell(x, y, self.spacing, self.cells_x, self.cells_y);
                limit += 1;
                if !(self.heights[cell] < 20 && limit < 50) {
                    break (x, y, cell);
                }
            };
            let (end_x, end_y) = self.pick_end_point(start_x, start_y, 8.0, 2.0);
            (
                start_cell,
                find_grid_cell(end_x, end_y, self.spacing, self.cells_x, self.cells_y),
            )
        };

        let range = self.get_range(&mut used, start_cell, end_cell, randomness);

        let mut queue: Vec<usize> = range.clone();
        let mut levels = 0usize;
        while !queue.is_empty() {
            let frontier = std::mem::take(&mut queue);
            levels += 1;
            for &i in &frontier {
                let delta = h * (self.rng.next_f64() * 0.3 + 0.85);
                let value = if raise {
                    self.heights[i] as f64 + delta
                } else {
                    self.heights[i] as f64 - delta
                };
                self.heights[i] = lim(value) as u8;
            }
            h = h.powf(self.line_power) - 1.0;
            if h < 2.0 {
                break;
            }
            for &f in &frontier {
                for &i in &self.neighbors[f] {
                    let i = i as usize;
                    if !used[i] {
                        queue.push(i);
                        used[i] = true;
                    }
                }
            }
        }

        for (d, &cell) in range.iter().enumerate() {
            if d % 6 != 0 {
                continue;
            }
            let mut cur = cell;
            for _ in 0..levels {
                let neighbors = &self.neighbors[cur];
                if neighbors.is_empty() {
                    continue;
                }
                let mut best = 0usize;
                let mut best_h = self.heights[neighbors[0] as usize];
                for (idx, &n) in neighbors.iter().enumerate().skip(1) {
                    let nh = self.heights[n as usize];
                    if nh < best_h {
                        best_h = nh;
                        best = idx;
                    }
                }
                let min = neighbors[best] as usize;
                self.heights[min] =
                    lim((self.heights[cur] as f64 * 2.0 + self.heights[min] as f64) / 3.0) as u8;
                cur = min;
            }
        }
    }

    /// Start/end selection shared by `addRange`/`addTrough`.
    fn pick_end_point(
        &mut self,
        start_x: f64,
        start_y: f64,
        min_div: f64,
        max_div: f64,
    ) -> (f64, f64) {
        let mut limit = 0;
        loop {
            let end_x = self.rng.next_f64() * self.width * 0.8 + self.width * 0.1;
            let end_y = self.rng.next_f64() * self.height * 0.7 + self.height * 0.15;
            let dist = (end_y - start_y).abs() + (end_x - start_x).abs();
            limit += 1;
            let too_close = dist < self.width / min_div;
            let too_far = dist > self.width / max_div;
            if !((too_close || too_far) && limit < 50) {
                return (end_x, end_y);
            }
        }
    }

    /// `getRange(cur, end)` — greedy walk towards `end` with random detours.
    fn get_range(
        &mut self,
        used: &mut [bool],
        start: usize,
        end: usize,
        randomness: f64,
    ) -> Vec<usize> {
        let mut range = vec![start];
        let mut cur = start;
        used[cur] = true;
        let cap = self.points.len().saturating_mul(64).max(1024);
        let mut steps = 0;

        while cur != end && steps < cap {
            steps += 1;
            let mut min = f64::INFINITY;
            let mut next = None;
            for &e in &self.neighbors[cur] {
                let e = e as usize;
                if used[e] {
                    continue;
                }
                let diff = (self.points[end][0] - self.points[e][0]).powi(2)
                    + (self.points[end][1] - self.points[e][1]).powi(2);
                let diff = if self.rng.next_f64() > 1.0 - randomness {
                    diff / 2.0
                } else {
                    diff
                };
                if diff < min {
                    min = diff;
                    next = Some(e);
                }
            }
            let Some(next) = next else { break };
            cur = next;
            range.push(cur);
            used[cur] = true;
        }

        range
    }

    /// `addStrait(width, direction)`.
    pub fn add_strait(&mut self, width: &str, direction: &str) {
        let desired_width =
            get_number_in_range(width, &mut self.rng).min(self.cells_x as f64 / 3.0);
        if desired_width < 1.0 && self.rng.p(desired_width) {
            return;
        }

        let mut used = vec![false; self.heights.len()];
        let vert = direction != "horizontal";
        let start_x = if vert {
            (self.rng.next_f64() * self.width * 0.4 + self.width * 0.3).floor()
        } else {
            5.0
        };
        let start_y = if vert {
            5.0
        } else {
            (self.rng.next_f64() * self.height * 0.4 + self.height * 0.3).floor()
        };
        let end_x = if vert {
            (self.width - start_x - self.width * 0.1 + self.rng.next_f64() * self.width * 0.2)
                .floor()
        } else {
            self.width - 5.0
        };
        let end_y = if vert {
            self.height - 5.0
        } else {
            (self.height - start_y - self.height * 0.1 + self.rng.next_f64() * self.height * 0.2)
                .floor()
        };

        let start = find_grid_cell(start_x, start_y, self.spacing, self.cells_x, self.cells_y);
        let end = find_grid_cell(end_x, end_y, self.spacing, self.cells_x, self.cells_y);

        let mut range = self.get_strait_range(start, end);
        let mut query: Vec<usize> = Vec::new();
        let step = 0.1 / desired_width;

        for i in 0..(desired_width.max(0.0) as usize) {
            let remaining = desired_width - i as f64;
            let exp = 0.9 - step * remaining;
            for &r in &range {
                for &e in &self.neighbors[r] {
                    let e = e as usize;
                    if used[e] {
                        continue;
                    }
                    used[e] = true;
                    query.push(e);
                    let value = (self.heights[e] as f64).powf(exp);
                    self.heights[e] = value as u8;
                    if self.heights[e] > 100 {
                        self.heights[e] = 5;
                    }
                }
            }
            range = query.clone();
        }
    }

    fn get_strait_range(&mut self, start: usize, end: usize) -> Vec<usize> {
        let mut range = Vec::new();
        let mut cur = start;
        let cap = self.points.len().saturating_mul(64).max(1024);
        let mut steps = 0;
        while cur != end && steps < cap {
            steps += 1;
            let mut min = f64::INFINITY;
            let mut next = None;
            for &e in &self.neighbors[cur] {
                let e = e as usize;
                let mut diff = (self.points[end][0] - self.points[e][0]).powi(2)
                    + (self.points[end][1] - self.points[e][1]).powi(2);
                if self.rng.next_f64() > 0.8 {
                    diff /= 2.0;
                }
                if diff < min {
                    min = diff;
                    next = Some(e);
                }
            }
            let Some(next) = next else { break };
            cur = next;
            range.push(cur);
        }
        range
    }

    /// `modify(range, add, mult, power)`.
    pub fn modify(&mut self, range: &str, add: f64, mult: f64) {
        let (min, max, is_land) = match range {
            "land" => (20.0, 100.0, true),
            "all" => (0.0, 100.0, false),
            other => {
                let mut it = other.split('-');
                let min = it.next().and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
                let max = it
                    .next()
                    .and_then(|v| v.parse::<f64>().ok())
                    .unwrap_or(100.0);
                (min, max, false)
            }
        };

        for h in &mut self.heights {
            let mut value = *h as f64;
            if value < min || value > max {
                continue;
            }
            if add != 0.0 {
                value = if is_land {
                    (value + add).max(20.0)
                } else {
                    value + add
                };
            }
            if mult != 1.0 {
                value = if is_land {
                    (value - 20.0) * mult + 20.0
                } else {
                    value * mult
                };
            }
            *h = lim(value) as u8;
        }
    }

    /// `smooth(fr = 2, add = 0)`.
    pub fn smooth(&mut self, fr: f64, add: f64) {
        let previous = self.heights.clone();
        for i in 0..previous.len() {
            let mut sum = previous[i] as f64;
            let mut count = 1.0;
            for &c in &self.neighbors[i] {
                sum += previous[c as usize] as f64;
                count += 1.0;
            }
            let mean = sum / count;
            let value = if fr == 1.0 {
                mean + add
            } else {
                lim((previous[i] as f64 * (fr - 1.0) + mean + add) / fr)
            };
            self.heights[i] = value as u8;
        }
    }

    /// `mask(power = 1)`.
    pub fn mask(&mut self, power: f64) {
        let fr = if power != 0.0 { power.abs() } else { 1.0 };
        for i in 0..self.heights.len() {
            let [x, y] = self.points[i];
            let nx = (2.0 * x) / self.width - 1.0;
            let ny = (2.0 * y) / self.height - 1.0;
            let mut distance = (1.0 - nx * nx) * (1.0 - ny * ny);
            if power < 0.0 {
                distance = 1.0 - distance;
            }
            let masked = self.heights[i] as f64 * distance;
            let value = lim((self.heights[i] as f64 * (fr - 1.0) + masked) / fr);
            self.heights[i] = value as u8;
        }
    }

    /// `invert(count, axes)`.
    pub fn invert(&mut self, count: f64, axes: &str) {
        if !self.rng.p(count) {
            return;
        }
        let invert_x = axes != "y";
        let invert_y = axes != "x";
        let mut inverted = vec![0u8; self.heights.len()];
        for (i, out) in inverted.iter_mut().enumerate() {
            let x = i as u32 % self.cells_x;
            let y = i as u32 / self.cells_x;
            let nx = if invert_x { self.cells_x - x - 1 } else { x };
            let ny = if invert_y { self.cells_y - y - 1 } else { y };
            let idx = (nx + ny * self.cells_x) as usize;
            *out = self.heights.get(idx).copied().unwrap_or(0);
        }
        self.heights = inverted;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square_grid(n: u32) -> (Vec<[f64; 2]>, Vec<Vec<u32>>) {
        let mut points = Vec::new();
        let mut neighbors = Vec::new();
        for y in 0..n {
            for x in 0..n {
                points.push([x as f64 * 10.0, y as f64 * 10.0]);
            }
        }
        for y in 0..n {
            for x in 0..n {
                let i = y * n + x;
                let mut ns = Vec::new();
                if x > 0 {
                    ns.push(i - 1);
                }
                if x + 1 < n {
                    ns.push(i + 1);
                }
                if y > 0 {
                    ns.push(i - n);
                }
                if y + 1 < n {
                    ns.push(i + n);
                }
                neighbors.push(ns);
            }
        }
        (points, neighbors)
    }

    #[test]
    fn continents_template_is_deterministic() {
        let (points, neighbors) = square_grid(30);
        let a =
            HeightmapGenerator::new(&points, &neighbors, 30, 30, 10.0, 300.0, 300.0, 900, "123")
                .from_template(HeightmapTemplate::Continents);
        let b =
            HeightmapGenerator::new(&points, &neighbors, 30, 30, 10.0, 300.0, 300.0, 900, "123")
                .from_template(HeightmapTemplate::Continents);
        assert_eq!(a, b);
        assert_eq!(a.len(), 900);
        assert!(a.iter().any(|&h| h >= 20));
    }

    #[test]
    fn different_seeds_produce_different_maps() {
        let (points, neighbors) = square_grid(25);
        let a = HeightmapGenerator::new(&points, &neighbors, 25, 25, 10.0, 250.0, 250.0, 625, "1")
            .from_template(HeightmapTemplate::Archipelago);
        let b = HeightmapGenerator::new(&points, &neighbors, 25, 25, 10.0, 250.0, 250.0, 625, "2")
            .from_template(HeightmapTemplate::Archipelago);
        assert_ne!(a, b);
    }

    #[test]
    fn mask_keeps_center_and_flattens_edges() {
        let (points, neighbors) = square_grid(11);
        let mut gen =
            HeightmapGenerator::new(&points, &neighbors, 11, 11, 10.0, 100.0, 100.0, 121, "x");
        gen.heights = vec![100; 121];
        gen.mask(1.0);
        let center = 5 * 11 + 5;
        assert_eq!(gen.heights[center], 100);
        assert_eq!(gen.heights[0], 0);
    }
}
