//! Session edits over immutable import data. Movement and resizing belong to
//! an object, while each of its material batches can have a different finish.
use crate::model::{ObjectId, Wall};
use crate::swatch::Swatch;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Placement {
    /// Counterclockwise degrees viewed from above, relative to the import.
    #[serde(default)]
    pub yaw: f64,
    /// World-space offset in metres, Y up.
    pub offset: [f64; 3],
    /// Local XYZ multipliers. Furniture uses depth, height and width.
    pub scale: [f64; 3],
}
impl Default for Placement {
    fn default() -> Self {
        Self {
            yaw: 0.,
            offset: [0.; 3],
            scale: [1.; 3],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Finish {
    /// Existing type 57 material selected for this symbol surface only.
    #[serde(default)]
    pub plan_material: Option<usize>,
    pub texture: Option<usize>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub solid_colour: bool,
    pub tint: [u8; 3],
    pub roughness: Option<f32>,
}
impl Finish {
    pub fn uses_solid_colour(self) -> bool {
        self.solid_colour && self.texture.is_none() && self.plan_material.is_none()
    }
}
impl Default for Finish {
    fn default() -> Self {
        Self {
            plan_material: None,
            texture: None,
            solid_colour: false,
            tint: [255; 3],
            roughness: None,
        }
    }
}
#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct Properties {
    pub placement: Placement,
    pub finish: Finish,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub object: ObjectId,
    pub part: usize,
}

use crate::interior::{Light, LightSettings};

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum LightEdit {
    // Older designs store only the output.
    Output(f32),
    Settings(LightSettings),
}
impl LightEdit {
    pub(crate) fn resolve(self, source: &Light) -> LightSettings {
        match self {
            Self::Output(lumens) => LightSettings {
                lumens,
                ..source.settings()
            },
            Self::Settings(value) => value,
        }
    }
}
#[derive(Clone)]
enum Change {
    Presence(Target, bool),
    Object(Box<ObjectChange>),
    Light {
        field: usize,
        before: Option<LightEdit>,
        after: Option<LightEdit>,
    },
}
impl Change {
    fn target(&self) -> Option<Target> {
        match self {
            Self::Object(c) => Some(c.target),
            Self::Presence(t, _) => Some(*t),
            Self::Light { .. } => None,
        }
    }
}
#[derive(Clone)]
struct ObjectChange {
    target: Target,
    before: Properties,
    after: Properties,
    // Only the texture changes on other uses of an explicitly shared asset.
    shared: Vec<(usize, Option<usize>)>,
}

#[derive(Default, Serialize, Deserialize)]
pub struct SavedEdits {
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub(crate) removed: BTreeSet<ObjectId>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    lights: BTreeMap<usize, LightEdit>,
    locked: bool,
    furniture: BTreeSet<ObjectId>,
    swatches: Vec<Swatch>,
    placements: Vec<(ObjectId, Placement)>,
    finishes: BTreeMap<usize, Finish>,
}

#[derive(Default, Clone)]
pub struct History {
    absent: BTreeSet<ObjectId>,
    pub(crate) lights: BTreeMap<usize, LightEdit>,
    placements: BTreeMap<ObjectId, Placement>,
    finishes: BTreeMap<usize, Finish>,
    locked: bool,
    furniture: BTreeSet<ObjectId>,
    swatches: Vec<Swatch>,
    // One stack entry is one user action, even across floors.
    undo: Vec<Vec<Change>>,
    redo: Vec<Vec<Change>>,
    revision: u64,
}
impl History {
    pub fn interior() -> Self {
        Self {
            locked: true,
            ..Self::default()
        }
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn locked(&self) -> bool {
        self.locked
    }
    pub fn lock(&mut self, value: bool) {
        if self.locked != value {
            self.locked = value;
            self.revision += 1;
        }
    }
    pub fn present(&self, id: ObjectId) -> bool {
        !self.absent.contains(&id)
    }
    pub fn record_insertion(&mut self, t: Target) {
        self.record_turned_insertion(t, 0);
    }

    /// Place and orient the piece in one history step. The saved design
    /// uses the same yaw field as a later turn in the inspector.
    pub fn record_turned_insertion(&mut self, t: Target, quarter_turns: u8) {
        if !matches!(t.object, ObjectId::Imported { .. }) {
            return;
        }
        let mut changes = vec![Change::Presence(t, true)];
        if !quarter_turns.is_multiple_of(4) {
            let before = self.get(t);
            let mut after = before;
            after.placement.yaw = f64::from(quarter_turns % 4) * 90.;
            changes.push(Change::Object(Box::new(ObjectChange {
                target: t,
                before,
                after,
                shared: Vec::new(),
            })));
        }
        self.record(changes);
    }
    pub fn remove_item(&mut self, t: Target) -> bool {
        if !self.furniture(t.object) || !self.present(t.object) {
            return false;
        }
        self.presence(t, false);
        true
    }
    pub(crate) fn removed_source_items(&self) -> impl Iterator<Item = ObjectId> + '_ {
        self.absent
            .iter()
            .copied()
            .filter(|id| !matches!(id, ObjectId::Imported { .. }))
    }
    fn presence(&mut self, t: Target, show: bool) {
        self.record(vec![Change::Presence(t, show)]);
    }
    pub fn furniture(&self, id: ObjectId) -> bool {
        matches!(id, ObjectId::Symbol { .. } | ObjectId::Imported { .. })
            || self.furniture.contains(&id)
    }
    pub fn mark_furniture(&mut self, id: ObjectId, enabled: bool) {
        if !self.locked && matches!(id, ObjectId::Part(_)) && self.furniture(id) != enabled {
            if enabled {
                self.furniture.insert(id);
            } else {
                self.furniture.remove(&id);
            }
            self.revision += 1;
        }
    }
    pub fn fixed(&self, id: ObjectId) -> bool {
        self.locked && !self.furniture(id)
    }
    pub fn swatches(&self) -> &[Swatch] {
        &self.swatches
    }
    pub fn add_swatch(&mut self, swatch: Swatch) -> anyhow::Result<usize> {
        if let Some(i) = self.swatches.iter().position(|s| s.data == swatch.data) {
            return Ok(i);
        }
        anyhow::ensure!(
            self.swatches.len() < 64
                && self.swatches.iter().map(|s| s.data.len()).sum::<usize>() + swatch.data.len()
                    <= 32 * 1024 * 1024,
            "Design image limit reached (64 files or 32 MiB encoded)"
        );
        let i = self.swatches.len();
        self.swatches.push(swatch);
        Ok(i)
    }
    pub fn finish(&self, i: usize) -> Finish {
        self.finishes.get(&i).copied().unwrap_or_default()
    }
    pub fn movements(&self) -> impl Iterator<Item = (ObjectId, Placement)> + '_ {
        self.placements
            .iter()
            .filter(|(id, p)| self.present(**id) && **p != Placement::default())
            .map(|(&id, &p)| (id, p))
    }
    pub fn placement(&self, id: ObjectId) -> Placement {
        self.placements.get(&id).copied().unwrap_or_default()
    }
    pub fn get(&self, t: Target) -> Properties {
        Properties {
            placement: self.placement(t.object),
            finish: self.finishes.get(&t.part).copied().unwrap_or_default(),
        }
    }
    pub fn light_settings(&self, source: &Light) -> LightSettings {
        self.lights
            .get(&source.field)
            .map_or_else(|| source.settings(), |edit| edit.resolve(source))
    }
    pub fn lumens(&self, source: &Light) -> f32 {
        self.light_settings(source).lumens
    }
    pub fn set_lumens(&mut self, source: &Light, lumens: f32) -> bool {
        self.set_light(
            source,
            LightSettings {
                lumens,
                ..self.light_settings(source)
            },
        )
    }
    pub fn set_light(&mut self, source: &Light, value: LightSettings) -> bool {
        self.set_lights([source], value)
    }
    pub fn set_lights<'a>(
        &mut self,
        sources: impl IntoIterator<Item = &'a Light>,
        value: LightSettings,
    ) -> bool {
        let mut changes = Vec::new();
        let mut seen = BTreeSet::new();
        for source in sources {
            let field = source.field;
            if !source.accepts(value) || !seen.insert(field) {
                return false;
            }
            if self.light_settings(source) != value {
                changes.push(Change::Light {
                    field,
                    before: self.lights.get(&field).copied(),
                    after: (source.settings() != value).then_some(
                        if source.settings().beam == value.beam {
                            LightEdit::Output(value.lumens)
                        } else {
                            LightEdit::Settings(value)
                        },
                    ),
                });
            }
        }
        self.record(changes)
    }
    pub fn apply(&mut self, t: Target, after: Properties) -> bool {
        self.apply_shared(t, after, &[])
    }
    pub fn apply_shared(&mut self, t: Target, after: Properties, others: &[usize]) -> bool {
        self.apply_objects(&[(t, after)], others)
    }
    /// Apply one corresponding surface per instance. Reject the whole action
    /// before writing anything if a member is missing, locked or invalid.
    pub fn apply_instances(&mut self, edits: &[(Target, Properties)]) -> bool {
        let mut objects = BTreeSet::new();
        edits.iter().all(|(t, _)| objects.insert(t.object)) && self.apply_objects(edits, &[])
    }
    /// Apply a single finish to independent faces, possibly on the same
    /// wall. Preserve every placement, including locked structural elements.
    pub fn apply_finish(&mut self, faces: &[Target], finish: Finish) -> bool {
        let edits: Vec<_> = faces
            .iter()
            .map(|&t| {
                (
                    t,
                    Properties {
                        placement: self.placement(t.object),
                        finish,
                    },
                )
            })
            .collect();
        self.apply_objects(&edits, &[])
    }
    fn apply_objects(&mut self, edits: &[(Target, Properties)], others: &[usize]) -> bool {
        let mut changes = Vec::with_capacity(edits.len());
        let mut parts = BTreeSet::new();
        for &(t, after) in edits {
            let before = self.get(t);
            if !self.present(t.object)
                || !parts.insert(t.part)
                || !valid(after)
                || !valid_object(t.object, after.placement)
                || after
                    .finish
                    .texture
                    .is_some_and(|i| i >= self.swatches.len())
            {
                return false;
            }
            if after.finish.texture.is_some()
                && others
                    .iter()
                    .any(|&i| i != t.part && self.finish(i).plan_material.is_some())
            {
                return false;
            }
            let shared: Vec<_> = others
                .iter()
                .filter(|&&i| i != t.part && self.finish(i).texture != after.finish.texture)
                .map(|&i| (i, self.finish(i).texture))
                .collect();
            if before != after || !shared.is_empty() {
                changes.push(Change::Object(Box::new(ObjectChange {
                    target: t,
                    before,
                    after,
                    shared,
                })));
            }
        }
        self.record(changes)
    }
    /// Stage an editor operation on a private copy. Every ordinary structural,
    /// material and light guard still runs. Publish only the successful copy.
    pub fn grouped(
        &self,
        edit: impl FnOnce(&mut Self) -> anyhow::Result<()>,
    ) -> anyhow::Result<Self> {
        let mut candidate = self.clone();
        let start = candidate.undo.len();
        edit(&mut candidate)?;
        anyhow::ensure!(candidate.undo.len() > start, "No applicable changes");
        let group = candidate
            .undo
            .split_off(start)
            .into_iter()
            .flatten()
            .collect();
        candidate.undo.push(group);
        candidate.revision = self.revision + 1;
        Ok(candidate)
    }
    fn record(&mut self, changes: Vec<Change>) -> bool {
        if changes.is_empty() || !changes.iter().all(|c| self.allowed(c)) {
            return false;
        }
        self.set(&changes, true);
        self.undo.push(changes);
        self.redo.clear();
        true
    }
    fn allowed(&self, c: &Change) -> bool {
        match c {
            Change::Object(c) => {
                c.before.placement == c.after.placement || !self.fixed(c.target.object)
            }
            Change::Light { .. } => true,
            Change::Presence(t, _) => self.furniture(t.object),
        }
    }
    fn set(&mut self, changes: &[Change], forward: bool) {
        // A group may set a transform and then recolour multiple parts
        // on the same object. Undo in reverse dependency order.
        if forward {
            for c in changes {
                self.write_change(c, true);
            }
        } else {
            for c in changes.iter().rev() {
                self.write_change(c, false);
            }
        }
        self.revision += 1;
    }
    fn write_change(&mut self, c: &Change, forward: bool) {
        let c = match c {
            Change::Object(c) => c,
            &Change::Presence(t, show) => {
                if forward == show {
                    self.absent.remove(&t.object);
                } else {
                    self.absent.insert(t.object);
                }
                return;
            }
            &Change::Light {
                field,
                before,
                after,
            } => {
                if let Some(value) = if forward { after } else { before } {
                    self.lights.insert(field, value);
                } else {
                    self.lights.remove(&field);
                }
                return;
            }
        };
        let v = if forward { c.after } else { c.before };
        self.placements.insert(c.target.object, v.placement);
        self.finishes.insert(c.target.part, v.finish);
        for &(part, old) in &c.shared {
            self.finishes.entry(part).or_default().texture =
                if forward { v.finish.texture } else { old };
        }
    }
    pub fn can_undo(&self) -> bool {
        self.undo
            .last()
            .is_some_and(|changes| changes.iter().all(|c| self.allowed(c)))
    }
    pub fn can_redo(&self) -> bool {
        self.redo
            .last()
            .is_some_and(|changes| changes.iter().all(|c| self.allowed(c)))
    }
    /// Light edits have no mesh target. Use can_undo to check availability.
    pub fn undo(&mut self) -> Option<Target> {
        if !self.can_undo() {
            return None;
        }
        let c = self.undo.pop()?;
        let target = c.first().and_then(Change::target);
        self.set(&c, false);
        self.redo.push(c);
        target
    }
    pub fn redo(&mut self) -> Option<Target> {
        if !self.can_redo() {
            return None;
        }
        let c = self.redo.pop()?;
        let target = c.first().and_then(Change::target);
        self.set(&c, true);
        self.undo.push(c);
        target
    }
    /// A background export needs applied changes, independent of the undo stack.
    pub fn for_export(&self) -> Self {
        Self {
            absent: self.absent.clone(),
            lights: self.lights.clone(),
            placements: self.placements.clone(),
            finishes: self.finishes.clone(),
            swatches: self.swatches.clone(),
            ..Self::interior()
        }
    }
    pub fn snapshot(&self) -> SavedEdits {
        self.snapshot_mapped(usize::MAX, &BTreeMap::new(), &BTreeMap::new())
    }
    pub(crate) fn snapshot_mapped(
        &self,
        base: usize,
        ids: &BTreeMap<ObjectId, ObjectId>,
        parts: &BTreeMap<usize, usize>,
    ) -> SavedEdits {
        // Embed only images that are still applied, never discarded drafts or undo history.
        let mut swatches = Vec::new();
        let mut remap = BTreeMap::new();
        let mut finishes = BTreeMap::new();
        for (&part, &original) in &self.finishes {
            let part = if part < base {
                part
            } else if let Some(&i) = parts.get(&part) {
                i
            } else {
                continue;
            };
            let mut finish = original;
            if finish == Finish::default() {
                continue;
            }
            if let Some(i) = finish.texture {
                finish.texture = Some(*remap.entry(i).or_insert_with(|| {
                    swatches.push(self.swatches[i].clone());
                    swatches.len() - 1
                }));
            }
            finishes.insert(part, finish);
        }
        SavedEdits {
            removed: self.removed_source_items().collect(),
            lights: self.lights.clone(),
            locked: self.locked,
            furniture: self.furniture.clone(),
            swatches,
            placements: self
                .movements()
                .map(|(id, p)| (ids.get(&id).copied().unwrap_or(id), p))
                .collect(),
            finishes,
        }
    }
    pub fn restore(data: SavedEdits, base: &[ObjectId], floors: &[usize]) -> anyhow::Result<Self> {
        use anyhow::ensure;
        let ids: BTreeSet<_> = base.iter().copied().collect();
        ensure!(
            data.swatches.len() <= 64
                && data.swatches.iter().map(|s| s.data.len()).sum::<usize>() <= 32 * 1024 * 1024,
            "Design image limit exceeded"
        );
        for swatch in &data.swatches {
            swatch.decode()?;
        }
        for id in &data.furniture {
            ensure!(
                matches!(id, ObjectId::Part(_)) && ids.contains(id) && floors.is_empty(),
                "Invalid furniture designation"
            );
        }
        for id in &data.removed {
            ensure!(
                ids.contains(id)
                    && (matches!(id, ObjectId::Symbol { .. }) || data.furniture.contains(id)),
                "Invalid source furniture deletion"
            );
        }
        for (&i, &finish) in &data.finishes {
            ensure!(
                i < base.len()
                    && finish.texture.is_none_or(|n| n < data.swatches.len())
                    && valid(Properties {
                        finish,
                        ..Default::default()
                    }),
                "Invalid finish"
            );
        }
        let mut placements = BTreeMap::new();
        for (id, p) in data.placements {
            ensure!(
                ids.contains(&id)
                    && valid(Properties {
                        placement: p,
                        ..Default::default()
                    })
                    && valid_object(id, p)
                    && (floors.is_empty() || !matches!(id, ObjectId::Part(_)))
                    && placements.insert(id, p).is_none(),
                "Invalid placement"
            );
        }
        Ok(Self {
            absent: data.removed,
            lights: data.lights,
            locked: data.locked,
            placements,
            finishes: data.finishes,
            swatches: data.swatches,
            furniture: data.furniture,
            ..Default::default()
        })
    }
}
pub fn valid_object(id: ObjectId, p: Placement) -> bool {
    match id {
        ObjectId::Wall { .. } => p.yaw == 0.,
        ObjectId::Part(_) => p.yaw == 0. && p.scale == [1.; 3],
        ObjectId::Symbol { .. } | ObjectId::Imported { .. } => true,
    }
}
pub fn valid(p: Properties) -> bool {
    p.placement.yaw.abs() <= 360.
        && !(p.finish.plan_material.is_some() && p.finish.texture.is_some())
        && p.placement.offset.iter().all(|v| v.abs() <= 10000.)
        && p.placement.scale.iter().all(|v| (0.01..=100.).contains(v))
        && p.finish.roughness.is_none_or(|v| (0.0..=1.).contains(&v))
}
impl Wall {
    /// Local X follows the wall. The pivot stays at its start on the lowest profile.
    pub fn frame(&self) -> ([f64; 3], f64, [f64; 3]) {
        let (low, high) = self
            .profiles
            .iter()
            .flat_map(|p| p.heights)
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), z| {
                (lo.min(z), hi.max(z))
            });
        let metres = |v: f64| v * 0.0254;
        (
            [self.origin[0], low, -self.origin[1]].map(metres),
            self.direction[1].atan2(self.direction[0]),
            [self.length, high - low, self.depth].map(metres),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn batch_validates_all_members_and_traverses_history_as_one_action() {
        let mut h = History::interior();
        let a = Target {
            object: ObjectId::Symbol { floor: 1, index: 0 },
            part: 0,
        };
        let b = Target {
            object: ObjectId::Symbol { floor: 3, index: 0 },
            part: 1,
        };
        let wall = Target {
            object: ObjectId::Wall { floor: 1, index: 0 },
            part: 2,
        };
        let mut edit = Properties::default();
        edit.placement.scale[0] = 1.25;
        edit.finish.tint = [1, 2, 3];
        let mut invalid = edit;
        invalid.finish.texture = Some(99);
        for other in [(wall, edit), (b, invalid), (a, edit)] {
            assert!(!h.apply_instances(&[(a, edit), other]));
            assert_eq!(h.revision(), 0);
            assert_eq!(h.get(a), Properties::default());
            assert!(!h.can_undo());
        }
        assert!(h.apply_instances(&[(a, edit), (b, edit)]));
        assert_eq!(h.revision(), 1);
        assert_eq!([h.get(a), h.get(b)], [edit; 2]);
        assert_eq!(h.undo(), Some(a));
        assert_eq!([h.get(a), h.get(b)], [Properties::default(); 2]);
        assert!(!h.can_undo());
        assert_eq!(h.redo(), Some(a));
        assert_eq!([h.get(a), h.get(b)], [edit; 2]);
        assert!(!h.can_redo());
    }

    #[test]
    fn one_finish_can_span_wall_sections_and_undo_together() {
        let mut h = History::interior();
        let wall = |index, part| Target {
            object: ObjectId::Wall { floor: 1, index },
            part,
        };
        let faces = [wall(1, 0), wall(1, 1), wall(3, 2)];
        let finish = Finish {
            tint: [70, 112, 100],
            ..Default::default()
        };
        assert!(h.apply_finish(&faces, finish));
        for t in faces {
            assert_eq!(h.finish(t.part), finish);
        }
        assert_eq!(h.finish(3), Finish::default());
        h.undo();
        assert!(!h.can_undo());
        for t in faces {
            assert_eq!(h.finish(t.part), Finish::default());
        }
    }

    #[test]
    fn deletion_is_per_source_instance_and_cannot_remove_structure() {
        let mut h = History::interior();
        let wall = ObjectId::Wall { floor: 1, index: 0 };
        let chair = ObjectId::Symbol { floor: 1, index: 0 };
        let other = ObjectId::Symbol { floor: 1, index: 1 };
        let target = Target {
            object: chair,
            part: 2,
        };
        assert!(!h.remove_item(Target {
            object: wall,
            part: 0
        }));
        assert!(h.remove_item(target));
        assert!(!h.remove_item(target));
        assert!(h.present(other) && !h.present(chair));
        assert_eq!(h.undo(), Some(target));
        assert!(h.present(chair));
        assert_eq!(h.redo(), Some(target));
        let ids = [wall, chair, chair, other];
        let reopened = History::restore(h.snapshot(), &ids, &[1]).unwrap();
        assert!(!reopened.present(chair) && reopened.present(other));
        let mut invalid = h.snapshot();
        invalid.removed.insert(wall);
        assert!(History::restore(invalid, &ids, &[1]).is_err());
    }

    #[test]
    fn grouped_movement_independent_finishes_and_branching_history() {
        let mut h = History::default();
        let wall = Target {
            object: ObjectId::Wall { floor: 1, index: 2 },
            part: 0,
        };
        let frame = Target { part: 1, ..wall };
        let other = Target {
            object: ObjectId::Part(2),
            part: 2,
        };
        let mut p = h.get(wall);
        p.placement.offset[2] = 2.;
        p.placement.scale[0] = 1.5;
        p.finish.tint = [230, 170, 150];
        assert!(h.apply(wall, p));
        assert_eq!(h.get(frame).placement, p.placement);
        assert_eq!(h.get(frame).finish, Finish::default());
        assert_eq!(h.get(other), Properties::default());
        let mut f = h.get(frame);
        f.finish.roughness = Some(0.2);
        assert!(h.apply(frame, f));
        assert_eq!(h.undo(), Some(frame));
        assert_eq!(h.undo(), Some(wall));
        assert_eq!(h.get(frame), Properties::default());
        assert_eq!(h.redo(), Some(wall));
        assert_eq!(h.get(wall), p);
        assert!(!h.apply(wall, p));
        assert!(h.can_redo());
        p.placement.scale[0] = f64::NAN;
        assert!(!h.apply(wall, p));
        assert!(h.apply(wall, Properties::default()));
        assert!(!h.can_redo());
        assert_eq!(h.undo(), Some(wall));
        assert_eq!(h.redo(), Some(wall));
        assert_eq!(h.get(wall), Properties::default());
    }

    #[test]
    fn lock_allows_finishes_and_furniture_but_stops_structural_history() {
        let mut h = History::interior();
        let wall = Target {
            object: ObjectId::Wall { floor: 1, index: 0 },
            part: 0,
        };
        let door = Target { part: 1, ..wall };
        let chair = Target {
            object: ObjectId::Symbol { floor: 1, index: 1 },
            part: 2,
        };
        let mut p = Properties::default();
        p.placement.offset[0] = 0.5;
        assert!(!h.apply(door, p));
        assert!(h.apply(chair, p));
        let mut resize = p;
        resize.placement.scale[0] = 1.25;
        assert!(!h.apply(wall, resize));
        let mut paint = h.get(door);
        paint.finish.tint = [155, 190, 144];
        assert!(h.apply(door, paint));
        assert_eq!(h.get(wall), Properties::default());
        h.lock(false);
        assert!(h.apply(wall, resize));
        h.lock(true);
        assert_eq!(h.undo(), None);
        h.lock(false);
        assert_eq!(h.undo(), Some(wall));
        h.lock(true);
        assert_eq!(h.redo(), None);
        assert_eq!(h.undo(), Some(door));
        assert_eq!(h.undo(), Some(chair));
    }

    #[test]
    fn older_design_fields_default_and_invalid_transforms_are_rejected() {
        let placement: Placement =
            serde_json::from_str(r#"{"offset":[0,0,0],"scale":[1,1,1]}"#).unwrap();
        let finish: Finish =
            serde_json::from_str(r#"{"texture":null,"tint":[255,255,255],"roughness":null}"#)
                .unwrap();
        assert_eq!(Properties { placement, finish }, Properties::default());
        let mut h = History::default();
        let mut p = Properties::default();
        p.placement.yaw = 45.;
        for object in [ObjectId::Wall { floor: 1, index: 0 }, ObjectId::Part(3)] {
            assert!(!h.apply(Target { object, part: 0 }, p));
        }
        p.placement.yaw = f64::NAN;
        assert!(!h.apply(
            Target {
                object: ObjectId::Symbol { floor: 1, index: 0 },
                part: 0
            },
            p
        ));
    }
}
