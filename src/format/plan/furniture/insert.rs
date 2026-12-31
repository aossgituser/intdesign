//! Append a keyed mesh and CAD drawing at plan scope, plus an independent
//! descriptor and placement in the selected floor's sparse furniture list.
use super::*;

#[derive(Default)]
pub(super) struct Batch {
    pub bytes: Vec<u8>,
    pub added: Vec<Inserted>,
}

fn append(
    version: Revision,
    batch: &mut Batch,
    ids: &mut Ids,
    entry: &Addition,
    index: usize,
    slot: usize,
    instance: Instance,
) -> Result<()> {
    let Instance {
        key,
        serial,
        cad,
        mesh,
    } = instance;
    let out = &mut batch.bytes;
    out.push(1);
    out.extend(ids.handle());
    let start = out.len();
    let at = placement::append(out, ids, version, entry.frame, serial, slot)?;
    let descriptor = out.len();
    out.extend([0xcd, 0xab, 114, 0, 0, 0, 0, 0]);
    out.extend(ids.guid());
    counted(out, "")?;
    counted(out, entry.name)?;
    placement::options(out, ids, version, cad, key)?;
    for v in mesh.size {
        out.extend(v.to_le_bytes());
    }
    let [depth, height, width] = entry.frame.local().2.map(|v| v / 0.0254);
    for (target, native) in [width, depth, height].into_iter().zip(mesh.size) {
        let scale = target / native;
        ensure!(
            scale.is_finite() && scale > 0. && scale <= 100.,
            "Invalid furniture scale"
        );
        out.extend(scale.to_le_bytes());
    }
    out.extend([0; 75]); // No stretch planes.
    push32(out, mesh.materials.len())?;
    let slots = out.len();
    for &id in &mesh.materials {
        push32(out, id)?;
    }
    out.extend(mesh.labels);
    let mut footer = [0u8; 123];
    footer[32] = 1;
    footer[57] = 1;
    footer[58..62].fill(255);
    out.extend(footer);
    size_record(&mut out[descriptor..])?;
    out.resize(
        out.len() + if version == Revision::X18 { 51 } else { 36 },
        0,
    );
    size_record(&mut out[start..])?;
    batch.added.push(Inserted {
        index,
        at,
        slots,
        materials: mesh.materials,
        triangles: mesh.triangles,
        drawing: cad::Expected {
            key,
            slot,
            id: cad,
            size: mesh.size,
            lines: mesh.lines,
        },
    });
    Ok(())
}

struct Instance {
    key: usize,
    serial: usize,
    cad: [u8; 16],
    mesh: mesh::Mesh,
}

pub(super) fn prepare(
    file: Data,
    objects: Data,
    version: Revision,
    floors: &[(usize, Data)],
    additions: &[Addition],
    bundle: Option<Bundle<'_>>,
    writer: &mut Writer,
) -> Result<BTreeMap<usize, Batch>> {
    let meshes = indexed_records(objects, 116).context("Unverified mesh table")?;
    let blocks = cad::Blocks::parse(file, objects, version)?;
    let mut paints = paint::Paints::parse(file, objects, version, blocks.header, bundle)?;
    let mut slots = BTreeMap::new();
    let mut serial = 0;
    for &(level, floor) in floors {
        let Ok(group) = collection(file, floor) else {
            continue;
        };
        slots.insert(level, group.count);
        for row in group.rows {
            if u(row.data, 2) & 65535 != 123 {
                continue;
            }
            let n = u(row.data, 25);
            if n != u32::MAX as usize {
                serial = serial.max(n);
            }
        }
    }
    let mut batches = BTreeMap::new();
    let mut definitions = Vec::new();
    let mut drawings = Vec::new();
    let (last, tail) = *meshes.last().context("Missing type 116 definitions")?;
    let revision = &file[2..4];
    ensure!(
        tail.get(8..10) == Some(revision),
        "Unsupported mesh revision"
    );
    for (index, entry) in additions.iter().enumerate() {
        let key = last + 1 + index;
        let mesh = mesh::encode(
            &mut definitions,
            entry,
            &mut paints,
            key,
            revision,
            (512 * 1024 * 1024usize).saturating_sub(file.len()),
        )?;
        let cad = blocks.append(&mut drawings, &mut paints.ids, revision, key, &mesh)?;
        let batch = batches.entry(entry.floor).or_default();
        let slot = slots
            .get_mut(&entry.floor)
            .with_context(|| format!("Unverified furniture list on floor {}", entry.floor))?;
        append(
            version,
            batch,
            &mut paints.ids,
            entry,
            index,
            *slot,
            Instance {
                key,
                serial: serial + index + 1,
                cad,
                mesh,
            },
        )?;
        *slot += 1;
    }
    let end = offset(file, tail) + tail.len();
    writer.number(
        offset(file, meshes[0].1) - 9,
        meshes.len() + additions.len(),
    )?;
    writer.replacements.push((end..end, definitions));
    writer.number(blocks.header, blocks.count + additions.len())?;
    writer.replacements.push((blocks.end..blocks.end, drawings));
    paints.finish(writer)?;
    Ok(batches)
}
