//! Type 23 at document scope defines room types. On a floor the record
//! has its own name and can reference a type through a second identifier.
use super::*;

pub(super) type Names<'a> = std::collections::HashMap<&'a [u8], &'a str>;

// These voids can have an outline on an otherwise unoccupied storey.
pub(super) fn has_floor(name: &str) -> bool {
    !["Attic", "Mechanical Chase", "Open Below"]
        .iter()
        .any(|label| name.trim().eq_ignore_ascii_case(label))
}

fn skip_properties(d: Data, mut p: usize, version: Revision) -> Option<usize> {
    let (int_keys, bool_keys): (&[usize], &[usize]) = match version {
        Revision::X17 => (
            &[1, 2, 3, 4, 5, 6, 11, 12, 13, 14, 21, 24, 25, 26],
            &[8, 15, 16, 17, 18, 19, 20, 22, 23, 27, 28],
        ),
        Revision::X18 => (
            &[
                1, 2, 3, 4, 5, 6, 11, 12, 13, 14, 21, 24, 25, 26, 29, 30, 31, 32, 33, 34,
            ],
            &[8, 16, 17, 18, 19, 20, 22, 23, 27, 28, 35],
        ),
        Revision::Legacy => return None,
    };
    for (keys, width) in [
        (int_keys, 4),
        (bool_keys, 1),
        (&[0, 7, 10][..], 0),
        (&[9][..], 16),
    ] {
        if u(d, p) != keys.len() {
            return None;
        }
        p += 4;
        for &key in keys {
            if u(d, p) != key {
                return None;
            }
            p += 4;
            match width {
                0 => {
                    let n = u(d, p);
                    p += 4;
                    for _ in 0..n {
                        let end = (p + 4).checked_add(u(d, p))?;
                        if *d.get(end)? != 0 || *d.get(end + 1)? > 1 {
                            return None;
                        }
                        p = end + 2;
                    }
                }
                16 => {
                    p = (p + 4).checked_add(u(d, p).checked_mul(16)?)?;
                }
                _ => p += width,
            }
            d.get(..p)?;
        }
    }
    Some(p)
}

pub(super) fn label(d: Data<'_>, version: Revision, placed: bool) -> Option<(&str, usize)> {
    let count = if placed { u(d, 35) } else { 0 };
    let flag = 40usize.checked_add(count.checked_mul(21)?)?;
    let p = match d.get(flag)? {
        0 => flag + 1,
        1 => skip_properties(d, flag + 1, version)?,
        _ => return None,
    };
    if d.get(p..p + 9)? != [1, 0, 0, 0, 0, 0, 0, 0, 0] {
        return None;
    }
    let name = if placed && u(d, p + 9) == 0 {
        ""
    } else {
        string(d.get(p + 9..)?)?
    };
    let end = p + 13 + name.len();
    if *d.get(end)? != 0 || *d.get(end + 1)? > 1 {
        return None;
    }
    Some((name, end + 2))
}

pub(super) fn types(plan: Data, version: Revision) -> Names {
    let mut names = Names::new();
    for (tag, d) in records(plan) {
        if tag == 23
            && let Some((name, at)) = label(d, version, false)
            && name != "Default"
            && let Some(id) = d.get(at..at + 16)
        {
            names.entry(id).or_insert(name);
        }
    }
    names
}

// Placed rooms have their own key at +8. The later reference after
// the label points to a definition and survives custom room names.
pub(super) fn open_below<'a>(d: Data<'a>, types: &Names, version: Revision) -> Option<Data<'a>> {
    if version == Revision::Legacy {
        return None;
    }
    let (_, id) = label(d, version, true)?;
    if d.get(id + 17) == Some(&1) && types.get(d.get(id + 18..id + 34)?) == Some(&"Open Below") {
        d.get(8..24)
    } else {
        None
    }
}

pub(super) struct Bounds<'a> {
    pub center: Vec2,
    pub size: Vec2,
    offset: usize,
    name: Option<&'a str>,
    kind: Option<Data<'a>>,
}

pub(super) fn bounds(d: Data, version: Revision) -> Option<Bounds> {
    let (offset, name, kind) = if version == Revision::Legacy {
        let p = [8f64, 128.]
            .into_iter()
            .find_map(|v| memmem::find(d, &v.to_le_bytes().repeat(2)))?
            .checked_sub(67)?;
        (p, None, None)
    } else {
        let (name, id) = label(d, version, true)?;
        let pos = id + 18;
        let kind = match d.get(pos - 1)? {
            0 => None,
            1 => Some(d.get(pos..pos + 16)?),
            _ => return None,
        };
        (
            pos + 16 + kind.map_or(0, |v| v.len()),
            (!name.is_empty() && name != "Default").then_some(name),
            kind,
        )
    };
    let size = point(d, offset);
    let center = point(d, offset + 16);
    if !(size.x > 10. && size.y > 10. && size.magnitude() < 3000. && center.magnitude() < 1e6) {
        return None;
    }
    Some(Bounds {
        center,
        size,
        offset,
        name,
        kind,
    })
}

pub(super) fn read(d: Data, z: f32, types: &Names, version: Revision) -> Option<Room> {
    let b = bounds(d, version)?;
    let name = memmem::find_iter(d, b"\xfd\xff\x01")
        .filter_map(|p| string(d.get(p + 36..)?))
        .next()
        .or_else(|| string(d.get(b.offset + 321..)?))
        .or(b.name)
        .or_else(|| types.get(b.kind?).copied())?;
    if name == "Living Area" {
        return None;
    }
    Some(Room {
        name: name.into(),
        center: world(b.center, z + 60.),
        extent: [b.size.x * 0.0254, b.size.y * 0.0254],
        size: b.size.magnitude() * 0.0254,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_definition_and_linked_room_with_unusual_defaults() {
        let mut r = vec![0; 41];
        r.extend([1, 0, 0, 0, 0, 0, 0, 0, 0]);
        r.extend(6u32.to_le_bytes());
        r.extend(b"Studio\0\0");
        r.extend([7; 16]);
        r[..4].copy_from_slice(b"\xcd\xab\x17\0");
        let length = r.len() as u32 - 4;
        r[4..8].copy_from_slice(&length.to_le_bytes());
        let names = types(&r, Revision::X17);
        let mut room = vec![0; 62];
        room[35] = 1;
        room.extend([1, 0, 0, 0, 0, 0, 0, 0, 0]);
        room.extend(7u32.to_le_bytes());
        room.extend(b"Default\0\0");
        room.extend([0; 17]);
        room.push(1);
        room.extend([7; 16]);
        room.extend([0; 16]);
        for v in [281f64, 260.5, -61., -332.] {
            room.extend(v.to_le_bytes());
        }
        room.extend([0; 35]);
        room.extend(32f64.to_le_bytes().repeat(2));
        let mut opening_types = names.clone();
        opening_types.insert(&[7; 16], "Open Below");
        assert_eq!(
            open_below(&room, &opening_types, Revision::X17),
            Some(&room[8..24])
        );
        assert!(open_below(&room, &names, Revision::X17).is_none());
        let found = read(&room, 0., &names, Revision::X17).unwrap();
        assert_eq!(found.name, "Studio");
        assert_eq!(found.extent, [281. * 0.0254, 260.5 * 0.0254]);
        assert_eq!(found.center, world(vec2(-61., -332.), 60.));
        for i in 0..room.len() {
            let _ = bounds(&room[..i], Revision::X17);
        }
        room[71..75].copy_from_slice(&0u32.to_le_bytes());
        room.drain(75..82);
        assert_eq!(
            read(&room, 0., &names, Revision::X17).unwrap().name,
            "Studio"
        );
        room[61] = 1;
        assert!(bounds(&room, Revision::X17).is_none());
    }
}
