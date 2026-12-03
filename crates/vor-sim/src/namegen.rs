//! Name generation — port of FMG `src/generators/names-generator.ts`.
//!
//! A per-namebase Markov chain is built from the sample names (pseudo-syllable
//! splitting identical to Azgaar's), then names are assembled with the same
//! length constraints and cleanup rules. The sample data lives in
//! `namebases_data.rs`.

use std::collections::HashMap;

use crate::namebases_data::{NameBaseData, NAME_BASES};
use crate::rng::Alea;

type MarkovChain = HashMap<String, Vec<String>>;

/// Human-readable vowel set used by FMG's `isVowel`.
fn is_vowel(c: char) -> bool {
    "aeiouyɑ'əøɛœæɶɒɨɪɔɐʊɤɯаоиеёэыуюяàèìòùỳẁȁȅȉȍȕáéíóúýẃőűâêîôûŷŵäëïöüÿẅãẽĩõũỹąęįǫųāēīōūȳăĕĭŏŭǎěǐǒǔȧėȯẏẇạẹịọụỵẉḛḭṵṳ"
        .contains(c)
}

fn is_basic_ascii(name: &str) -> bool {
    name.chars().all(|c| (' '..='~').contains(&c))
}

/// Build a Markov chain from a comma-separated sample list.
fn calculate_chain(names_list: &str) -> MarkovChain {
    let mut chain: MarkovChain = HashMap::new();

    for raw in names_list.split(',') {
        let name: Vec<char> = raw.trim().to_lowercase().chars().collect();
        if name.is_empty() {
            continue;
        }
        let basic = is_basic_ascii(&raw.trim().to_lowercase());

        let mut i: isize = -1;
        while i < name.len() as isize {
            let prev = if i >= 0 {
                name.get(i as usize)
                    .map(|c| c.to_string())
                    .unwrap_or_default()
            } else {
                String::new()
            };
            let mut syllable = String::new();
            let mut v = false;
            let mut c = (i + 1) as usize;

            while c < name.len() && syllable.chars().count() < 5 {
                let that = name[c];
                let next = name.get(c + 1).copied();
                syllable.push(that);
                if syllable == " " || syllable == "-" {
                    break;
                }
                let Some(next) = next else { break };
                if next == ' ' || next == '-' {
                    break;
                }
                if is_vowel(that) {
                    v = true;
                }
                if that == 'y' && next == 'e' {
                    c += 1;
                    continue;
                }
                if basic
                    && ((that == 'o' && next == 'o')
                        || (that == 'e' && next == 'e')
                        || (that == 'a' && next == 'e')
                        || (that == 'c' && next == 'h'))
                {
                    c += 1;
                    continue;
                }
                if is_vowel(that) == is_vowel(next) {
                    break;
                }
                if v && name.get(c + 2).is_some_and(|&n| is_vowel(n)) {
                    break;
                }
                c += 1;
            }

            chain.entry(prev).or_default().push(syllable.clone());
            let len = syllable.chars().count().max(1) as isize;
            i += len;
        }
    }

    chain
}

/// Name generator with lazily-built Markov chains.
pub struct NameGenerator {
    chains: Vec<Option<MarkovChain>>,
}

impl Default for NameGenerator {
    fn default() -> Self {
        Self::new()
    }
}

impl NameGenerator {
    pub fn new() -> Self {
        Self {
            chains: (0..NAME_BASES.len()).map(|_| None).collect(),
        }
    }

    /// Number of available name bases.
    pub fn base_count(&self) -> usize {
        NAME_BASES.len()
    }

    /// Namebase metadata (for UI / tests).
    pub fn base(&self, index: usize) -> Option<&'static NameBaseData> {
        NAME_BASES.get(index)
    }

    fn chain(&mut self, base: usize) -> Option<&MarkovChain> {
        let entry = self.chains.get_mut(base)?;
        if entry.is_none() {
            *entry = Some(calculate_chain(NAME_BASES[base].base));
        }
        entry.as_ref()
    }

    /// `Names.getBase(base, min, max, dupl)`.
    pub fn get_base(
        &mut self,
        base: usize,
        min: Option<u32>,
        max: Option<u32>,
        duplicate: Option<&str>,
        rng: &mut Alea,
    ) -> String {
        let Some(data) = NAME_BASES.get(base) else {
            return "ERROR".to_string();
        };
        let min = min.unwrap_or(data.min) as usize;
        let max = max.unwrap_or(data.max) as usize;
        let dupl = duplicate.unwrap_or(data.duplicate);

        let Some(chain) = self.chain(base) else {
            return "ERROR".to_string();
        };
        let Some(empty) = chain.get("") else {
            return "ERROR".to_string();
        };

        let mut v = empty;
        let Some(mut cur) = rng.ra(v).cloned() else {
            return "ERROR".to_string();
        };
        let mut w = String::new();

        for _ in 0..20 {
            if cur.is_empty() {
                if w.chars().count() < min {
                    cur.clear();
                    w.clear();
                    v = empty;
                } else {
                    break;
                }
            } else {
                if w.chars().count() + cur.chars().count() > max {
                    if w.chars().count() < min {
                        w.push_str(&cur);
                    }
                    break;
                }
                let last = cur
                    .chars()
                    .last()
                    .map(|c| c.to_string())
                    .unwrap_or_default();
                v = chain.get(&last).unwrap_or(empty);
            }
            w.push_str(&cur);
            cur = rng.ra(v).cloned().unwrap_or_default();
        }

        let mut chars: Vec<char> = w.chars().collect();
        if matches!(chars.last(), Some('\'') | Some(' ') | Some('-')) {
            chars.pop();
        }

        let mut name = String::new();
        for i in 0..chars.len() {
            let c = chars[i];
            if chars.get(i + 1) == Some(&c) && !dupl.contains(c) {
                continue;
            }
            let last = name.chars().last();
            if last == Some('-') && c == ' ' {
                continue;
            } else if last.is_none() || last == Some(' ') || last == Some('-') {
                name.extend(c.to_uppercase());
            } else if (c == 'a' && chars.get(i + 1) == Some(&'e'))
                || (i + 2 < chars.len() && c == chars[i + 1] && c == chars[i + 2])
            {
                continue;
            } else {
                name.push(c);
            }
        }

        if name.split(' ').any(|part| part.chars().count() < 2) {
            name = name
                .split(' ')
                .enumerate()
                .map(|(i, part)| {
                    if i == 0 {
                        part.to_string()
                    } else {
                        part.to_lowercase()
                    }
                })
                .collect();
        }

        if name.chars().count() < 2 {
            name = rng
                .ra(&NAME_BASES[base].base.split(',').collect::<Vec<_>>())
                .map(|s| s.to_string())
                .unwrap_or_else(|| "Nameless".to_string());
        }

        name
    }

    /// `Names.getBaseShort(base)` — shorter names for states/burgs.
    pub fn get_base_short(&mut self, base: usize, rng: &mut Alea) -> String {
        let Some(data) = NAME_BASES.get(base) else {
            return "ERROR".to_string();
        };
        let min = data.min.saturating_sub(1);
        let max = (data.max.saturating_sub(2)).max(min);
        self.get_base(base, Some(min), Some(max), Some(""), rng)
    }

    /// `Names.getCulture(culture_base)`.
    pub fn culture_name(&mut self, base: usize, rng: &mut Alea) -> String {
        self.get_base(base, None, None, None, rng)
    }

    /// `Names.getState(name, culture)` — suffix rules for country names.
    pub fn state_name(&mut self, base: usize, rng: &mut Alea) -> String {
        let short = self.get_base_short(base, rng);
        self.apply_state_suffix(short, base, rng)
    }

    fn apply_state_suffix(&mut self, name: String, base: usize, rng: &mut Alea) -> String {
        let mut chars: Vec<char> = name.chars().collect();
        if chars.contains(&' ') {
            let joined: String = chars
                .iter()
                .filter(|c| **c != ' ')
                .collect::<String>()
                .to_lowercase();
            chars = joined.chars().collect();
            if let Some(first) = chars.first_mut() {
                *first = first.to_uppercase().next().unwrap_or(*first);
            }
        }
        let mut name: String = chars.into_iter().collect();

        if name.chars().count() > 6 && name.ends_with("berg") {
            pop_chars(&mut name, 4);
        }
        if name.chars().count() > 5 && name.ends_with("ton") {
            pop_chars(&mut name, 3);
        }

        let last_two: String = name
            .chars()
            .rev()
            .take(2)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        if base == 5 && ["sk", "ev", "ov"].contains(&last_two.as_str()) {
            pop_chars(&mut name, 2);
        } else if base == 12 {
            let last = name.chars().last().unwrap_or(' ');
            return if is_vowel(last) {
                name
            } else {
                format!("{name}u")
            };
        } else if base == 18 && rng.p(0.4) {
            let first = name.chars().next().unwrap_or(' ');
            name = if is_vowel(first.to_lowercase().next().unwrap_or(first)) {
                format!("Al{}", name.to_lowercase())
            } else {
                format!("Al {name}")
            };
        }

        if (33..42).contains(&base) {
            return name;
        }

        let len = name.chars().count();
        if len > 3 && is_vowel(name.chars().last().unwrap_or(' ')) {
            let second_last = name.chars().rev().nth(1).unwrap_or(' ');
            if is_vowel(second_last) && rng.p(0.85) {
                pop_chars(&mut name, 2);
            } else if rng.p(0.7) {
                pop_chars(&mut name, 1);
            } else {
                return name;
            }
        } else if rng.p(0.4) {
            return name;
        }

        let rnd = rng.next_f64();
        let l = name.chars().count();
        let mut suffix = "ia";
        if (base == 3 || base == 4 || base == 13) && rnd < 0.03 && l < 7 {
            suffix = "terra";
        } else if base == 2 && rnd < 0.03 && l < 7 {
            suffix = "terre";
        } else if l < 7
            && ((base == 0 && rnd < 0.5)
                || (base == 1 && rnd < 0.4)
                || (base == 6 && rnd < 0.3)
                || (base == 32 && rnd < 0.1))
        {
            suffix = "land";
        } else if base == 7 && rnd < 0.1 {
            suffix = "eia";
        } else if base == 9 && rnd < 0.35 {
            suffix = "maa";
        } else if base == 15 && rnd < 0.4 && l < 6 {
            suffix = "orszag";
        } else if base == 16 {
            suffix = if rnd < 0.6 { "yurt" } else { "eli" };
        } else if base == 10 {
            suffix = "guk";
        } else if base == 11 {
            suffix = " Guo";
        } else if base == 14 {
            suffix = if rnd < 0.5 && l < 6 { "tlan" } else { "co" };
        } else if (base == 17 || base == 18) && rnd < 0.8 {
            suffix = "a";
        }

        validate_suffix(name, suffix)
    }
}

fn pop_chars(value: &mut String, count: usize) {
    for _ in 0..count {
        value.pop();
    }
}

fn validate_suffix(name: String, suffix: &str) -> String {
    if name.ends_with(suffix) {
        return name;
    }
    let mut chars: Vec<char> = name.chars().collect();
    let s1 = suffix.chars().next().unwrap_or(' ');

    if chars.last() == Some(&s1) {
        chars.pop();
    }
    if chars.len() >= 2 {
        let last = chars[chars.len() - 1];
        let prev = chars[chars.len() - 2];
        if is_vowel(s1) == is_vowel(last) && is_vowel(s1) == is_vowel(prev) {
            chars.pop();
        }
    }
    if chars.last() == Some(&s1) {
        chars.pop();
    }
    chars.into_iter().collect::<String>() + suffix
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_namebase_builds_a_chain() {
        let mut gen = NameGenerator::new();
        for base in 0..gen.base_count() {
            let chain = gen.chain(base).expect("chain");
            assert!(chain.contains_key(""), "base {base} has no start syllables");
        }
    }

    #[test]
    fn generated_names_are_deterministic_and_capitalized() {
        let mut a = NameGenerator::new();
        let mut b = NameGenerator::new();
        let mut ra = Alea::new("seed");
        let mut rb = Alea::new("seed");
        let name_a = a.get_base(1, None, None, None, &mut ra);
        let name_b = b.get_base(1, None, None, None, &mut rb);
        assert_eq!(name_a, name_b);
        assert!(name_a.chars().next().is_some_and(|c| c.is_uppercase()));
        assert!(name_a.chars().count() >= 2);
    }
}
