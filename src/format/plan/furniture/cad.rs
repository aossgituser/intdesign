//! A new drawing for each mesh. Reusing the template's CAD identifier
//! would make Chief show a different item's outline in plan view.
use super::*;

pub(super) struct Blocks<'a> {
    pub header: usize,
    pub count: usize,
    pub end: usize,
    style: Data<'a>,
    line: Data<'a>,
    by_id: BTreeMap<&'a [u8], Data<'a>>,
}

impl<'a> Blocks<'a> {
    pub fn parse(file: Data, objects: Data<'a>, version: Revision) -> Result<Self> {
        let rows = records(objects)
            .filter_map(|(k, r)| (k == 97).then_some(r))
            .collect::<Vec<_>>();
        let start = offset(file, rows.first().context("Missing CAD definitions")?);
        let header = start.checked_sub(13).context("Missing CAD list header")?;
        let count = u(file, header);
        ensure!(count == rows.len(), "Unverified CAD block count");
        let mut by_id = BTreeMap::new();
        let mut end = header + 4;
        let mut template = None;
        for block in rows {
            ensure!(
                offset(file, block) == end + 9
                    && file[end] == 1
                    && u(file, end + 1) > 0
                    && u(file, end + 5) == 0,
                "Invalid CAD block sequence"
            );
            end += 9 + block.len();
            let pos = skip_text(block, 10)
                .and_then(|p| skip_text(block, p))
                .context("Invalid CAD block name")?;
            let categories = u(block, pos + 18);
            let mut id = pos + 22;
            for _ in 0..categories {
                id = skip_text(block, id).context("Invalid CAD category")?;
            }
            id += 4;
            let uuid = block.get(id..id + 16).context("Missing CAD identifier")?;
            ensure!(
                by_id.insert(uuid, &block[id..]).is_none(),
                "Ambiguous CAD block identity"
            );
            if template.is_some() || categories != 0 {
                continue;
            }
            let group = id + if version == Revision::X18 { 290 } else { 214 };
            if group + 4 > block.len() || block[id + 21] != 0xfe || u(block, group) == 0 {
                continue;
            }
            let mut at = group + 4;
            for (i, (kind, child)) in records(&block[group + 4..])
                .take(u(block, group))
                .enumerate()
            {
                if offset(block, child) != at {
                    break;
                }
                if kind == 31
                    && child.len() == 96
                    && child[95] == 0
                    && child[29] == 0xfe
                    && u(child, 30) == i
                {
                    template = Some((&block[id + 16..group], child));
                    break;
                }
                at += child.len();
            }
        }
        let (style, line) = template.context("No compatible CAD line style in this plan")?;
        Ok(Self {
            header,
            count,
            end,
            style,
            line,
            by_id,
        })
    }

    pub fn append(
        &self,
        out: &mut Vec<u8>,
        ids: &mut Ids,
        revision: &[u8],
        key: usize,
        mesh: &mesh::Mesh,
    ) -> Result<[u8; 16]> {
        out.push(1);
        out.extend(ids.handle());
        let start = out.len();
        out.extend([0xcd, 0xab, 97, 0, 0, 0, 0, 0]);
        out.extend(revision);
        counted(out, "")?;
        counted(out, &format!("Furniture {key}"))?;
        out.extend([0; 26]);
        let guid = ids.guid();
        out.extend(guid);
        let style = out.len();
        out.extend(self.style);
        out[style + 6..style + 10].fill(0xff);
        let [width, depth, _] = mesh.size;
        push32(out, mesh.lines.len())?;
        for (index, &[[x, y], [x2, y2]]) in mesh.lines.iter().enumerate() {
            let (dx, dy) = (x2 - x, y2 - y);
            let length = dx.hypot(dy);
            ensure!(length.is_finite() && length > 0., "Invalid CAD line");
            let edge = [x, y, dx / length, dy / length, length];
            let pos = out.len();
            out.extend(self.line);
            let line = &mut out[pos..];
            line[8..24].copy_from_slice(&ids.guid());
            line[25..29].fill(0);
            line[30..34].copy_from_slice(&(index as u32).to_le_bytes());
            for (chunk, value) in line[50..90].as_chunks_mut::<8>().0.iter_mut().zip(edge) {
                *chunk = value.to_le_bytes();
            }
        }
        out.push(0);
        for v in [0., 0., 0., 1., depth, width] {
            out.extend(v.to_le_bytes());
        }
        size_record(&mut out[start..])?;
        Ok(guid)
    }
}

// The normal 3D importer resolves the mesh key without following the separate
// CAD reference. Check that the plan view resolves to this same addition.
pub(super) struct Expected {
    pub key: usize,
    pub slot: usize,
    pub id: [u8; 16],
    pub size: [f64; 3],
    pub lines: Vec<footprint::Line>,
}
impl Blocks<'_> {
    pub fn verify(&self, file: Data, version: Revision, row: &mut Inserted) -> Result<()> {
        let expected = &mut row.drawing;
        let (distance, slot, group) = match version {
            Revision::X17 => (119, 115, 214),
            Revision::X18 => (191, 116, 290),
            Revision::Legacy => anyhow::bail!("Unsupported CAD revision"),
        };
        let d = row
            .slots
            .checked_sub(127)
            .context("Short furniture descriptor")?;
        let k = d
            .checked_sub(distance)
            .filter(|&k| k >= 20)
            .context("Missing furniture key")?;
        ensure!(
            file.get(k - 20..k - 4) == Some(&expected.id),
            "Incorrect CAD block reference in furniture descriptor at {k}"
        );
        ensure!(
            u(file, k) == expected.key,
            "Expected furniture mesh {} at {k}, found {}",
            expected.key,
            u(file, k)
        );
        ensure!(
            u(file, row.at + slot) == expected.slot,
            "Expected furniture slot {} at {}, found {}",
            expected.slot,
            row.at + slot,
            u(file, row.at + slot)
        );
        let block = self
            .by_id
            .get(expected.id.as_slice())
            .context("Missing added furniture CAD block")?;
        let count = expected.lines.len();
        let end = group + 4 + 96 * count;
        let [width, depth, _] = expected.size;
        ensure!(
            count > 0
                && u(block, group) == count
                && block.len() == end + 49
                && dimension(block, end + 33) == depth
                && dimension(block, end + 41) == width
                && dimension(file, d) == width
                && dimension(file, d + 8) == depth,
            "Furniture CAD bounds or line count changed on export"
        );
        for (i, [[x, y], [x2, y2]]) in std::mem::take(&mut expected.lines).into_iter().enumerate() {
            let at = group + 4 + 96 * i;
            let line = &block[at..at + 96];
            let [a, b, dx, dy, len] = [50, 58, 66, 74, 82].map(|p| dimension(line, p));
            ensure!(
                line[..4] == [0xcd, 0xab, 31, 0]
                    && u(line, 4) == 92
                    && u(line, 30) == i
                    && a == x
                    && b == y
                    && len > 0.
                    && (dx.hypot(dy) - 1.).abs() < 1e-9
                    && (a + dx * len - x2).abs() < 1e-6
                    && (b + dy * len - y2).abs() < 1e-6,
                "Invalid exported furniture CAD line {}",
                i + 1
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verify_new_plan_view_separately_from_3d() -> Result<()> {
        for (version, group, k, slot) in [
            (Revision::X17, 214, 381, 115),
            (Revision::X18, 290, 309, 116),
        ] {
            // Synthetic unscaled 3-by-4 block and diagonal, D at 500.
            let mut file = vec![0; 640];
            file[slot] = 7;
            file[k - 20..k - 4].fill(0x55);
            file[k - 4..k].fill(0xff);
            file[k] = 42;
            file[500..508].copy_from_slice(&3f64.to_le_bytes());
            file[508..516].copy_from_slice(&4f64.to_le_bytes());
            let at = group + 4;
            let mut block = vec![0; at + 96 + 49];
            block[..16].fill(0x55);
            block[group] = 1;
            block[at..at + 8].copy_from_slice(&[0xcd, 0xab, 31, 0, 92, 0, 0, 0]);
            for (pos, value) in [(66, 0.6f64), (74, 0.8), (82, 5.), (129, 4.), (137, 3.)] {
                block[at + pos..at + pos + 8].copy_from_slice(&value.to_le_bytes());
            }
            let verify = |file: Data, block: Data| {
                let blocks = Blocks {
                    by_id: BTreeMap::from([(&block[..16], block)]),
                    style: &[],
                    line: &[],
                    header: 0,
                    end: 0,
                    count: 1,
                };
                let mut row = Inserted {
                    index: 0,
                    at: 0,
                    slots: 627,
                    materials: vec![1],
                    triangles: 1,
                    drawing: Expected {
                        key: 42,
                        slot: 7,
                        id: [0x55; 16],
                        size: [3., 4., 2.],
                        lines: vec![[[0., 0.], [3., 4.]]],
                    },
                };
                blocks.verify(file, version, &mut row)
            };
            verify(&file, &block)?;
            for pos in [k - 20, k, slot, 500] {
                file[pos] ^= 1;
                assert!(verify(&file, &block).is_err());
                file[pos] ^= 1;
            }
            for pos in [0, group, at + 30, at + 89, at + 129] {
                block[pos] ^= 1;
                assert!(verify(&file, &block).is_err());
                block[pos] ^= 1;
            }
            assert!(verify(&file, &block[..block.len() - 1]).is_err());
        }
        Ok(())
    }
}
