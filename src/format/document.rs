//! In-memory native plan and mapping between display parts and source fields.
use crate::{
    edit::History,
    import,
    interior::{Interior, PlanMaterial},
    load_layout,
    model::*,
};
use anyhow::{Result, ensure};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
#[derive(Default, Clone)]
pub struct Document {
    pub(crate) surface_edits: BTreeMap<usize, u16>,
    pub(crate) items: Vec<crate::library::Placed>,
    pub source: Option<PathBuf>,
    pub plan: Option<String>,
    pub(crate) source_hash: Option<blake3::Hash>,
    pub(crate) interior: Interior,
    // Display part -> (original material ID, unique plan offsets).
    pub(crate) bindings: BTreeMap<usize, (usize, Vec<usize>)>,
    pub(crate) anchors: std::collections::BTreeMap<ObjectId, usize>,
    pub(crate) member: Option<String>,
    pub(crate) assets: Vec<Option<String>>,
    pub(crate) source_ids: Vec<ObjectId>,
    pub modern: bool,
}
pub struct Opened {
    pub project: Project,
    pub bounds: AxisAlignedBoundingBox,
    pub document: Document,
}
pub fn open(path: &Path, choice: Option<&str>) -> Result<Opened> {
    let source = std::path::absolute(path)?;
    let (project, bounds) = load_layout(&source, choice, import::Layout::RoomSurfaces)?;
    let mut hash = blake3::Hasher::new();
    hash.update_reader(fs::File::open(&source)?)?;
    let mut doc = Document {
        source: Some(source),
        plan: choice.map(str::to_owned),
        source_hash: Some(hash.finalize()),
        anchors: project.anchors.clone(),
        interior: project.interior.clone(),
        member: project.member.clone(),
        modern: project.modern,
        ..Default::default()
    };
    let mut uses = BTreeMap::<usize, usize>::new();
    for &at in doc.interior.fields.values().flat_map(|v| v.keys()) {
        *uses.entry(at).or_default() += 1;
    }
    for (i, p) in project.model.geometries.iter().enumerate() {
        let CpuGeometry::Triangles(mesh) = &p.geometry else {
            continue;
        };
        if mesh.triangle_count() == 0 {
            continue;
        }
        let id = project.owners.get(&i).copied().unwrap_or(ObjectId::Part(i));
        // Never split a mixed batch or guess which duplicate slot to change.
        if doc.anchors.contains_key(&id)
            && let Some(fields) = doc.interior.fields.get(&i)
            && let Some(&first) = fields.values().next()
            && doc.interior.palette.contains_key(&first)
            && fields.iter().all(|(at, v)| *v == first && uses[at] == 1)
        {
            doc.bindings
                .insert(doc.assets.len(), (first, fields.keys().copied().collect()));
        }
        doc.source_ids.push(id);
        let asset = p
            .material_index
            .and_then(|i| project.model.materials.get(i))
            .and_then(|m| m.albedo_texture.as_ref())
            .map(|t| t.name.clone());

        doc.assets.push(asset);
    }
    Ok(Opened {
        project,
        bounds,
        document: doc,
    })
}
impl Document {
    /// Only return instance slots with unique native bindings.
    pub fn symbol_slots(&self) -> impl Iterator<Item = (crate::edit::Target, &str)> {
        self.bindings.iter().filter_map(|(&part, (_, fields))| {
            let object = self.source_ids[part];
            let name = self.interior.slot_names.get(fields.first()?)?;
            fields
                .iter()
                .all(|f| self.interior.slot_names.get(f) == Some(name))
                .then_some((crate::edit::Target { object, part }, name.as_str()))
        })
    }

    pub fn room_layer(
        &self,
        floor: usize,
        center: [f32; 2],
        ceiling: bool,
    ) -> Option<(usize, u16)> {
        let mut fields =
            self.interior
                .exposed
                .iter()
                .filter_map(|(&at, &(level, pos, lid, id))| {
                    ((level, pos, lid) == (floor, center, ceiling)).then_some((at, id))
                });
        let first = fields.next()?;
        (fields.next().is_none() && self.palette().contains_key(&(first.1 as usize)))
            .then_some(first)
    }

    pub fn set_layer(&mut self, at: usize, id: usize) -> Result<()> {
        ensure!(
            self.interior.exposed.contains_key(&at)
                && self.palette().contains_key(&id)
                && id < 0x8000,
            "Invalid room material"
        );
        self.surface_edits.insert(at, id as u16);
        Ok(())
    }

    pub fn lights(&self) -> &[crate::interior::Light] {
        &self.interior.lights
    }
    pub fn electrical(&self) -> &[crate::interior::Electrical] {
        &self.interior.electrical
    }
    /// Imported 3D symbol name, independent of the displayed plan label.
    pub fn symbol_name(&self, id: ObjectId) -> Option<&str> {
        self.interior
            .names
            .get(&id)
            .map(String::as_str)
            .or_else(|| self.item_name(id))
    }
    /// Source model shared by copies in this document. Unidentified batches
    /// must remain separate even if their displayed names are identical.
    pub fn library_definition(&self, id: ObjectId) -> Option<blake3::Hash> {
        self.interior.definitions.get(&id).copied()
    }
    pub fn symbol_frame(&self, id: ObjectId) -> Option<([f64; 3], f64, [f64; 3])> {
        self.interior
            .frames
            .get(&id)
            .map(|f| f.local())
            .or_else(|| self.item_frame(id))
    }
    pub fn original_material(&self, part: usize) -> Option<usize> {
        Some(self.bindings.get(&part)?.0)
    }
    pub fn palette(&self) -> &BTreeMap<usize, PlanMaterial> {
        &self.interior.palette
    }
    pub fn accepts_material(&self, part: usize, id: usize) -> bool {
        let Some(old) = self.original_material(part) else {
            return false;
        };
        self.palette().get(&id).is_some_and(|m| {
            id != old
                && (m.tile.is_none()
                    || (self.palette()[&old].tile.is_some() && self.asset(part).is_some()))
        })
    }
    pub(crate) fn check_bindings(&self, h: &History) -> Result<()> {
        for (&field, &edit) in &h.lights {
            let mut sources = self.lights().iter().filter(|s| s.field == field);
            ensure!(
                sources.next().is_some_and(|s| s.accepts(edit.resolve(s)))
                    && sources.next().is_none(),
                "Unknown or invalid fixture light"
            );
        }
        for (id, p) in h.movements() {
            if matches!(id, ObjectId::Symbol { .. }) && (p.yaw != 0. || p.scale != [1.; 3]) {
                ensure!(self.anchors.contains_key(&id), "Unknown symbol transform");
            }
        }
        let end = self.assets.len() + self.items.iter().map(|item| item.parts).sum::<usize>();
        for i in 0..end {
            if let Some(id) = h.finish(i).plan_material {
                ensure!(
                    self.accepts_material(i, id),
                    "Unavailable material on surface {}",
                    i + 1
                );
            }
        }
        Ok(())
    }
    pub fn asset(&self, part: usize) -> Option<&str> {
        self.assets.get(part)?.as_deref().filter(|s| !s.is_empty())
    }
    pub fn selected_plan(&self) -> Option<&str> {
        self.member.as_deref().or(self.plan.as_deref())
    }
    pub fn source_digest(&self) -> String {
        self.source_hash
            .map(|h| h.to_hex().to_string())
            .unwrap_or_default()
    }
}
