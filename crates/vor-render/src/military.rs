//! Read-only military overlay data extraction for rendering regiments on the map.
//!
//! `vor-render` never mutates `World`: this module reads `world.states[*].military`
//! and produces lightweight [`RegimentDrawItem`] records ready for projection and
//! badge rendering.

use vor_core::military::regiments_from_value;
use vor_core::World;

/// Read-only visual descriptor for a single regiment or fleet badge on the map.
#[derive(Debug, Clone, PartialEq)]
pub struct RegimentDrawItem {
    pub state_id: u16,
    pub regiment_id: u32,
    pub name: String,
    pub icon: String,
    pub total: u32,
    pub total_label: String,
    pub x: f32,
    pub y: f32,
    pub bx: f32,
    pub by: f32,
    pub is_naval: bool,
    pub angle: f32,
    pub color_rgba: [u8; 4],
    pub darker_rgba: [u8; 4],
}

/// Collects all visible regiment and fleet badges across active states.
pub fn collect_regiment_draw_items(world: &World) -> Vec<RegimentDrawItem> {
    let mut items = Vec::new();
    for state in world.states.iter().skip(1) {
        if state.id == 0 || state.removed {
            continue;
        }
        let regs = regiments_from_value(&state.military);
        if regs.is_empty() {
            continue;
        }
        let color_rgba = parse_hex_rgba(&state.color).unwrap_or([0x99, 0x99, 0x99, 0xff]);
        let darker_rgba = darken_rgba(color_rgba, 0.72);

        for reg in regs {
            let total = if reg.a > 0 { reg.a } else { reg.t };
            let is_naval = reg.is_naval();
            let total_label = format_troop_total(total, is_naval);
            let icon = if reg.icon.is_empty() {
                if is_naval {
                    "🌊".to_string()
                } else {
                    "⚔️".to_string()
                }
            } else {
                reg.icon
            };
            items.push(RegimentDrawItem {
                state_id: state.id,
                regiment_id: reg.i,
                name: reg.name,
                icon,
                total,
                total_label,
                x: reg.x,
                y: reg.y,
                bx: reg.bx,
                by: reg.by,
                is_naval,
                angle: reg.angle,
                color_rgba,
                darker_rgba,
            });
        }
    }
    items
}

/// Formats troop totals with SI suffixes matching FMG `Military.getTotal`.
pub fn format_troop_total(total: u32, is_naval: bool) -> String {
    let limit = if is_naval { 999 } else { 99_999 };
    if total <= limit {
        return total.to_string();
    }
    if total >= 1_000_000 {
        format!("{:.1}M", total as f64 / 1_000_000.0)
    } else {
        format!("{}K", (total + 500) / 1000)
    }
}

fn parse_hex_rgba(hex: &str) -> Option<[u8; 4]> {
    let s = hex.trim().strip_prefix('#')?;
    if s.len() == 6 {
        let r = u8::from_str_radix(&s[0..2], 16).ok()?;
        let g = u8::from_str_radix(&s[2..4], 16).ok()?;
        let b = u8::from_str_radix(&s[4..6], 16).ok()?;
        Some([r, g, b, 255])
    } else if s.len() == 3 {
        let r = u8::from_str_radix(&s[0..1], 16).ok()? * 17;
        let g = u8::from_str_radix(&s[1..2], 16).ok()? * 17;
        let b = u8::from_str_radix(&s[2..3], 16).ok()? * 17;
        Some([r, g, b, 255])
    } else {
        None
    }
}

fn darken_rgba(rgba: [u8; 4], factor: f32) -> [u8; 4] {
    [
        ((rgba[0] as f32) * factor).clamp(0.0, 255.0) as u8,
        ((rgba[1] as f32) * factor).clamp(0.0, 255.0) as u8,
        ((rgba[2] as f32) * factor).clamp(0.0, 255.0) as u8,
        rgba[3],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use vor_core::entities::state::State;
    use vor_core::military::{regiments_to_value, Regiment};

    #[test]
    fn collect_regiment_draw_items_reads_active_states() {
        let mut world = World::default();
        world.states.push(State::placeholder());
        let mut st = State::placeholder();
        st.id = 1;
        st.name = "Sorvik".into();
        st.color = "#4080c0".into();
        let mut u = BTreeMap::new();
        u.insert("infantry".into(), 1200);
        st.military = regiments_to_value(&[Regiment {
            i: 0,
            t: 1200,
            name: "1st Regiment".into(),
            a: 1200,
            x: 100.0,
            y: 200.0,
            bx: 100.0,
            by: 200.0,
            u,
            icon: "⚔️".into(),
            state: 1,
            ..Regiment::default()
        }]);
        world.states.push(st);

        let items = collect_regiment_draw_items(&world);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].total, 1200);
        assert_eq!(items[0].total_label, "1200");
        assert_eq!(items[0].color_rgba, [0x40, 0x80, 0xc0, 0xff]);
    }
}
