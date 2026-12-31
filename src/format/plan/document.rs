//! Bound object searches to the native stream, excluding the preview,
//! metadata pairs and the external reference table.
use super::*;
use anyhow::Context;

fn word(d: Data, at: usize, width: usize) -> Option<usize> {
    let mut bytes = [0; 8];
    bytes[..width].copy_from_slice(d.get(at..at + width)?);
    usize::try_from(u64::from_le_bytes(bytes)).ok()
}

fn stream(file: Data, revision: Revision) -> Option<(Data, Data)> {
    let width = match revision {
        Revision::Legacy => return Some((file, &[])),
        Revision::X17 => 4,
        Revision::X18 => 8,
    };
    let mut end = 6 + 6 * width;
    let mut sections = [&[][..]; 3];
    for (i, section) in sections.iter_mut().enumerate() {
        let base = 6 + i * 2 * width;
        let start = word(file, base, width)?;
        let size = word(file, base + width, width)?;
        if start < end {
            return None;
        }
        end = start.checked_add(size)?;
        *section = file.get(start..end)?;
    }
    let [body, links, _] = sections;
    (body.get(..6)? == file.get(..6)?).then_some((body, links))
}

fn objects(body: Data) -> Option<(usize, Data)> {
    fn skip(d: Data) -> Option<Data> {
        d.get(4..)?.get(u(d, 0)..)
    }
    let mut tail = skip(body.get(6..)?)?;
    let count = word(tail, 0, 4)?;
    tail = tail.get(4..)?;
    if count > tail.len() / 10 {
        return None;
    }
    for _ in 0..count {
        for _ in 0..2 {
            let (0, rest) = skip(tail)?.split_first()? else {
                return None;
            };
            tail = rest;
        }
    }
    Some((word(tail, 0, 4)?, tail.get(4..)?))
}

pub(super) fn plan(file: Data) -> Result<(Revision, Data, Data)> {
    let version = match file.get(..6) {
        Some(b"\x01\xca\x1a\x10\0\0") => Revision::X18,
        Some(b"\x01\xca\x7f\x0f\0\0") => Revision::X17,
        Some(b"\x01\xca\xa2\x09\0\0") => Revision::Legacy,
        _ => anyhow::bail!("Unsupported Chief Architect plan version"),
    };
    let (body, links) = stream(file, version).context("Invalid native section directory")?;
    let (kind, data) = objects(body).context("Invalid preview or metadata bounds")?;
    ensure!(
        kind == 1,
        "Expected a native plan, found document type {kind}"
    );
    Ok((version, data, links))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_document_body_supplies_records() {
        let fake = b"\xcd\xab\x1e\0\x08\0\0\0fake";
        for (signature, width) in [(0x101au32, 8), (0xf7f, 4), (0x9a2, 0)] {
            let mut bytes = vec![1, 202];
            bytes.extend(signature.to_le_bytes());
            let mut body = bytes.clone();
            body.extend(12u32.to_le_bytes());
            body.extend(fake);
            body.extend(1u32.to_le_bytes());
            for _ in 0..2 {
                body.extend(12u32.to_le_bytes());
                body.extend(fake);
                body.push(0);
            }
            let header = 6 + 6 * width;
            let start = header + body.len();
            let kind = body.len();
            body.extend(1u32.to_le_bytes());
            body.extend(b"real");
            if width > 0 {
                let refs = header + body.len();
                for value in [
                    header,
                    body.len(),
                    refs,
                    fake.len(),
                    refs + fake.len() + 3,
                    1,
                ] {
                    bytes.extend(&value.to_le_bytes()[..width]);
                }
                bytes.extend(body);
                bytes.extend(fake);
                bytes.extend([0; 4]);
                let mut invalid = bytes.clone();
                invalid[6 + width..6 + 2 * width].fill(255);
                assert!(plan(&invalid).is_err());
                invalid = bytes.clone();
                invalid[6 + 2 * width..6 + 3 * width].fill(0);
                assert!(plan(&invalid).is_err());
            } else {
                bytes = body;
            }
            assert_eq!(plan(&bytes).unwrap().1, b"real");
            let field = if width == 0 { kind } else { start };
            bytes[field] = 2;
            assert!(plan(&bytes).is_err());
            for i in 0..field {
                assert!(plan(&bytes[..i]).is_err());
            }
        }
    }
}
