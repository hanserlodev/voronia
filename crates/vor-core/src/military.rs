//! Lossless typed helpers for FMG's military, diplomacy, and campaign data.
//!
//! `State::{military, diplomacy, campaigns}` remain stored as `serde_json::Value`
//! so `.map` → FMG Full JSON round-trips stay 100% lossless. These types provide
//! structured access and serialization matching Azgaar FMG's exact JSON shapes.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

fn de_u8_or_bool<'de, D>(deserializer: D) -> Result<u8, D::Error>
where
    D: Deserializer<'de>,
{
    struct U8OrBoolVisitor;

    impl<'de> serde::de::Visitor<'de> for U8OrBoolVisitor {
        type Value = u8;

        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("a u8 integer or boolean")
        }

        fn visit_bool<E>(self, v: bool) -> Result<Self::Value, E> {
            Ok(u8::from(v))
        }

        fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E> {
            Ok(v.min(u8::MAX as u64) as u8)
        }

        fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E> {
            Ok(v.clamp(0, u8::MAX as i64) as u8)
        }

        fn visit_f64<E>(self, v: f64) -> Result<Self::Value, E> {
            Ok(v.clamp(0.0, u8::MAX as f64) as u8)
        }
    }

    deserializer.deserialize_any(U8OrBoolVisitor)
}

/// A military regiment or naval fleet belonging to a [`crate::State`].
///
/// Field names match FMG's `Regiment` JSON object (`military-generator.ts`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Regiment {
    /// Regiment id within its state.
    #[serde(default)]
    pub i: u32,
    /// Total troops (mirrors `a` in FMG when populated).
    #[serde(default)]
    pub t: u32,
    /// Display name (e.g. `"1st (Alga) Regiment"`, `"1st Fleet"`).
    #[serde(default)]
    pub name: String,
    /// Regiment army troop count.
    #[serde(default)]
    pub a: u32,
    /// Separate-regiment flag (1 for fleets / standalone unit types).
    #[serde(default, deserialize_with = "de_u8_or_bool")]
    pub s: u8,
    /// Pack cell index where the regiment is stationed.
    #[serde(default)]
    pub cell: u32,
    /// Current X coordinate in map space.
    #[serde(default)]
    pub x: f32,
    /// Current Y coordinate in map space.
    #[serde(default)]
    pub y: f32,
    /// Base X coordinate (origin before movement).
    #[serde(default)]
    pub bx: f32,
    /// Base Y coordinate (origin before movement).
    #[serde(default)]
    pub by: f32,
    /// Unit composition map (`unit_name -> count`).
    #[serde(default)]
    pub u: BTreeMap<String, u32>,
    /// Naval unit flag (`1` = fleet, `0` = land regiment).
    #[serde(default, deserialize_with = "de_u8_or_bool")]
    pub n: u8,
    /// Primary unit category (`"melee"`, `"ranged"`, `"mounted"`, `"machinery"`, `"naval"`).
    #[serde(default, rename = "type")]
    pub unit_type: String,
    /// Display emblem / emoji icon (e.g. `"⚔️"`, `"🏹"`, `"🐴"`, `"💣"`, `"🌊"`, `"👑"`).
    #[serde(default)]
    pub icon: String,
    /// Owning state id.
    #[serde(default)]
    pub state: u16,
    /// Rotation angle in degrees.
    #[serde(default)]
    pub angle: f32,
}

impl Regiment {
    /// Recomputes `a` and `t` from the sum of unit counts in `u`.
    pub fn recompute_total(&mut self) {
        let total: u32 = self.u.values().copied().fold(0u32, u32::saturating_add);
        self.a = total;
        self.t = total;
    }

    /// Returns true if this regiment is a naval fleet.
    #[inline]
    pub fn is_naval(&self) -> bool {
        self.n != 0
    }
}

/// Parses a `State::military` JSON array into typed [`Regiment`]s.
///
/// Non-array or null values yield an empty `Vec`. Malformed individual entries
/// are skipped safely without panicking.
pub fn regiments_from_value(value: &Value) -> Vec<Regiment> {
    let Some(arr) = value.as_array() else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| serde_json::from_value::<Regiment>(item.clone()).ok())
        .collect()
}

/// Serializes typed [`Regiment`]s into FMG's exact JSON array representation,
/// preserving `i, t, name, a, s, cell, x, y, bx, by, u, n, type, icon, state, angle`.
pub fn regiments_to_value(regiments: &[Regiment]) -> Value {
    let arr: Vec<Value> = regiments
        .iter()
        .map(|r| {
            let mut obj = Map::with_capacity(16);
            obj.insert("i".into(), Value::from(r.i));
            obj.insert("t".into(), Value::from(r.t));
            obj.insert("name".into(), Value::from(r.name.clone()));
            obj.insert("a".into(), Value::from(r.a));
            obj.insert("s".into(), Value::from(r.s));
            obj.insert("cell".into(), Value::from(r.cell));
            obj.insert("x".into(), Value::from(r.x));
            obj.insert("y".into(), Value::from(r.y));
            obj.insert("bx".into(), Value::from(r.bx));
            obj.insert("by".into(), Value::from(r.by));
            let mut u_map = Map::with_capacity(r.u.len());
            for (k, &v) in &r.u {
                u_map.insert(k.clone(), Value::from(v));
            }
            obj.insert("u".into(), Value::Object(u_map));
            obj.insert("n".into(), Value::from(r.n));
            obj.insert("type".into(), Value::from(r.unit_type.clone()));
            obj.insert("icon".into(), Value::from(r.icon.clone()));
            obj.insert("state".into(), Value::from(r.state));
            obj.insert("angle".into(), Value::from(r.angle));
            Value::Object(obj)
        })
        .collect();
    Value::Array(arr)
}

/// A historical or ongoing military campaign / war stored in `State::campaigns`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Campaign {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub start: i32,
    /// End year (`0` indicates an ongoing campaign).
    #[serde(default)]
    pub end: i32,
    #[serde(default)]
    pub attacker: u16,
    #[serde(default)]
    pub defender: u16,
}

/// Parses a `State::campaigns` JSON array into typed [`Campaign`]s.
pub fn campaigns_from_value(value: &Value) -> Vec<Campaign> {
    let Some(arr) = value.as_array() else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| serde_json::from_value::<Campaign>(item.clone()).ok())
        .collect()
}

/// Serializes typed [`Campaign`]s into FMG's JSON array format.
///
/// Ongoing campaigns (`end == 0`) omit the `"end"` key to match FMG's convention.
pub fn campaigns_to_value(campaigns: &[Campaign]) -> Value {
    let arr: Vec<Value> = campaigns
        .iter()
        .map(|c| {
            let mut obj = Map::with_capacity(5);
            obj.insert("name".into(), Value::from(c.name.clone()));
            obj.insert("start".into(), Value::from(c.start));
            if c.end != 0 {
                obj.insert("end".into(), Value::from(c.end));
            }
            obj.insert("attacker".into(), Value::from(c.attacker));
            obj.insert("defender".into(), Value::from(c.defender));
            Value::Object(obj)
        })
        .collect();
    Value::Array(arr)
}

/// Diplomatic relation between two states in FMG's N×N `State::diplomacy` matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum DiplomacyRelation {
    Ally,
    Friendly,
    #[default]
    Neutral,
    Suspicion,
    Enemy,
    Unknown,
    Rival,
    Vassal,
    Suzerain,
    /// Diagonal / neutral placeholder (`"x"` in FMG).
    SelfX,
}

impl DiplomacyRelation {
    /// All relations that can be selected between two distinct states.
    pub const ALL_EDITABLE: [DiplomacyRelation; 9] = [
        DiplomacyRelation::Ally,
        DiplomacyRelation::Friendly,
        DiplomacyRelation::Neutral,
        DiplomacyRelation::Suspicion,
        DiplomacyRelation::Enemy,
        DiplomacyRelation::Unknown,
        DiplomacyRelation::Rival,
        DiplomacyRelation::Vassal,
        DiplomacyRelation::Suzerain,
    ];

    /// FMG canonical string representation.
    pub const fn as_fmg_str(self) -> &'static str {
        match self {
            Self::Ally => "Ally",
            Self::Friendly => "Friendly",
            Self::Neutral => "Neutral",
            Self::Suspicion => "Suspicion",
            Self::Enemy => "Enemy",
            Self::Unknown => "Unknown",
            Self::Rival => "Rival",
            Self::Vassal => "Vassal",
            Self::Suzerain => "Suzerain",
            Self::SelfX => "x",
        }
    }

    /// Parses an FMG relation string into a [`DiplomacyRelation`].
    pub fn from_fmg_str(s: &str) -> Self {
        match s.trim() {
            "Ally" => Self::Ally,
            "Friendly" => Self::Friendly,
            "Neutral" => Self::Neutral,
            "Suspicion" => Self::Suspicion,
            "Enemy" => Self::Enemy,
            "Unknown" => Self::Unknown,
            "Rival" => Self::Rival,
            "Vassal" => Self::Vassal,
            "Suzerain" => Self::Suzerain,
            "x" | "X" => Self::SelfX,
            other => {
                if other.eq_ignore_ascii_case("ally") {
                    Self::Ally
                } else if other.eq_ignore_ascii_case("friendly") {
                    Self::Friendly
                } else if other.eq_ignore_ascii_case("neutral") {
                    Self::Neutral
                } else if other.eq_ignore_ascii_case("suspicion") {
                    Self::Suspicion
                } else if other.eq_ignore_ascii_case("enemy") {
                    Self::Enemy
                } else if other.eq_ignore_ascii_case("rival") {
                    Self::Rival
                } else if other.eq_ignore_ascii_case("vassal") {
                    Self::Vassal
                } else if other.eq_ignore_ascii_case("suzerain") {
                    Self::Suzerain
                } else {
                    Self::Unknown
                }
            }
        }
    }

    /// Reciprocal relation for the counterpart state (`Vassal` ↔ `Suzerain`,
    /// symmetric for all other variants).
    pub const fn reciprocal(self) -> Self {
        match self {
            Self::Vassal => Self::Suzerain,
            Self::Suzerain => Self::Vassal,
            other => other,
        }
    }
}

/// Parses a state's diplomacy JSON array into typed [`DiplomacyRelation`] entries.
pub fn diplomacy_row_from_value(value: &Value) -> Vec<DiplomacyRelation> {
    let Some(arr) = value.as_array() else {
        return Vec::new();
    };
    arr.iter()
        .map(|v| {
            v.as_str()
                .map(DiplomacyRelation::from_fmg_str)
                .unwrap_or(DiplomacyRelation::SelfX)
        })
        .collect()
}

/// Serializes a slice of [`DiplomacyRelation`] into FMG's JSON array of strings.
pub fn diplomacy_row_to_value(row: &[DiplomacyRelation]) -> Value {
    Value::Array(row.iter().map(|r| Value::from(r.as_fmg_str())).collect())
}

/// Definition of a military unit type (FMG `options.military`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MilitaryUnitOption {
    pub name: String,
    pub icon: String,
    pub rural: f32,
    pub urban: f32,
    pub crew: u32,
    pub power: f32,
    pub separate: bool,
    pub naval: bool,
}

impl MilitaryUnitOption {
    /// Returns FMG's unit category string (`"melee"`, `"ranged"`, `"mounted"`,
    /// `"machinery"`, `"naval"`).
    pub fn unit_type(&self) -> &'static str {
        if self.naval || self.name.eq_ignore_ascii_case("fleet") {
            "naval"
        } else if self.name.eq_ignore_ascii_case("archers") {
            "ranged"
        } else if self.name.eq_ignore_ascii_case("cavalry") {
            "mounted"
        } else if self.name.eq_ignore_ascii_case("artillery") {
            "machinery"
        } else {
            "melee"
        }
    }
}

/// Returns FMG's 5 default military unit types (`infantry`, `archers`,
/// `cavalry`, `artillery`, `fleet`), matching `MilitaryModule::getDefaultOptions()`.
pub fn default_military_options() -> Vec<MilitaryUnitOption> {
    vec![
        MilitaryUnitOption {
            name: "infantry".into(),
            icon: "⚔️".into(),
            rural: 0.25,
            urban: 0.2,
            crew: 1,
            power: 1.0,
            separate: false,
            naval: false,
        },
        MilitaryUnitOption {
            name: "archers".into(),
            icon: "🏹".into(),
            rural: 0.12,
            urban: 0.2,
            crew: 1,
            power: 1.0,
            separate: false,
            naval: false,
        },
        MilitaryUnitOption {
            name: "cavalry".into(),
            icon: "🐴".into(),
            rural: 0.12,
            urban: 0.03,
            crew: 2,
            power: 2.0,
            separate: false,
            naval: false,
        },
        MilitaryUnitOption {
            name: "artillery".into(),
            icon: "💣".into(),
            rural: 0.0,
            urban: 0.03,
            crew: 8,
            power: 12.0,
            separate: false,
            naval: false,
        },
        MilitaryUnitOption {
            name: "fleet".into(),
            icon: "🌊".into(),
            rural: 0.0,
            urban: 0.015,
            crew: 100,
            power: 50.0,
            separate: true,
            naval: true,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diplomacy_relation_roundtrip_and_reciprocal() {
        for rel in DiplomacyRelation::ALL_EDITABLE {
            assert_eq!(DiplomacyRelation::from_fmg_str(rel.as_fmg_str()), rel);
        }
        assert_eq!(
            DiplomacyRelation::from_fmg_str("x"),
            DiplomacyRelation::SelfX
        );
        assert_eq!(
            DiplomacyRelation::Vassal.reciprocal(),
            DiplomacyRelation::Suzerain
        );
        assert_eq!(
            DiplomacyRelation::Suzerain.reciprocal(),
            DiplomacyRelation::Vassal
        );
        assert_eq!(
            DiplomacyRelation::Ally.reciprocal(),
            DiplomacyRelation::Ally
        );
        assert_eq!(
            DiplomacyRelation::Enemy.reciprocal(),
            DiplomacyRelation::Enemy
        );
    }

    #[test]
    fn regiment_value_roundtrip_preserves_all_fields() {
        let mut u = BTreeMap::new();
        u.insert("infantry".to_string(), 1200);
        u.insert("archers".to_string(), 450);
        let reg = Regiment {
            i: 3,
            t: 1650,
            name: "1st (Sorvik) Regiment".into(),
            a: 1650,
            s: 0,
            cell: 4115,
            x: 823.5,
            y: 575.25,
            bx: 820.0,
            by: 570.0,
            u,
            n: 0,
            unit_type: "melee".into(),
            icon: "⚔️".into(),
            state: 1,
            angle: 15.0,
        };
        let val = regiments_to_value(std::slice::from_ref(&reg));
        let arr = val.as_array().unwrap();
        assert_eq!(arr.len(), 1);
        assert_eq!(arr[0]["type"], "melee");
        assert_eq!(arr[0]["a"], 1650);
        assert_eq!(arr[0]["t"], 1650);
        let back = regiments_from_value(&val);
        assert_eq!(back, vec![reg]);
    }

    #[test]
    fn campaign_value_roundtrip() {
        let camps = vec![
            Campaign {
                name: "Northern War".into(),
                start: 1417,
                end: 1422,
                attacker: 1,
                defender: 2,
            },
            Campaign {
                name: "Ongoing Conflict".into(),
                start: 1746,
                end: 0,
                attacker: 3,
                defender: 1,
            },
        ];
        let val = campaigns_to_value(&camps);
        assert!(val[1].get("end").is_none());
        let back = campaigns_from_value(&val);
        assert_eq!(back, camps);
    }

    #[test]
    fn sorvik_map_military_diplomacy_roundtrip() {
        let map_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../vor-import/tests/reference/Sorvik-2026-07-24-23-39.map");
        let content = std::fs::read_to_string(&map_path).expect("Sorvik fixture readable");
        let states_line = content
            .lines()
            .find(|l| l.starts_with('[') && l.contains("\"diplomacy\""))
            .expect("states JSON line present");
        let states: Vec<Value> = serde_json::from_str(states_line).expect("valid states JSON");
        assert!(states.len() > 2);

        let mut total_regiments = 0usize;
        let mut total_campaigns = 0usize;
        for st in states.iter().skip(1) {
            if let Some(mil) = st.get("military") {
                let regs = regiments_from_value(mil);
                total_regiments += regs.len();
                let re = regiments_to_value(&regs);
                let regs2 = regiments_from_value(&re);
                assert_eq!(regs, regs2, "regiment round-trip mismatch");
            }
            if let Some(dip) = st.get("diplomacy") {
                let row = diplomacy_row_from_value(dip);
                assert_eq!(row.len(), states.len());
                let re = diplomacy_row_to_value(&row);
                assert_eq!(re, *dip, "diplomacy row round-trip mismatch");
            }
            if let Some(camps) = st.get("campaigns") {
                let parsed = campaigns_from_value(camps);
                total_campaigns += parsed.len();
                let re = campaigns_to_value(&parsed);
                let parsed2 = campaigns_from_value(&re);
                assert_eq!(parsed, parsed2, "campaign round-trip mismatch");
            }
        }
        assert!(total_regiments > 0, "expected regiments in Sorvik fixture");
        assert!(total_campaigns > 0, "expected campaigns in Sorvik fixture");
    }
}
