//! Experimental, copy-only export for observed X17/X18 symbol placements.
//! All variable-size edits are applied after the source-relative field writes.
use crate::{
    document::Document,
    edit::{Finish, History},
    import,
    interior::Frame,
    model::ObjectId,
    plan::furniture::{self, Relocation},
};
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::BTreeMap,
    fs,
    io::{Cursor, Seek, Write},
    path::{Path, PathBuf},
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

/// Every proposed write and its original value, checked before touching the copy.
#[derive(Default)]
struct Changes<'a> {
    additions: Vec<furniture::Addition<'a>>,
    deletions: BTreeMap<usize, Frame>,
    lights: BTreeMap<usize, (f32, f32)>,
    frames: BTreeMap<ObjectId, Frame>,
    layers: BTreeMap<usize, u16>,
    references: BTreeMap<usize, (usize, usize)>,
    swaps: BTreeMap<&'a str, usize>,
}
impl Changes<'_> {
    fn light(
        &mut self,
        source: &crate::interior::Light,
        value: crate::interior::LightSettings,
    ) -> Result<()> {
        ensure!(source.accepts(value), "Invalid light settings");
        let mut add = |at, old: f32, new: f32| -> Result<()> {
            if old != new {
                ensure!(
                    self.lights.insert(at, (old, new)).is_none(),
                    "Overlapping light fields"
                );
            }
            Ok(())
        };
        add(source.field, source.lumens, value.lumens)?;
        if let Some([angle, rate]) = value.beam {
            let [x, y] = source.beam_fields().context("Missing spot fields")?;
            add(x, source.cone.unwrap(), angle * 0.5)?;
            add(y, source.drop_off.unwrap(), rate)?;
        }
        Ok(())
    }
    fn modifies_plan(&self) -> bool {
        !self.additions.is_empty()
            || !self.deletions.is_empty()
            || !self.frames.is_empty()
            || !self.layers.is_empty()
            || !self.references.is_empty()
            || !self.lights.is_empty()
    }
    fn patch(&self, doc: &Document, bytes: &mut [u8]) -> Result<()> {
        for (&object, &frame) in &self.frames {
            let at = doc.anchors[&object];
            let data = bytes
                .get_mut(at..at + 76)
                .context("Invalid placement offset")?;
            ensure!(
                Frame::read(data) == doc.interior.frames[&object],
                "Placement changed in source"
            );
            frame.write(data)?;
            furniture::update_outline(bytes, at, doc.interior.frames[&object], frame)?;
        }
        for (&at, &(old, new)) in &self.lights {
            let data = bytes.get_mut(at..at + 4).context("Invalid light field")?;
            ensure!(data == old.to_le_bytes(), "Light output changed in source");
            data.copy_from_slice(&new.to_le_bytes());
        }
        for (&at, &new) in &self.layers {
            let field = bytes.get_mut(at..at + 2).context("Invalid room layer")?;
            ensure!(
                field == doc.interior.exposed[&at].3.to_le_bytes(),
                "Room layer changed in source"
            );
            field.copy_from_slice(&new.to_le_bytes());
        }
        for (&at, &(old, new)) in &self.references {
            let field = bytes
                .get_mut(at..at + 4)
                .context("Invalid material field")?;
            ensure!(
                u32::from_le_bytes(field[..].try_into()?) as usize == old,
                "Material changed in source"
            );
            field.copy_from_slice(&u32::try_from(new)?.to_le_bytes());
        }
        Ok(())
    }
    fn write_plan(
        &self,
        doc: &Document,
        bytes: &mut Vec<u8>,
        bundle: Option<furniture::Bundle<'_>>,
    ) -> Result<Relocation> {
        self.patch(doc, bytes)?;
        furniture::rewrite(bytes, &self.deletions, &self.additions, bundle)
    }
    fn verify(
        &self,
        doc: &Document,
        check: &crate::model::Project,
        offsets: &Relocation,
    ) -> Result<()> {
        // Symbol indices are assigned in traversal order. Removing an instance
        // can renumber every following instance on its floor.
        let mut actual = check
            .anchors
            .iter()
            .map(|(&id, &at)| (at, id))
            .collect::<BTreeMap<_, _>>();
        ensure!(
            actual.len() == check.anchors.len(),
            "Duplicate exported placements"
        );
        for (&id, &old) in &doc.anchors {
            if self.deletions.contains_key(&old) {
                ensure!(offsets.at(old).is_none(), "Deleted placement was retained");
                continue;
            }
            let at = offsets.at(old).context("Unexpected placement removal")?;
            let new = actual
                .remove(&at)
                .context("Missing placement in exported plan")?;
            ensure!(
                matches!((id,new),(ObjectId::Symbol{floor:a,..},ObjectId::Symbol{floor:b,..}) if a==b)
                    && check.interior.frames.get(&new)
                        == self
                            .frames
                            .get(&id)
                            .or_else(|| doc.interior.frames.get(&id))
                    && check.interior.names.get(&new) == doc.interior.names.get(&id),
                "Unexpected object, floor, facing or size after export"
            );
        }
        ensure!(
            offsets.added.len() == self.additions.len(),
            "Missing furniture additions"
        );
        for added in &offsets.added {
            let id = actual
                .remove(&added.at)
                .context("Missing added placement")?;
            let expected = &self.additions[added.index];
            ensure!(
                matches!(id, ObjectId::Symbol { floor, .. } if floor == expected.floor)
                    && check.interior.frames.get(&id) == Some(&expected.frame)
                    && check.interior.names.get(&id).map(String::as_str) == Some(expected.name),
                "Added furniture changed on read-back"
            );
            let triangles: usize = check
                .owners
                .iter()
                .filter(|(_, owner)| **owner == id)
                .filter_map(|(&i, _)| match &check.model.geometries.get(i)?.geometry {
                    crate::model::CpuGeometry::Triangles(m) => Some(m.triangle_count()),
                    _ => None,
                })
                .sum();
            ensure!(
                triangles == added.triangles,
                "Incomplete mesh for {}",
                expected.name
            );
        }
        ensure!(actual.is_empty(), "Unexpected new symbol after export");
        let mut lights = doc.interior.lights.clone();
        for source in &mut lights {
            if let Some([angle, rate]) = source.beam_fields() {
                if let Some(&(_, v)) = self.lights.get(&angle) {
                    source.cone = Some(v);
                }
                if let Some(&(_, v)) = self.lights.get(&rate) {
                    source.drop_off = Some(v);
                }
            }
            if let Some(&(_, new)) = self.lights.get(&source.field) {
                source.lumens = new;
            }
            source.field = offsets
                .at(source.field)
                .context("Missing fixture after export")?;
        }
        ensure!(
            check.interior.lights.len() == lights.len(),
            "Fixture source count changed from {} to {} after export",
            lights.len(),
            check.interior.lights.len()
        );
        for (expected, actual) in lights.iter().zip(&check.interior.lights) {
            ensure!(
                expected == actual,
                "Fixture {} on floor {} changed unexpectedly after export",
                expected.fixture,
                expected.floor
            );
        }
        if !self.layers.is_empty() {
            ensure!(
                doc.interior.exposed.len() == check.interior.exposed.len(),
                "Room layer count changed"
            );
            for (&at, &(floor, center, lid, old)) in &doc.interior.exposed {
                let new = self.layers.get(&at).copied().unwrap_or(old);
                let moved = offsets.at(at).context("Missing room layer")?;
                ensure!(
                    check.interior.exposed.get(&moved) == Some(&(floor, center, lid, new)),
                    "Unexpected room material after export"
                );
            }
        }
        // Regrouping the visible batches is legitimate after a material change.
        // Compare by offsets in the original plan rather than transient mesh indices.
        let flatten = |i: &crate::interior::Interior| {
            i.fields
                .values()
                .flat_map(|fields| fields.iter().map(|(&at, &id)| (at, id)))
                .collect::<BTreeMap<_, _>>()
        };
        let mut expected = flatten(&doc.interior);
        for (&at, &(_, id)) in &self.references {
            expected.insert(at, id);
        }
        let mut relocated: BTreeMap<_, _> = expected
            .into_iter()
            .filter_map(|(at, id)| Some((offsets.at(at)?, id)))
            .collect();
        for added in &offsets.added {
            for (i, &id) in added.materials.iter().enumerate() {
                relocated.insert(added.slots + i * 4, id);
            }
        }
        ensure!(
            flatten(&check.interior) == relocated,
            "Material references changed unexpectedly"
        );
        Ok(())
    }
}
impl Document {
    pub fn chief_path(&self) -> Option<PathBuf> {
        let source = self.source.as_ref()?;
        if !self.modern {
            return None;
        }
        let stem = source.file_stem()?.to_string_lossy();
        let ext = if self.member.is_some() {
            "CAproj"
        } else {
            "plan"
        };
        Some(source.with_file_name(format!("{stem}-interior.{ext}")))
    }
    fn changes(&self, h: &History, transforms_only: bool) -> Result<Changes<'_>> {
        ensure!(
            self.chief_path().is_some(),
            "Open a native X17 or X18 plan first"
        );
        let mut changes = Changes::default();
        let mut first = self.assets.len();
        for item in &self.items {
            let parts = first..first + item.parts;
            first = parts.end;
            if !h.present(item.id) {
                continue;
            }
            let ObjectId::Imported { floor, .. } = item.id else {
                bail!("Invalid item ID")
            };
            let name = self
                .symbol_name(item.id)
                .context("Missing furniture name")?
                .trim();
            ensure!(
                !name.is_empty() && name.len() <= 256,
                "Furniture name must fit 256 bytes"
            );
            let finishes = if transforms_only {
                Vec::new()
            } else {
                let finishes: Vec<_> = parts.map(|i| h.finish(i)).collect();
                ensure!(
                    finishes.iter().all(|f| f.roughness.is_none()),
                    "New furniture has custom roughness. Save your session or reset this finish."
                );
                ensure!(
                    self.member.is_some() || finishes.iter().all(|f| f.texture.is_none()),
                    "A loose plan cannot embed new images. Save your session or reset this finish."
                );
                finishes
            };
            let edit = h.placement(item.id);
            let datum = self
                .interior
                .floor_datums
                .get(&floor)
                .with_context(|| format!("Missing elevation for floor {floor}"))?;
            changes.additions.push(furniture::Addition {
                finishes,
                item,
                floor,
                name,
                frame: Frame::furniture(item.origin, item.dimensions, f64::from(*datum))
                    .edited(edit)?,
            });
        }
        for id in h.removed_source_items() {
            let at = self.anchors.get(&id).context(
                "Only direct native furniture can be removed. Undo the grouped or nested deletion.",
            )?;
            changes.deletions.insert(*at, self.interior.frames[&id]);
        }
        for (object, p) in h.movements() {
            if matches!(object, ObjectId::Imported { .. }) {
                continue;
            }
            let frame = self.interior.frames.get(&object).with_context(|| {
                match object {
                    ObjectId::Symbol {floor,index} => format!(
                        "Floor {floor}, object {} has no unique top-level placement. Revert its transform.", index+1
                    ),
                    _ => "Revert structural or non-native moves before exporting.".to_string()
                }
            })?;
            changes.frames.insert(object, frame.edited(p)?);
        }
        if !transforms_only {
            self.check_bindings(h)?;
            changes.layers = self.surface_edits.clone();
            for s in self.lights() {
                if h.lights.contains_key(&s.field) {
                    changes.light(s, h.light_settings(s))?;
                }
            }
            changes.swaps = self.replacements(h)?;
            for i in 0..self.assets.len() {
                if self.source_ids.get(i).is_some_and(|&id| !h.present(id)) {
                    continue;
                }
                if let Some(new) = h.finish(i).plan_material {
                    let (old, offsets) = &self.bindings[&i];
                    let m = &self.palette()[&new];
                    ensure!(
                        !m.image
                            .as_deref()
                            .is_some_and(|a| changes.swaps.contains_key(a)),
                        "The selected material uses an image being replaced. Choose a different material."
                    );
                    for &at in offsets {
                        ensure!(
                            changes.references.insert(at, (*old, new)).is_none(),
                            "Overlapping material slots"
                        );
                    }
                }
            }
        }
        ensure!(
            changes.modifies_plan() || !changes.swaps.is_empty(),
            "No supported changes to export"
        );
        Ok(changes)
    }

    /// Uses the same validation as the writer, without opening or creating files.
    pub fn chief_summary(&self, h: &History, transforms_only: bool) -> Result<String> {
        let c = self.changes(h, transforms_only)?;
        let mut summary = format!(
            "Objects moved, rotated or resized • {}\nFurniture added • {}\nFurniture removed • {}\nLocal material references • {}\nShared archive images • {}\nLight fields • {}{}",
            c.frames.len(),
            c.additions.len(),
            c.deletions.len(),
            c.references.len() + c.layers.len(),
            c.swaps.len(),
            c.lights.len(),
            if c.additions.is_empty() {
                ""
            } else if transforms_only {
                "\nNew furniture includes base colours and projected CAD drawings. Images and finish edits are skipped."
            } else if self.member.is_some() {
                "\nNew furniture includes colours, diffuse maps and projected CAD drawings."
            } else {
                "\nNew furniture includes colours and projected CAD drawings. Images require a project archive."
            }
        );
        if transforms_only {
            let mut skipped = (0..self.assets.len())
                .filter(|&i| {
                    self.source_ids
                        .get(i)
                        .is_none_or(|&object| h.present(object))
                        && h.finish(i) != Finish::default()
                })
                .collect::<Vec<_>>();
            let mut first = self.assets.len();
            for item in &self.items {
                let end = first + item.parts;
                if h.present(item.id) {
                    skipped.extend((first..end).filter(|&i| h.finish(i) != Finish::default()));
                }
                first = end;
            }
            summary.push_str(&format!(
                "\nSkipped surface overrides • {}\nSkipped bulb edits • {}",
                skipped.len(),
                h.lights.len()
            ));
            for i in skipped {
                let finish = h.finish(i);
                let mut edits = Vec::new();
                if finish.solid_colour || finish.tint != Finish::default().tint {
                    edits.push("tint");
                }
                if finish.roughness.is_some() {
                    edits.push("roughness");
                }
                if finish.texture.is_some() {
                    edits.push("texture");
                }
                if finish.plan_material.is_some() {
                    edits.push("material");
                }
                summary.push_str(&format!(
                    "\nSurface {} · {} stays local",
                    i + 1,
                    edits.join(", ")
                ));
            }
            for fixture in self
                .lights()
                .iter()
                .filter(|f| h.lights.contains_key(&f.field))
            {
                summary.push_str(&format!(
                    "\nFloor {} · {} · bulb {} stays local",
                    fixture.floor,
                    fixture.name.as_deref().unwrap_or("Light"),
                    fixture.bulb + 1
                ));
            }
        } else if !c.swaps.is_empty() {
            for name in c.swaps.keys() {
                let n = self
                    .assets
                    .iter()
                    .filter(|a| a.as_deref() == Some(*name))
                    .count();
                summary.push_str(&format!("\n{name} · {n} uses in this plan"));
            }
        }
        if let Some(member) = self.member.as_deref() {
            summary.push_str(&format!("\nSelected plan · {member}"));
        }
        if !c.swaps.is_empty() {
            summary.push_str("\nShared image replacements affect every use in this archive, including other plans.");
        }
        summary.push_str("\nAI Designer references, prompts, schedules and approvals stay in the design. Verify the copy in the originating Chief Architect version before use.");
        Ok(summary)
    }

    fn replacements<'a>(&'a self, h: &History) -> Result<BTreeMap<&'a str, usize>> {
        let mut swaps = BTreeMap::new();
        for i in 0..self.assets.len() {
            if self.source_ids.get(i).is_some_and(|&id| !h.present(id)) {
                continue;
            }
            let finish = h.finish(i);
            ensure!(
                !finish.solid_colour
                    && finish.tint == Finish::default().tint
                    && finish.roughness.is_none(),
                "Surface {} has a tint or roughness override. Reset it or export transforms only.",
                i + 1
            );
            if let Some(index) = finish.texture {
                let asset = self
                    .asset(i)
                    .filter(|s| s.starts_with("Assets/"))
                    .with_context(||format!("Surface {} needs an existing embedded image. Choose a Chief material or skip finishes.",i+1))?;
                ensure!(
                    self.member.is_some(),
                    "Loose plans do not contain images. Use a CAproj or export transforms only."
                );
                ensure!(
                    matches!(
                        import::ext(Path::new(asset)).as_str(),
                        "png" | "jpg" | "jpeg"
                    ),
                    "Unsupported image type for {asset}"
                );
                swaps.insert(asset, index);
            }
        }
        for (i, asset) in self.assets.iter().enumerate() {
            if self.source_ids.get(i).is_some_and(|&id| !h.present(id)) {
                continue;
            }
            if let Some(id) = asset.as_deref().and_then(|a| swaps.get(a)) {
                ensure!(
                    h.finish(i).texture == Some(*id),
                    "Surface {} shares this image. Apply one replacement to all its uses or export transforms only.",
                    i + 1
                );
            }
        }
        Ok(swaps)
    }

    pub fn export_chief(&self, path: &Path, h: &History, transforms_only: bool) -> Result<()> {
        let suggested = self
            .chief_path()
            .context("Open an X17 or X18 native plan first")?;
        ensure!(
            import::ext(path) == import::ext(&suggested),
            "File extension must match the suggested copy"
        );
        let changes = self.changes(h, transforms_only)?;
        let source = self.source.as_ref().unwrap();
        let mut original = fs::File::open(source)?;
        let mut hash = blake3::Hasher::new();
        std::io::copy(&mut original, &mut hash)?;
        ensure!(
            Some(hash.finalize()) == self.source_hash,
            "Source changed on disk. Reopen it before exporting."
        );
        original.rewind()?;
        let mut swaps = changes.swaps.clone();
        let path = std::path::absolute(path)?;
        ensure!(
            !path.exists(),
            "Choose a new filename. Existing files are never overwritten."
        );
        let mut temp = tempfile::Builder::new()
            .suffix(&format!(".{}", import::ext(&path)))
            .tempfile_in(path.parent().context("Missing destination")?)?;
        let offsets;
        if let Some(member) = &self.member {
            let mut archive = ZipArchive::new(original)?;
            let mut plan = import::plan_bytes(archive.by_name(member)?)?;
            let mut manifest = if !changes.additions.is_empty()
                && !transforms_only
                && archive.index_for_name("manifest.json").is_some()
            {
                let entry = archive.by_name("manifest.json")?;
                ensure!(
                    entry.size() <= 16 * 1024 * 1024,
                    "Project manifest is too large"
                );
                Some(serde_json::from_reader::<_, serde_json::Value>(entry)?)
            } else {
                None
            };
            let root = manifest
                .as_ref()
                .and_then(|m| m["original_export_path"].as_str())
                .filter(|s| s.ends_with('/') && !s.contains('\0') && s.len() < 4096);
            let bundle = root.map(|root| furniture::Bundle {
                root,
                swatches: h.swatches(),
            });
            offsets = changes.write_plan(self, &mut plan, bundle)?;
            let updated = if offsets.images.is_empty() {
                None
            } else {
                let root = root.context("Missing project export path")?.to_owned();
                let m = manifest.as_mut().context("Missing project manifest")?;
                let list = m
                    .as_object_mut()
                    .context("Invalid project manifest")?
                    .entry("unmanaged_files_in_export")
                    .or_insert_with(|| serde_json::json!([]))
                    .as_array_mut()
                    .context("Invalid project image list")?;
                for name in offsets.images.keys() {
                    ensure!(
                        archive.index_for_name(name).is_none(),
                        "Image already exists in archive"
                    );
                    let path = format!("{root}{name}");
                    list.push(serde_json::json!({"exported":path,"original_path":path}));
                }
                Some(serde_json::to_vec(m)?)
            };
            let mut out = ZipWriter::new(temp.as_file_mut());
            out.set_raw_comment(archive.comment().into());
            for i in 0..archive.len() {
                let entry = archive.by_index(i)?;
                let name = entry.name().to_owned();
                let options = SimpleFileOptions::default().compression_method(entry.compression());
                if name == *member && changes.modifies_plan() {
                    out.start_file(&name, options)?;
                    out.write_all(&plan)?;
                } else if name == "manifest.json"
                    && let Some(bytes) = &updated
                {
                    out.start_file(&name, options)?;
                    out.write_all(bytes)?;
                } else if let Some(index) = swaps.remove(name.as_str()) {
                    let format = match import::ext(Path::new(&name)).as_str() {
                        "png" => image::ImageFormat::Png,
                        "jpg" | "jpeg" => image::ImageFormat::Jpeg,
                        _ => bail!("Unsupported image type for {name}"),
                    };
                    let mut encoded = Cursor::new(Vec::new());
                    let mut bitmap = h.swatches()[index].decode()?;
                    if format == image::ImageFormat::Jpeg {
                        bitmap = bitmap.into_rgb8().into();
                    }
                    bitmap.write_to(&mut encoded, format)?;
                    out.start_file(&name, options)?;
                    out.write_all(encoded.get_ref())?;
                } else {
                    out.raw_copy_file(entry)?;
                }
            }
            ensure!(swaps.is_empty(), "Missing embedded texture");
            for (path, bytes) in &offsets.images {
                out.start_file(
                    path,
                    SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
                )?;
                out.write_all(bytes)?;
            }
            out.finish()?;
        } else {
            let mut plan = import::plan_bytes(original)?;
            offsets = changes.write_plan(self, &mut plan, None)?;
            temp.write_all(&plan)?;
        }
        temp.as_file().sync_all()?;
        // Verify with our own importer before publishing the copy. This cannot
        // substitute for opening and resaving in the originating Chief version.
        let (check, _) = crate::load(temp.path(), self.member.as_deref())
            .context("Could not read back the exported copy")?;
        changes.verify(self, &check, &offsets)?;
        temp.persist_noclobber(path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interior::PlanMaterial;

    #[test]
    fn room_finish_only_changes_two_bytes_and_requires_original_value() -> Result<()> {
        let mut doc = Document {
            source: Some("test.plan".into()),
            modern: true,
            ..Default::default()
        };
        for id in [251, 257] {
            doc.interior.palette.insert(
                id,
                PlanMaterial {
                    name: format!("Oak {id}"),
                    rgb: [128; 3],
                    preview: None,
                    image: None,
                    tile: None,
                },
            );
        }
        doc.interior.exposed.insert(1, (1, [2., 3.], false, 251));
        assert_eq!(doc.room_layer(1, [2., 3.], false), Some((1, 251)));
        assert!(doc.room_layer(0, [2., 3.], false).is_none());
        assert!(doc.room_layer(1, [2., 3.], true).is_none());
        assert!(doc.set_layer(1, 999).is_err());
        doc.set_layer(1, 257)?;
        let h = History::interior();
        let c = doc.changes(&h, false)?;
        let mut bytes = [7, 251, 0, 0, 57, 183];
        c.patch(&doc, &mut bytes)?;
        assert_eq!(bytes, [7, 1, 1, 0, 57, 183]);
        assert!(c.patch(&doc, &mut bytes).is_err());
        assert!(doc.changes(&h, true).is_err());
        doc.interior.exposed.insert(20, (1, [2., 3.], false, 251));
        assert!(doc.room_layer(1, [2., 3.], false).is_none());
        Ok(())
    }
}
