//! Standalone floor symbol. The offsets here describe the short, unlinked
//! form, without optional properties, attachments or user-supplied labels.
//! Start each section cleared, then set only observed nonzero defaults.
use super::*;

fn word(d: &mut [u8], p: usize, value: u32) {
    d[p..p + 4].copy_from_slice(&value.to_le_bytes());
}
fn scalar(d: &mut [u8], p: usize, value: f64) {
    d[p..p + 8].copy_from_slice(&value.to_le_bytes());
}
fn description(d: &mut [u8]) {
    word(d, 0, 1);
    word(d, 4, 11);
    d[8..19].copy_from_slice(b"description");
    word(d, 20, 23);
    d[24..47].copy_from_slice(b"%automatic_description%");
}

// Shared display settings in the 123, 109 and 114 records. X18 has two
// additional 38-byte groups before the final half-inch field.
fn display(d: &mut [u8], wide: bool, kind: u8) {
    d[0] = 1;
    for at in [1, 9] {
        scalar(d, at, if wide { 2. } else { 32. });
    }
    d[30] = kind;
    d[41] = 1;
    d[45] = 255;
    d[47] = 1;
    scalar(d, 65, 1.);
    scalar(d, 73, 1.);
    word(d, 82, u32::MAX);
    d[86] = 3;
    let mut pos = 87;
    if wide {
        for _ in 0..2 {
            d[pos + 1] = 1;
            d[pos + 10] = 2;
            word(d, pos + 14, u32::MAX);
            d[pos + 29] = 255;
            scalar(d, pos + 30, 1.);
            pos += 38;
        }
    }
    scalar(d, pos, 0.5);
}

fn style(d: &mut [u8], wide: bool) {
    d[0] = 0x42;
    word(d, 5, (-55i32) as u32);
    if wide {
        d[27] = 1;
        display(&mut d[44..], true, 23);
        for pos in [239, 292] {
            d[pos..pos + 3].fill(1);
            d[pos + 19] = 1;
            scalar(d, pos + 20, 5.);
        }
        for (i, v) in [1., 1., 0.2, 0.5].into_iter().enumerate() {
            scalar(d, 321 + i * 8, v);
        }
    }
}

// Empty property values retain the ordered key lists used by this revision.
fn properties(d: &mut [u8], wide: bool) {
    let ints: &[u8] = if wide {
        &[
            1, 2, 3, 4, 5, 6, 11, 12, 13, 14, 21, 24, 25, 26, 29, 30, 31, 32, 33, 34,
        ]
    } else {
        &[1, 2, 3, 4, 5, 6, 11, 12, 13, 14, 21, 24, 25, 26]
    };
    let flags: &[u8] = if wide {
        &[8, 16, 17, 18, 19, 20, 22, 23, 27, 28, 35]
    } else {
        &[8, 15, 16, 17, 18, 19, 20, 22, 23, 27, 28]
    };
    let mut pos = 0;
    for (keys, width) in [(ints, 8), (flags, 5), (&[0, 7, 10][..], 8), (&[9][..], 8)] {
        word(d, pos, keys.len() as u32);
        pos += 4;
        for &k in keys {
            d[pos] = k;
            pos += width;
        }
    }
    debug_assert_eq!(pos, if wide { 263 } else { 215 });
}

fn outline(d: &mut [u8], wide: bool, frame: Frame) -> Result<()> {
    d[..4].copy_from_slice(&[0xcd, 0xab, 109, 0]);
    size_record(d)?;
    d[29] = 0xfe;
    d[30..36].fill(255);
    d[39..42].fill(255);
    d[42..50].copy_from_slice(EDGE);
    d[66] = 1;
    let (base, pen, first) = if wide {
        (78, 447, 627)
    } else {
        (126, 168, 272)
    };
    style(&mut d[base..], wide);
    display(&mut d[pen..], wide, 0);
    word(d, first - 9, u32::MAX);
    d[first - 5] = 1;
    word(d, first - 4, 4);
    let (edges, [height, top]) = frame.outline();
    for (index, line) in edges.into_iter().enumerate() {
        let p = first + index * 90;
        d[p] = 31;
        d[p + 23] = 0xfe;
        word(d, p + 24, index as u32);
        d[p + 28..p + 30].fill(255);
        d[p + 33..p + 36].fill(255);
        d[p + 36..p + 44].copy_from_slice(EDGE);
        for (i, v) in line.into_iter().enumerate() {
            scalar(d, p + 44 + i * 8, v);
        }
        d[p + 85] = [1, 2, 0, 3][index];
        d[p + 88] = 0x30;
    }
    let tail = &mut d[first + 360..];
    for p in [2, 7, 9, 74, 89] {
        tail[p] = 1;
    }
    description(&mut tail[18..]);
    tail[88] = 0x80;
    scalar(tail, 90, height);
    scalar(tail, 98, top);
    tail[106] = 3;
    let end = tail.len();
    tail[end - 52] = 1;
    tail[end - 11..end - 9].fill(1);
    Ok(())
}

fn placement_options(d: &mut [u8], wide: bool, slot: u32) {
    let d = &mut d[usize::from(wide)..];
    d[..8].fill(255);
    for i in 0..10 {
        d[9 + 2 * i] = 128;
    }
    d[29] = 7;
    d[33..35].copy_from_slice(&32766u16.to_le_bytes());
    word(d, 39, slot);
    let pitch = if wide { 116 } else { 68 };
    for i in 0..3 {
        let base = 48 + pitch * i;
        if i == 2 {
            d[base + 2..base + 4].copy_from_slice(&32766u16.to_le_bytes());
        }
        for at in [0, 5, 20] {
            if i != 0 || at != 5 {
                d[base + at..base + at + 2].copy_from_slice(&32766u16.to_le_bytes());
            }
        }
        d[base + 12..base + 14].fill(255);
        d[base + 18..base + 20].fill(255);
        d[base + 62] = 31;
        if wide {
            for j in 0..3 {
                for k in [63, 68, 70] {
                    d[base + 16 * j + k] = 1;
                }
            }
        }
    }
    let end = d.len();
    // The following 16 bytes are a nullable room ID. Never inherit it
    // from a different item or assign a room by a bounding-box guess.
    d[end - 51] = 1;
    d[end - 26] = 1;
    d[end - 9] = 1;
}

pub(super) fn append(
    out: &mut Vec<u8>,
    ids: &mut Ids,
    version: Revision,
    frame: Frame,
    serial: usize,
    slot: usize,
) -> Result<usize> {
    let wide = version == Revision::X18;
    let (base, p, bounds, len, post) = if wide {
        (89, 826, 538, 1158, 535)
    } else {
        (137, 284, 393, 802, 271)
    };
    let start = out.len();
    out.resize(start + p + bounds + len + post, 0);
    let row = &mut out[start..];
    row[..4].copy_from_slice(&[0xcd, 0xab, 123, 0]);
    row[8..24].copy_from_slice(&ids.guid());
    word(row, 25, u32::try_from(serial)?);
    row[29] = 0xfe;
    style(&mut row[base..], wide);
    let at = base + if wide { 353 } else { 26 };
    description(&mut row[at..]);
    row[at + 52] = 1;
    row[at + 57] = 1;
    if wide {
        row[at + 58] = 1;
        properties(&mut row[at + 59..], true);
        row[at + 322] = 1;
    } else {
        row[at + 59] = 1;
    }
    row[p - 35..p - 32].copy_from_slice(&[1, 0, 6]);
    scalar(row, p - 32, 16.);
    scalar(row, p - 24, 6.);
    frame.write_furniture(&mut row[p..])?;
    let child = p + bounds;
    placement_options(&mut row[p + 76..child], wide, u32::try_from(slot)?);
    row[child - 8..child].copy_from_slice(&ids.handle());
    outline(&mut row[child..child + len], wide, frame)?;
    let tail = &mut row[child + len..];
    for pos in [9, 11, 47, 53] {
        tail[pos..pos + 2].copy_from_slice(&32766u16.to_le_bytes());
    }
    word(tail, 63, u32::MAX);
    word(tail, 71, (-55i32) as u32);
    display(&mut tail[91..], wide, 13);
    if wide {
        display(&mut tail[278..], true, 13);
        tail[449] = 1;
        tail[452] = 192;
        tail[453] = 128;
    } else {
        tail[189] = 192;
    }
    tail[post - 81] = 1;
    for i in [77, 33] {
        scalar(tail, post - i, 0.0625);
    }
    for i in [25, 17, 9] {
        scalar(tail, post - i, 0.75);
    }
    tail[post - 1] = 1;
    Ok(start + p)
}

pub(super) fn options(
    out: &mut Vec<u8>,
    ids: &mut Ids,
    version: Revision,
    cad: [u8; 16],
    key: usize,
) -> Result<()> {
    let wide = version == Revision::X18;
    let (len, reference) = if wide { (574, 383) } else { (469, 350) };
    let start = out.len();
    out.resize(start + len, 0);
    let d = &mut out[start..];
    d[38..54].copy_from_slice(&ids.guid());
    d[54..56].fill(1);
    d[60..62].fill(1);
    properties(&mut d[62..], wide);
    if !wide {
        d[286] = 2;
    }
    d[reference - 24] = 1;
    d[reference - 20..reference - 4].copy_from_slice(&cad);
    word(d, reference - 4, u32::MAX);
    word(d, reference, u32::try_from(key)?);
    display(&mut d[reference + if wide { 20 } else { 24 }..], wide, 17);
    Ok(())
}
