//! Camera visibility for roof planes and solids. Keep unknown layers visible.
//! Modern documents store named layer sets as a count followed by ID/name/style entries.
use super::*;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Layers(HashMap<usize, bool>);

impl Layers {
    fn parse(mut data: Data, revision: Revision) -> Option<Self> {
        let count = u(data, 0);
        if !(1..=4096).contains(&count) {
            return None;
        }
        data = data.get(4..)?;
        let mut layers = HashMap::new();
        let scales = [1f64.to_le_bytes(), 0.5f64.to_le_bytes()].concat();
        for _ in 0..count {
            let id = u(data, 0);
            let len = u(data, 4);
            if !(1..=1024).contains(&len)
                || data.get(8 + len) != Some(&0)
                || data[8..8 + len].contains(&0)
            {
                return None;
            }
            let style = data.get(8 + len..)?;
            let offset = match style.get(9)? {
                0 => 10,
                1 => 26, // optional line-style identifier
                _ => return None,
            };
            let end = match revision {
                Revision::Legacy => return None,
                Revision::X17 => style.get(offset..)?,
                // The X18 extension may itself contain scale-like values.
                // Check the trailing pair only at the measured field boundary.
                Revision::X18 => style.get(offset + 171..)?.strip_prefix(scales.as_slice())?,
            };
            let &[visible, flags, ..] = end else {
                return None;
            };
            if visible > 3 || flags > 3 || layers.insert(id, visible & 1 != 0).is_some() {
                return None;
            }
            data = &end[2..];
        }
        Some(Self(layers))
    }

    pub fn camera(plan: Data, revision: Revision) -> Self {
        if revision == Revision::Legacy {
            return Self::default();
        }
        // A project can have several saved camera sets. Prefer the shortest
        // general camera title over more specialized variants, e.g. framing.
        let mut best = None;
        let mut shortest = 129;
        for pos in memmem::find_iter(plan, b"amera") {
            for start in pos.saturating_sub(128).max(4)..pos {
                let len = u(plan, start - 4);
                if len >= shortest || start + len < pos + 5 || plan.get(start + len) != Some(&0) {
                    continue;
                }
                let Some(name) = string(&plan[start - 4..]) else {
                    continue;
                };
                let name = name.to_ascii_lowercase();
                if name.contains("camera")
                    && (name.contains("view") || name.contains("3d"))
                    && let Some(set) = Self::parse(&plan[start + len + 1..], revision)
                {
                    shortest = len;
                    best = Some(set);
                }
            }
        }
        best.unwrap_or_default()
    }

    // Compact camera sets can exclude unrelated site solids.
    // Only extended sets have been verified for solid layers.
    pub fn solid_visible(&self, record: Data, version: Revision) -> bool {
        version != Revision::X18 || self.visible(record)
    }

    pub fn visible(&self, record: Data) -> bool {
        record
            .get(42..46)
            .is_none_or(|id| self.0.get(&u(id, 0)) != Some(&false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_hidden_layer_does_not_remove_site_solids() {
        let layers = Layers(HashMap::from([(1234, false)]));
        let mut record = [0; 46];
        record[42..].copy_from_slice(&1234u32.to_le_bytes());
        assert!(!layers.visible(&record));
        assert!(layers.solid_visible(&record, Revision::X17));
        assert!(!layers.solid_visible(&record, Revision::X18));
    }

    #[test]
    fn compact_set_skips_optional_style_guids() {
        // A camera reference with a blank pseudo-entry can precede the
        // actual set under the same title.
        let mut plan = 9u32.to_le_bytes().to_vec();
        plan.extend(b"3D Camera\0");
        plan.extend(1u32.to_le_bytes());
        plan.extend([0; 20]);
        plan.extend(9u32.to_le_bytes());
        plan.extend(b"3D Camera\0");
        plan.extend(2u32.to_le_bytes());
        for (id, flag) in [(84u32, 1u8), (701, 0)] {
            plan.extend(id.to_le_bytes());
            plan.extend(4u32.to_le_bytes());
            plan.extend(b"Test");
            plan.extend([0; 9]);
            plan.push(flag);
            if flag == 1 {
                plan.extend([0xaa; 16]);
            }
            plan.extend([flag, 2]);
        }
        let mut roof = [0; 46];
        let layers = Layers::camera(&plan, Revision::X17);
        for (id, expected) in [(701u32, false), (84, true), (452, true)] {
            roof[42..].copy_from_slice(&id.to_le_bytes());
            assert_eq!(layers.visible(&roof), expected);
        }
        plan.pop();
        roof[42..].copy_from_slice(&701u32.to_le_bytes());
        assert!(Layers::camera(&plan, Revision::X17).visible(&roof));
    }

    #[test]
    fn visibility_uses_layer_id_and_is_conservative_on_incomplete_sets() {
        let title = "Alternate camera view";
        let mut plan = (title.len() as u32).to_le_bytes().to_vec();
        plan.extend(title.as_bytes());
        plan.push(0);
        plan.extend(2u32.to_le_bytes());
        for (id, visible, style) in [(900u32, 0, 1u8), (448, 1, 0)] {
            plan.extend(id.to_le_bytes());
            plan.extend(5u32.to_le_bytes());
            plan.extend(b"Layer");
            plan.extend([0; 9]);
            plan.push(style);
            if style == 1 {
                plan.extend([0xfe; 16]);
            }
            let mut extension = [0; 171];
            extension[60..68].copy_from_slice(&1f64.to_le_bytes());
            extension[68..76].copy_from_slice(&0.5f64.to_le_bytes());
            extension[76] = 3;
            plan.extend(extension);
            plan.extend(1f64.to_le_bytes());
            plan.extend(0.5f64.to_le_bytes());
            plan.extend([visible, 2]);
        }
        let layers = Layers::camera(&plan, Revision::X18);
        let mut solid = [0; 46];
        for (id, visible) in [(448u32, true), (109, true), (900, false)] {
            solid[42..].copy_from_slice(&id.to_le_bytes());
            assert_eq!(layers.visible(&solid), visible);
        }
        plan.pop();
        assert!(Layers::camera(&plan, Revision::X18).visible(&solid));
    }
}
