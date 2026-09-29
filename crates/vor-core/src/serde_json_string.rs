//! Helpers to store a `serde_json::Value` as a JSON-encoded string.
//!
//! Azgaar's `.map` slots often contain opaque subsystems (diplomacy, military,
//! fonts) that Voronia keeps lossless as `serde_json::Value` until Phase 7.
//! The `.vorn` format stores them as a single JSON string field to preserve
//! round-tripping without inflating the schema (see `World::fonts`,
//! `State::diplomacy`).

use serde::de::Error as DeError;
use serde::ser::Error as SerError;
use serde::{Deserialize, Deserializer, Serializer};
use serde_json::Value;

/// Serializes a `serde_json::Value` as a JSON string.
///
/// # Errors
/// Returns `S::Error` if the value cannot be serialized to JSON.
pub fn serialize<S>(value: &Value, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    let s = serde_json::to_string(value).map_err(S::Error::custom)?;
    serializer.serialize_str(&s)
}

/// Deserializes a `serde_json::Value` from a JSON string.
///
/// # Errors
/// Returns `D::Error` if the string is not valid JSON.
pub fn deserialize<'de, D>(deserializer: D) -> Result<Value, D::Error>
where
    D: Deserializer<'de>,
{
    let s = String::deserialize(deserializer)?;
    serde_json::from_str(&s).map_err(D::Error::custom)
}
