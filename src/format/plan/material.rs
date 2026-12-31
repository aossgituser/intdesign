//! Counted fields in type 57. Offsets are relative to the record marker.
use super::*;

pub(super) struct Material<'a> {
    pub id: usize,
    pub name: Data<'a>,
    pub rgb: [u8; 3],
    pub blend: bool,
    pub map: Option<Data<'a>>,
    pub ground_cover: bool,
}

fn field<'a>(data: &mut Data<'a>) -> Option<Data<'a>> {
    let (value, rest) = data.get(4..)?.split_at_checked(u(data, 0))?;
    let (0, rest) = rest.split_first()? else {
        return None;
    };
    *data = rest;
    Some(value)
}

pub(super) fn read(d: Data, version: Revision) -> Option<Material> {
    if version == Revision::Legacy {
        // Legacy materials are nested in defaults and lack the modern map table.
        let i = (64..d.len().saturating_sub(53).min(1024)).find(|&j| {
            d[j - 5] == 0 && u(d, j - 4) < 131072 && d[j + 3] == 255 && d[j + 15] <= 1
        })?;
        return Some(Material {
            id: u(d, i - 4) & 65535,
            name: d[..i - 5]
                .rsplit(|b| !b.is_ascii_graphic() && *b != b' ')
                .next()?,
            rgb: d[i..i + 3].try_into().ok()?,
            blend: false,
            map: None,
            ground_cover: false,
        });
    }
    let mut rest = d.get(8..)?;
    field(&mut rest)?; // attribution
    field(&mut rest)?; // description
    rest = rest.get(18..)?;
    let count = u(rest, 0);
    rest = rest.get(4..)?;
    if count > rest.len() / 5 {
        return None;
    }
    let mut ground_cover = false;
    for _ in 0..count {
        ground_cover |= field(&mut rest)? == b"Grass & Ground Covers";
    }
    let bytes = u(rest, 0).checked_mul(4)?;
    rest = rest.get(4..)?.get(bytes..)?.get(16..)?;
    let (1, mut rest) = rest.split_first()? else {
        return None;
    };
    let name = field(&mut rest)?;
    let id = u(rest, 0) & 65535;
    let blend = u(rest, 0) >> 16 == 1;
    let rgb = rest.get(4..7)?.try_into().ok()?;
    rest = rest.get(if version == Revision::X18 { 19.. } else { 14.. })?;
    field(&mut rest)?; // abbreviation, sometimes empty
    let map = match rest.split_first()? {
        (1, tail) => Some(tail.get(..33)?),
        (0, _) => None,
        _ => return None,
    };
    Some(Material {
        id,
        name,
        rgb,
        blend,
        map,
        ground_cover,
    })
}

pub(super) fn opacity(d: Data, version: Revision) -> Option<Data> {
    let short = match version {
        Revision::X18 => 69,
        Revision::X17 => 68,
        Revision::Legacy => return None,
    };
    [short, short + 11].into_iter().find_map(|tail| {
        let pos = d.len().checked_sub(tail)?;
        let fields = d.get(pos.checked_sub(25)?..pos)?;
        let valid = match version {
            Revision::X18 => fields[0] == 255 && f(fields, 1) == 1.,
            Revision::X17 => fields[3..9] == [0, 255, 255, 255, 255, 2],
            Revision::Legacy => false,
        };
        (valid
            && f(fields, 9) == 0.5
            && fields[24] == 1
            && d[pos + 16] == 0
            && d[pos + 17] == u8::from(tail != short))
        .then(|| &d[pos..pos + 16])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn append(buf: &mut Vec<u8>, text: &[u8]) {
        buf.extend((text.len() as u32).to_le_bytes());
        buf.extend(text);
        buf.push(0);
    }

    #[test]
    fn variable_fields_do_not_shift_paint_or_map() {
        for rev in [Revision::X17, Revision::X18] {
            let mut d = vec![0; 8];
            append(&mut d, b"source");
            append(&mut d, b"alternate name");
            d.extend([0; 18]);
            let count = d.len();
            d.extend(2u32.to_le_bytes());
            append(&mut d, b"Grass & Ground Covers");
            append(&mut d, b"tile");
            d.extend(1u32.to_le_bytes());
            d.extend(10000u32.to_le_bytes());
            d.extend([255, 136, 19, 0, 0]); // decoy inside identifier
            d.extend([0; 11]);
            d.push(1);
            append(&mut d, b"Grass");
            d.extend([12, 1, 1, 0, 46, 86, 39, 255]);
            if rev == Revision::X18 {
                d.extend([12, 24, 0, 0, 1]);
            }
            d.extend([0; 6]);
            append(&mut d, b"ABC");
            let flag = d.len();
            d.push(1);
            d.extend([42; 16]);
            d.extend([0; 17]);
            let paint = read(&d, rev).unwrap();
            assert_eq!(paint.id, 268);
            assert!(paint.ground_cover && paint.blend);
            assert_eq!(paint.name, b"Grass");
            assert_eq!(paint.rgb, [46, 86, 39]);
            assert_eq!(&paint.map.unwrap()[..16], &[42; 16]);
            for end in 0..d.len() {
                assert!(read(&d[..end], rev).is_none());
            }
            d[flag] = 0;
            assert!(read(&d, rev).unwrap().map.is_none());
            d[count..count + 4].fill(255);
            assert!(read(&d, rev).is_none());
        }
    }
}
