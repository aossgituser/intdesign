//! New type 57 slots for placed parts. Existing paint IDs, including holes
//! left by earlier deletions, must stay stable throughout the plan.
use super::*;

pub(super) const TILE: f64 = 1. / 0.0254; // one metre in native inches
type Color = [u8; 3];
type Guid = [u8; 16];

pub(super) struct Paints<'a> {
    version: Revision,
    header: usize,
    end: usize,
    next: usize,
    rows: Vec<u8>,
    slots: BTreeMap<(Color, Option<Guid>), usize>,
    pub ids: Ids,
    bundle: Option<Bundle<'a>>,
    files: BTreeMap<String, (Guid, Vec<u8>)>,
    swatches: BTreeMap<(usize, Color), Guid>,
    bytes: usize,
}

impl<'a> Paints<'a> {
    pub fn parse(
        file: Data,
        objects: Data,
        version: Revision,
        cad: usize,
        bundle: Option<Bundle<'a>>,
    ) -> Result<Self> {
        let mut rows = records(objects)
            .filter_map(|(k, r)| (k == 57).then_some(r))
            .peekable();
        let first = *rows.peek().context("Missing material definitions")?;
        let header = offset(file, first)
            .checked_sub(5)
            .context("Missing material count")?;
        let next = u(file, header);
        ensure!(
            (1..0x8000).contains(&next),
            "Invalid or full material table"
        );
        let mut end = header + 4;
        for id in 0..next {
            match file.get(end) {
                Some(0) => end += 1,
                Some(1) => {
                    let row = rows.next().context("Missing material slot")?;
                    ensure!(
                        offset(file, row) == end + 1
                            && material::read(row, version).is_some_and(|m| m.id == id),
                        "Invalid material at slot {id}"
                    );
                    end += 1 + row.len();
                }
                _ => anyhow::bail!("Invalid material flag"),
            }
        }
        ensure!(
            rows.next().is_none() && end + 1 == cad && file[end] == 1,
            "Unverified material table end"
        );
        Ok(Self {
            version,
            header,
            end,
            next,
            rows: vec![],
            slots: BTreeMap::new(),
            ids: Ids::new(objects)?,
            bundle,
            files: BTreeMap::new(),
            swatches: BTreeMap::new(),
            bytes: 0,
        })
    }

    fn image(&mut self, picture: image::RgbaImage, color: Color) -> Result<Guid> {
        let (hash, png) = bitmap::encode(picture, color)?;
        let key = blake3::keyed_hash(self.ids.seed.as_bytes(), hash.as_bytes());
        let path = format!("Assets/Furniture-{}.png", key.to_hex());
        if let Some((id, _)) = self.files.get(&path) {
            return Ok(*id);
        }
        self.bytes += png.len();
        ensure!(
            self.bytes <= 128 * 1024 * 1024,
            "Too many new texture assets"
        );
        let id = self.ids.guid();
        self.files.insert(path, (id, png));
        Ok(id)
    }

    pub fn assign(
        &mut self,
        source: Option<&CpuMaterial>,
        edit: Option<Finish>,
    ) -> Result<(usize, bool)> {
        let apply = edit.is_some();
        let finish = edit.unwrap_or_default();
        // A solid finish replaces the preset colour and any inherited texture.
        let source = source.filter(|_| !finish.uses_solid_colour());
        let base = source.map_or(Srgba::WHITE, |m| m.albedo);
        let mut rgb = [base.r, base.g, base.b];
        if finish.texture.is_some() {
            rgb = [255; 3];
        }
        for (channel, tint) in rgb.iter_mut().zip(finish.tint) {
            *channel = ((u16::from(*channel) * u16::from(tint) + 127) / 255) as u8;
        }
        let map = if let Some(i) = finish.texture {
            if let Some(&id) = self.swatches.get(&(i, rgb)) {
                Some(id)
            } else {
                let swatch = self
                    .bundle
                    .as_ref()
                    .and_then(|b| b.swatches.get(i))
                    .context(
                        "New image finishes need a project archive with the selected swatch",
                    )?;
                let id = self.image(swatch.decode()?.into_rgba8(), rgb)?;
                self.swatches.insert((i, rgb), id);
                Some(id)
            }
        } else if apply && let Some(texture) = source.and_then(|m| m.albedo_texture.as_ref()) {
            ensure!(
                self.bundle.is_some(),
                "A loose plan cannot embed images. Choose Geometry only or save a design."
            );
            Some(self.image(bitmap::pixels(texture)?, rgb)?)
        } else {
            None
        };
        let key = (rgb, map);
        if let Some(&id) = self.slots.get(&key) {
            return Ok((id, map.is_some()));
        }
        let id = self.next;
        ensure!(id < 0x8000, "Native material table full");
        self.next += 1;
        self.rows.push(1);
        record(&mut self.rows, self.version, self.ids.guid(), id, rgb, map)?;
        self.slots.insert(key, id);
        Ok((id, map.is_some()))
    }

    pub fn finish(self, writer: &mut Writer) -> Result<()> {
        writer.paints = self.slots.into_iter().map(|(key, id)| (id, key)).collect();
        writer.number(self.header, self.next)?;
        writer.replacements.push((self.end..self.end, self.rows));
        for (path, (id, bytes)) in self.files {
            let bundle = self.bundle.as_ref().context("Missing archive")?;
            writer.links.extend(id);
            writer.links.extend([0; 23]);
            writer.links.push(1);
            counted(&mut writer.links, &format!("{}{path}", bundle.root))?;
            push32(&mut writer.links, 3)?;
            writer.images.insert(path, bytes);
        }
        Ok(())
    }
}

pub(super) type Expected = BTreeMap<usize, (Color, Option<Guid>)>;

pub(super) fn verify(objects: Data, version: Revision, mut expected: Expected) -> Result<()> {
    if expected.is_empty() {
        return Ok(());
    }
    for (tag, row) in records(objects) {
        if tag != 57 {
            continue;
        }
        let paint = material::read(row, version).context("Invalid exported paint")?;
        if let Some((rgb, guid)) = expected.remove(&paint.id) {
            ensure!(
                paint.rgb == rgb
                    && !paint.blend
                    && match (paint.map, guid) {
                        (Some(map), Some(id)) =>
                            map[..16] == id
                                && dimension(map, 17) == TILE
                                && dimension(map, 25) == TILE,
                        (None, None) => true,
                        _ => false,
                    },
                "Furniture finish changed on read-back"
            );
        }
    }
    ensure!(expected.is_empty(), "Missing exported paint");
    Ok(())
}

fn record(
    out: &mut Vec<u8>,
    version: Revision,
    guid: Guid,
    id: usize,
    rgb: Color,
    map: Option<Guid>,
) -> Result<()> {
    let start = out.len();
    out.extend([0xcd, 0xab, 57, 0, 0, 0, 0, 0]);
    counted(out, "")?;
    counted(out, "")?;
    out.extend([0; 26]); // header, no categories or tags
    out.extend(guid);
    out.push(1);
    counted(out, &format!("Furniture finish {id}"))?;
    push32(out, id)?; // low word slot, high word zero (no stain)
    out.extend(rgb);
    out.push(255);
    if version == Revision::X18 {
        out.extend([0x88, 0x13, 0, 0, 1]);
    }
    out.extend([0; 6]);
    counted(out, "")?;
    if let Some(id) = map {
        out.push(1);
        out.extend(id);
        out.push(0);
        out.extend(TILE.to_le_bytes().repeat(2));
    } else {
        out.extend([0; 7]);
        out.extend(20f64.to_le_bytes().repeat(2));
    }
    defaults(out, version);
    size_record(&mut out[start..])
}

// Observed opaque, unstained finish shared by solid and mapped paints.
// Offset zero is just past the two tile dimensions. The nested 312
// contains two sets of three f32 values. No secondary maps are present.
fn defaults(out: &mut Vec<u8>, version: Revision) {
    let start = out.len();
    out.resize(start + if version == Revision::X18 { 404 } else { 327 }, 0);
    let row = &mut out[start..];
    row[0] = 31;
    row[12..17].copy_from_slice(&[0x40, 0xe1, 0x7a, 0x84, 0x3f]);
    row[93] = 1;
    row[98..104].copy_from_slice(&[1, 0xcd, 0xab, 0x38, 1, 40]);
    row[107] = 2;
    row[115..127].copy_from_slice(&1f32.to_le_bytes().repeat(3));
    row[127] = 4;
    row[131..143].copy_from_slice(&0.4f32.to_le_bytes().repeat(3));
    row[143] = 5;
    row[167] = 1;
    row[212] = 255;
    for at in [232, 240] {
        row[at..at + 8].copy_from_slice(&1f64.to_le_bytes());
    }
    row[249..254].copy_from_slice(&[255, 255, 255, 255, 2]);
    if version == Revision::X18 {
        for at in [255, 293] {
            row[at] = 1;
            row[at + 9] = 2;
            row[at + 13..at + 17].fill(255);
            row[at + 28] = 255;
            row[at + 29..at + 37].copy_from_slice(&1f64.to_le_bytes());
        }
    }
    let cutoff = row.len() - 73;
    row[cutoff..cutoff + 8].copy_from_slice(&0.5f64.to_le_bytes());
}

#[cfg(test)]
pub(super) fn fixture(version: Revision, bundle: Option<Bundle>) -> Result<Paints> {
    let mut p = vec![
        1, 1, 0, 0, 0, 0, 0, 0, 0, 0xcd, 0xab, 30, 0, 8, 0, 0, 0, 0, 0, 0, 0,
    ];
    push32(&mut p, 1)?;
    p.push(1);
    record(&mut p, version, [0; 16], 0, [50; 3], None)?;
    p.push(1);
    Paints::parse(&p, &p, version, p.len(), bundle)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn solid_finish_replaces_preset_while_tint_modulates_it() -> Result<()> {
        let source = CpuMaterial {
            albedo: Srgba::new_opaque(51, 102, 153),
            ..Default::default()
        };
        for version in [Revision::X17, Revision::X18] {
            let mut paints = fixture(version, None)?;
            let tint = [200, 150, 100];
            for (solid_colour, expected) in [(true, tint), (false, [40, 60, 60])] {
                let finish = Finish {
                    tint,
                    solid_colour,
                    ..Default::default()
                };
                let (id, mapped) = paints.assign(Some(&source), Some(finish))?;
                assert!(!mapped);
                assert_eq!(paints.slots.get(&(expected, None)), Some(&id));
            }
        }
        Ok(())
    }

    #[test]
    fn validate_sparse_material_slots_and_exact_map_links() -> Result<()> {
        for v in [Revision::X17, Revision::X18] {
            let mut p = vec![
                1, 1, 0, 0, 0, 0, 0, 0, 0, 0xcd, 0xab, 30, 0, 8, 0, 0, 0, 0, 0, 0, 0,
            ];
            push32(&mut p, 3)?;
            p.push(1);
            record(&mut p, v, [1; 16], 0, [0; 3], None)?;
            let hole = p.len();
            p.extend([0, 1]);
            record(&mut p, v, [2; 16], 2, [24, 80, 62], Some([8; 16]))?;
            p.push(1);
            let parse = |p: &[u8]| Paints::parse(p, p, v, p.len(), None);
            assert_eq!(parse(&p)?.next, 3);
            verify(&p, v, BTreeMap::from([(2, ([24, 80, 62], Some([8; 16])))]))?;
            assert!(verify(&p, v, BTreeMap::from([(2, ([24, 80, 62], Some([6; 16])))])).is_err());
            p[hole] = 1;
            assert!(parse(&p).is_err());
            p[hole] = 0;
            p.pop();
            assert!(parse(&p).is_err());
        }
        Ok(())
    }
}
