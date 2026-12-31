//! Copy-only structural edits to validated X17/X18 furniture collections.
//! Offsets in the change set refer to the *original* uncompressed file.
use super::*;
mod bitmap;
mod cad;
mod footprint;
mod insert;
mod mesh;
mod paint;
mod placement;
use crate::{edit::Finish, interior::Frame, library::Placed, swatch::Swatch};
use anyhow::Context;
use std::{collections::BTreeMap, ops::Range};

fn push32(out: &mut Vec<u8>, n: usize) -> Result<()> {
    out.extend(u32::try_from(n)?.to_le_bytes());
    Ok(())
}
fn counted(out: &mut Vec<u8>, text: &str) -> Result<()> {
    push32(out, text.len())?;
    out.extend(text.as_bytes());
    out.push(0);
    Ok(())
}
fn size_record(record: &mut [u8]) -> Result<()> {
    let len = u32::try_from(record.len() - 4)?;
    record[4..8].copy_from_slice(&len.to_le_bytes());
    Ok(())
}
fn skip_text(data: Data, at: usize) -> Option<usize> {
    let end = at + 4 + u(data, at);
    (*data.get(end)? == 0).then_some(end + 1)
}

// Fresh identifiers within this copy. Use a distinct source-dependent
// namespace so a second export from the new file never reuses its IDs.
struct Ids {
    seed: blake3::Hash,
    next: u64,
    handle: u64,
}
impl Ids {
    fn new(objects: Data) -> Result<Self> {
        let handle = memmem::find_iter(objects, b"\xcd\xab")
            .filter_map(|i| {
                let pre = objects.get(i.checked_sub(9)?..i)?;
                let size = u(objects, i + 4);
                (pre[0] == 1 && u(pre, 5) == 0 && size >= 8 && i + size + 4 <= objects.len())
                    .then(|| u(pre, 1) as u64)
            })
            .max()
            .context("No object handles in plan")?;
        ensure!(
            handle < u32::MAX as u64 - 1024,
            "Native handle limit reached"
        );
        Ok(Self {
            seed: blake3::hash(objects),
            next: 0,
            handle,
        })
    }
    fn guid(&mut self) -> [u8; 16] {
        self.next += 1;
        let hash = blake3::keyed_hash(self.seed.as_bytes(), &self.next.to_le_bytes());
        let mut id: [u8; 16] = hash.as_bytes()[..16].try_into().unwrap();
        id[7] = (id[7] & 15) | 0x40;
        id[8] = (id[8] & 63) | 0x80;
        id
    }
    fn handle(&mut self) -> [u8; 8] {
        self.handle += 1;
        self.handle.to_le_bytes()
    }
}

pub(crate) struct Addition<'a> {
    pub finishes: Vec<Finish>,
    pub item: &'a Placed,
    pub floor: usize,
    pub name: &'a str,
    pub frame: Frame,
}

pub(crate) struct Bundle<'a> {
    pub root: &'a str,
    pub swatches: &'a [Swatch],
}

pub(crate) struct Inserted {
    pub index: usize,
    pub at: usize,
    pub slots: usize,
    pub materials: Vec<usize>,
    pub triangles: usize,
    drawing: cad::Expected,
}

/// Keep the second, world-space shape in sync with the placement. Only
/// write a recognised four-line record that agrees with the original frame.
pub(crate) fn update_outline(
    file: &mut [u8],
    at: usize,
    source: Frame,
    target: Frame,
) -> Result<()> {
    let Some((start, len, first)) = [(393, 802, 272), (538, 1158, 627)]
        .into_iter()
        .find(|&(p, _, _)| file.get(at + p..at + p + 4) == Some(b"\xcd\xab\x6d\0"))
    else {
        return Ok(());
    };
    let data = file
        .get_mut(at + start..at + start + len)
        .context("Truncated furniture outline")?;
    ensure!(
        u(data, 4) + 4 == len && u(data, first - 4) == 4,
        "Unsupported furniture outline"
    );
    let (old, [old_height, old_top]) = source.outline();
    let (new, [height, top]) = target.outline();
    for i in 0..4 {
        let p = first + 90 * i;
        ensure!(
            data[p..p + 2] == [31, 0] && u(data, p + 24) == i && data[p + 89] == 0,
            "Unexpected furniture outline edge"
        );
        for (j, (&before, &after)) in old[i].iter().zip(&new[i]).enumerate() {
            let pos = p + 44 + j * 8;
            let value = dimension(data, pos);
            ensure!(
                (value - before).abs() < 1e-6,
                "Furniture outline disagrees with placement"
            );
            if value != after {
                data[pos..pos + 8].copy_from_slice(&after.to_le_bytes());
            }
        }
    }
    let pos = first + 450;
    ensure!(
        (dimension(data, pos) - old_height).abs() < 1e-6,
        "Unexpected furniture outline height"
    );
    data[pos..pos + 8].copy_from_slice(&height.to_le_bytes());
    let original = dimension(data, pos + 8);
    let new_top = original + (top - old_top);
    ensure!(new_top.is_finite(), "Invalid outline elevation");
    data[pos + 8..pos + 16].copy_from_slice(&new_top.to_le_bytes());
    Ok(())
}

#[derive(Default)]
pub(crate) struct Relocation {
    pub added: Vec<Inserted>,
    pub images: BTreeMap<String, Vec<u8>>,
    // End of replaced span -> cumulative displacement, and its original start.
    spans: Vec<(Range<usize>, isize)>,
}
impl Relocation {
    pub fn at(&self, offset: usize) -> Option<usize> {
        let n = self.spans.partition_point(|(r, _)| r.end <= offset);
        if self.spans.get(n).is_some_and(|(r, _)| r.contains(&offset)) {
            return None;
        }
        let shift = n.checked_sub(1).map_or(0, |i| self.spans[i].1);
        offset.checked_add_signed(shift)
    }
}

#[derive(Default)]
struct Writer {
    paints: paint::Expected,
    links: Vec<u8>,
    images: BTreeMap<String, Vec<u8>>,
    replacements: Vec<(Range<usize>, Vec<u8>)>,
}
impl Writer {
    fn number(&mut self, at: usize, n: usize) -> Result<()> {
        self.replacements
            .push((at..at + 4, u32::try_from(n)?.to_le_bytes().to_vec()));
        Ok(())
    }

    fn finish(mut self, file: &mut Vec<u8>, version: Revision) -> Result<Relocation> {
        let width = match version {
            Revision::X17 => 4,
            Revision::X18 => 8,
            Revision::Legacy => anyhow::bail!("Unsupported legacy document"),
        };
        let word = |i: usize| -> Result<usize> {
            let pos = 6 + i * width;
            let mut bytes = [0u8; 8];
            bytes[..width].copy_from_slice(
                file.get(pos..pos + width)
                    .context("Short section directory")?,
            );
            Ok(usize::try_from(u64::from_le_bytes(bytes))?)
        };
        let stream = word(0)?..word(0)? + word(1)?;
        self.replacements.sort_by_key(|(r, _)| r.start);
        let mut map = Relocation::default();
        let mut cursor = 0;
        let mut delta = 0isize;
        for (r, bytes) in &self.replacements {
            ensure!(
                r.start >= cursor
                    && r.start >= stream.start
                    && r.start <= r.end
                    && r.end <= stream.end,
                "Overlapping or out-of-range native edits"
            );
            delta += isize::try_from(bytes.len())? - isize::try_from(r.len())?;
            cursor = r.end;
            map.spans.push((r.clone(), delta));
        }
        let len = file
            .len()
            .checked_add_signed(delta)
            .and_then(|len| len.checked_add(self.links.len()))
            .context("Invalid plan size")?;
        ensure!(
            len <= 512 * 1024 * 1024,
            "Exported plan exceeds the reader's size limit"
        );
        let mut out = Vec::with_capacity(len);
        cursor = 0;
        for (r, bytes) in self.replacements {
            out.extend_from_slice(&file[cursor..r.start]);
            out.extend_from_slice(&bytes);
            cursor = r.end;
        }
        let refs = word(2)?..word(2)? + word(3)?;
        out.extend_from_slice(&file[cursor..refs.end]);
        if !self.links.is_empty() {
            textures::assets(&file[refs.clone()]).context("Malformed native reference table")?;
            let count = u32::try_from(u(file, refs.start) + self.images.len())?;
            let at = out.len() - refs.len();
            out[at..at + 4].copy_from_slice(&count.to_le_bytes());
            out.extend_from_slice(&self.links);
            map.spans
                .push((refs.end..refs.end, delta + self.links.len() as isize));
            map.images = self.images;
        }
        out.extend_from_slice(&file[refs.end..]);
        // Stream size and link start shift by delta. Only the new reference
        // rows change link size, and both changes move the trailing section.
        for (i, shift) in [
            (1, delta),
            (2, delta),
            (3, self.links.len() as isize),
            (4, delta + self.links.len() as isize),
        ] {
            let n = word(i)?
                .checked_add_signed(shift)
                .context("Invalid section size")?;
            let at = 6 + i * width;
            out[at..at + width].copy_from_slice(&(n as u64).to_le_bytes()[..width]);
        }
        let (_, objects, links) = document::plan(&out)?;
        paint::verify(objects, version, self.paints)?;
        if !map.images.is_empty() {
            let assets = textures::assets(links).context("Invalid exported asset directory")?;
            ensure!(
                map.images
                    .keys()
                    .all(|name| assets.values().any(|p| p == name)),
                "Missing exported image link"
            );
        }
        *file = out;
        Ok(map)
    }
}

fn offset(file: Data, part: Data) -> usize {
    part.as_ptr() as usize - file.as_ptr() as usize
}

struct Row<'a> {
    at: usize,
    data: Data<'a>,
}

struct Collection<'a> {
    header: usize,
    count: usize,
    end: usize,
    rows: Vec<Row<'a>>,
}

// The sparse furniture group includes cabinets and blocks. A zero is a
// complete empty slot. A populated slot is 1, a handle, and one envelope.
fn collection<'a>(file: Data, floor: Data<'a>) -> Result<Collection<'a>> {
    let entries = records(&floor[8..]).collect::<Vec<_>>();
    let furniture = |(kind, _): &(usize, Data)| matches!(kind, 15 | 16 | 123 | 125);
    let Some(first) = entries.iter().position(furniture) else {
        // In an empty group, require a wall immediately before the count
        // and a separately delimited room list after the empty slots.
        let wall = entries
            .iter()
            .rposition(|&(kind, _)| kind == 6)
            .context("Missing wall list")?;
        let prev = entries[wall].1;
        let &(23, next) = entries.get(wall + 1).context("Missing room list")? else {
            anyhow::bail!("Cannot locate an empty furniture list on this floor")
        };
        let pos = offset(floor, prev) + prev.len();
        let count = u(floor, pos);
        let end = pos + 4 + count;
        let room = offset(floor, next);
        ensure!(
            end + 13 <= room
                && floor[pos + 4..end].iter().all(|&b| b == 0)
                && u(floor, end) > room - end - 13
                && floor[end + 4..room - 9].iter().all(|&b| b == 0)
                && floor[room - 9] == 1,
            "Unverified empty furniture collection"
        );
        return Ok(Collection {
            header: offset(file, floor) + pos,
            count,
            end: offset(file, floor) + end,
            rows: vec![],
        });
    };
    let last = entries.iter().rposition(furniture).unwrap();
    let group = &entries[first..=last];
    let start = offset(floor, group[0].1)
        .checked_sub(13)
        .context("Missing furniture list header")?;
    let min = if let Some(&(kind, prev)) = first.checked_sub(1).and_then(|i| entries.get(i)) {
        let end = offset(floor, prev) + prev.len();
        // After the wall list the count is adjacent. Some studies lack walls.
        if kind == 6 {
            ensure!(end <= start, "Overlapping furniture collection");
        }
        end
    } else {
        8
    };
    let limit = entries
        .get(last + 1)
        .map_or(floor.len(), |(_, r)| offset(floor, r).saturating_sub(13));
    let mut found = None;
    for p in (min..=start).rev() {
        if p < start && floor[p + 4] != 0 {
            break;
        }
        let count = u(floor, p);
        if count < group.len() || count > limit.saturating_sub(p + 4) {
            continue;
        }
        let mut at = p + 4;
        let mut rows = vec![];
        let mut valid = true;
        for _ in 0..count {
            if at >= limit {
                valid = false;
                break;
            }
            if floor[at] == 0 {
                at += 1;
                continue;
            }
            let Some(&(_, data)) = group.get(rows.len()) else {
                valid = false;
                break;
            };
            if floor[at] != 1
                || at + 9 != offset(floor, data)
                || u(floor, at + 1) == 0
                || u(floor, at + 5) != 0
            {
                valid = false;
                break;
            }
            rows.push(Row {
                at: offset(file, data) - 9,
                data,
            });
            at += 9 + data.len();
        }
        if valid && rows.len() == group.len() && at <= limit && group.iter().all(furniture) {
            ensure!(found.is_none(), "Ambiguous furniture collection");
            found = Some(Collection {
                header: offset(file, floor) + p,
                count,
                end: offset(file, floor) + at,
                rows,
            });
        }
    }
    found.context("Unrecognized furniture list. Save your session before choosing another plan.")
}

pub(crate) fn rewrite(
    file: &mut Vec<u8>,
    deleted: &BTreeMap<usize, Frame>,
    additions: &[Addition],
    bundle: Option<Bundle<'_>>,
) -> Result<Relocation> {
    if deleted.is_empty() && additions.is_empty() {
        return Ok(Relocation::default());
    }
    let (version, objects, _) = document::plan(file)?;
    let floors = indexed_records(objects, 30).context("No validated floor table")?;
    let mut writer = Writer::default();
    let mut batches = if additions.is_empty() {
        BTreeMap::new()
    } else {
        insert::prepare(
            file,
            objects,
            version,
            &floors,
            additions,
            bundle,
            &mut writer,
        )?
    };
    let mut pending = Vec::new();
    let mut matched = 0;
    for (level, floor) in floors {
        let start = offset(file, floor);
        let batch = batches.remove(&level);
        if batch.is_none() && deleted.range(start..start + floor.len()).next().is_none() {
            continue;
        }
        let mut size = floor.len() - 4;
        let list = collection(file, floor)
            .with_context(|| format!("Cannot edit furniture on floor {level}"))?;
        for row in list.rows {
            let r = row.data;
            if u(r, 2) & 65535 != 123 {
                continue;
            }
            let Some(p) = symbols::unique_placement(r) else {
                continue;
            };
            let Some(original) = deleted.get(&offset(file, p)) else {
                continue;
            };
            ensure!(
                Frame::read(p) == *original,
                "Source placement changed on floor {level}"
            );
            let id = r.get(8..24).context("Missing placement identifier")?;
            ensure!(
                id.iter().any(|&b| b != 0)
                    && memmem::find(&file[..row.at], id).is_none()
                    && memmem::find(&file[row.at + 9 + r.len()..], id).is_none(),
                "A floor {level} item is referenced elsewhere in the plan. Remove the link in Chief or undo this deletion."
            );
            // Retain the slot so later indexed objects keep their original numbers.
            writer
                .replacements
                .push((row.at..row.at + 9 + r.len(), vec![0]));
            size -= 8 + r.len();
            matched += 1;
        }
        if let Some(batch) = batch {
            size += batch.bytes.len();
            writer.number(list.header, list.count + batch.added.len())?;
            pending.push((list.end, batch.bytes.len(), batch.added));
            writer.replacements.push((list.end..list.end, batch.bytes));
        }
        writer.number(start + 4, size)?;
    }
    ensure!(
        matched == deleted.len(),
        "A deleted symbol is outside the verified floor tables"
    );
    ensure!(batches.is_empty(), "Unknown floor for added furniture");
    let mut map = writer.finish(file, version)?;
    for (end, len, added) in pending {
        let start = map
            .at(end)
            .and_then(|n| n.checked_sub(len))
            .context("Invalid insertion boundary")?;
        for mut row in added {
            row.at += start;
            row.slots += start;
            map.added.push(row);
        }
    }
    if !map.added.is_empty() {
        let (_, objects, _) = document::plan(file)?;
        let blocks = cad::Blocks::parse(file, objects, version)?;
        for row in &mut map.added {
            blocks.verify(file, version, row)?;
        }
    }
    Ok(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(tag: u16, bytes: &[u8]) -> Vec<u8> {
        let mut r = vec![0xcd, 0xab];
        r.extend(tag.to_le_bytes());
        r.extend(((bytes.len() + 4) as u32).to_le_bytes());
        r.extend(bytes);
        r
    }

    fn fixture(width: usize) -> (Vec<u8>, usize) {
        let mut signature = vec![1, 202];
        signature.extend(if width == 4 { 0xf7fu32 } else { 0x101au32 }.to_le_bytes());
        let mut stream = signature.clone();
        stream.extend([0; 8]);
        stream.extend(1u32.to_le_bytes());
        stream.extend(1u32.to_le_bytes());
        stream.extend(1u32.to_le_bytes());
        stream.push(1);
        let mut floor = vec![0; 20];
        floor.extend(record(6, &[0; 4]));
        floor.extend(3u32.to_le_bytes());
        floor.extend([0, 1]);
        floor.extend(921u64.to_le_bytes());
        let mut chair = vec![77; 16];
        chair.extend([1, 0, 6]);
        chair.extend(16f64.to_le_bytes());
        chair.extend(6f64.to_le_bytes());
        chair.extend([0; 16]);
        chair.extend([0; 76]);
        floor.extend(record(123, &chair));
        floor.push(0);
        floor.extend(1u32.to_le_bytes());
        floor.push(1);
        floor.extend(925u64.to_le_bytes());
        floor.extend(record(23, &[3; 8]));
        stream.extend(record(30, &floor));
        let start = 6 + width * 6;
        let end = start + stream.len();
        let mut file = signature;
        for n in [start, stream.len(), end, 4, end + 7, 1] {
            file.extend(&n.to_le_bytes()[..width]);
        }
        file.extend(stream);
        file.extend([0, 0, 0, 0, 9, 10, 11, 0]);
        let at = memmem::find(&file, &[77; 16]).unwrap() + 16 + 35;
        (file, at)
    }

    #[test]
    fn sparse_removal_keeps_siblings_and_preserves_directory_gaps() -> Result<()> {
        for width in [4, 8] {
            let (mut file, at) = fixture(width);
            let deleted = BTreeMap::from([(at, Frame::read(&file[at..]))]);
            let old = file.len();
            let m = rewrite(&mut file, &deleted, &[], None)?;
            let (_, body, links) = document::plan(&file)?;
            assert_eq!(links, &[0; 4]);
            assert_eq!(&file[file.len() - 8..], &[0, 0, 0, 0, 9, 10, 11, 0]);
            let floor = indexed_records(body, 30).unwrap()[0].1;
            assert_eq!(&floor[40..47], &[3, 0, 0, 0, 0, 0, 0]);
            assert_eq!(
                records(&floor[8..]).map(|(t, _)| t).collect::<Vec<_>>(),
                [6, 23]
            );
            assert_eq!(m.at(at), None);
            assert_eq!(m.at(old - 8), Some(file.len() - 8));
            assert_eq!(m.at(at - 80), Some(at - 80));
        }
        Ok(())
    }

    #[test]
    fn linked_and_malformed_removals_do_not_publish_partial_bytes() {
        for corrupt in [false, true] {
            let (mut file, at) = fixture(8);
            let deleted = BTreeMap::from([(at, Frame::read(&file[at..]))]);
            if corrupt {
                file[at - 35 - 16 - 8 - 9 - 1] = 2;
            } else {
                file.extend([77; 16]);
            }
            let before = file.clone();
            assert!(rewrite(&mut file, &deleted, &[], None).is_err());
            assert_eq!(file, before);
        }
    }
}
