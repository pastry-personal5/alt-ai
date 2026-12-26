//! Inline binary encoding for connectors with verified image input.

pub(crate) fn is_png(media_type: &str, bytes: &[u8]) -> bool {
    let Some(mut chunks) = bytes.strip_prefix(b"\x89PNG\r\n\x1a\n") else {
        return false;
    };
    if media_type != "image/png"
        || !chunks.starts_with(b"\x00\x00\x00\x0dIHDR")
        || !chunks.get(8..16).is_some_and(|dimensions| {
            dimensions
                .as_chunks::<4>()
                .0
                .iter()
                .all(|dimension| *dimension != [0; 4] && dimension[0] < 128)
        })
    {
        return false;
    }
    // Check the container boundaries without decoding compressed pixels.
    let mut image_data = false;
    while let Some((header, remainder)) = chunks.split_first_chunk::<8>() {
        let length = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
        let kind = &header[4..];
        if length > remainder.len().saturating_sub(4) || remainder.len() < 4 {
            return false;
        }
        chunks = &remainder[length + 4..];
        if kind == b"IEND" {
            return length == 0 && image_data && chunks.is_empty();
        }
        image_data |= kind == b"IDAT" && length > 0;
    }
    false
}

/// A minimal VP8L container for shape inspection. Its pixels are not decoded.
pub(crate) const PLACEHOLDER_WEBP: &[u8] = b"RIFF\x12\0\0\0WEBPVP8L\x06\0\0\0\x2f\0\0\0\0\0";

/// Checks simple opaque WebP framing without decoding compressed pixels.
pub(crate) fn is_webp(media_type: &str, bytes: &[u8]) -> bool {
    let Some((header, payload)) = bytes.split_first_chunk::<20>() else {
        return false;
    };
    let riff_size = u32::from_le_bytes(header[4..8].try_into().unwrap()) as usize;
    if media_type != "image/webp"
        || &header[..4] != b"RIFF"
        || &header[8..12] != b"WEBP"
        || riff_size != bytes.len() - 8
    {
        return false;
    }
    let length = u32::from_le_bytes(header[16..20].try_into().unwrap()) as usize;
    let Some((data, padding)) = payload.split_at_checked(length) else {
        return false;
    };
    if padding
        != if length.is_multiple_of(2) {
            &[][..]
        } else {
            &[0]
        }
    {
        return false;
    }
    match &header[12..16] {
        b"VP8 " => {
            data.len() > 10
                && data[0] & 1 == 0
                && data[3..6] == [0x9d, 0x01, 0x2a]
                && u16::from_le_bytes([data[6], data[7]]) & 0x3fff != 0
                && u16::from_le_bytes([data[8], data[9]]) & 0x3fff != 0
        }
        // The high nibble carries the alpha hint and bitstream version.
        b"VP8L" => data.len() > 5 && data[0] == 0x2f && data[4] & 0xf0 == 0,
        _ => false,
    }
}

/// The smallest container accepted by [`is_heif`]. Its one `mdat` byte is not image data.
pub(crate) const PLACEHOLDER_HEIF: &[u8] = b"\0\0\0\x14ftypavif\0\0\0\0mif1\
\0\0\0\x3dmeta\0\0\0\0\
\0\0\0\x0epitm\0\0\0\0\0\x01\
\0\0\0\x23iinf\0\0\0\0\0\x01\
\0\0\0\x15infe\x02\0\0\0\0\x01\0\0av01\0\
\0\0\0\x09mdat\0";

/// Splits one ISO base media box into its type, body, and the bytes after it.
fn split_box(bytes: &[u8]) -> Option<(&[u8], &[u8], &[u8])> {
    let size = u32::from_be_bytes(bytes.get(..4)?.try_into().ok()?) as usize;
    let kind = bytes.get(4..8)?;
    let (header, size) = match size {
        // shortcut: size 0 (box runs to end of file) is rejected; libheif doesn't write it.
        0 => return None,
        1 => (
            16,
            usize::try_from(u64::from_be_bytes(bytes.get(8..16)?.try_into().ok()?)).ok()?,
        ),
        size => (8, size),
    };
    let body = bytes.get(header..size)?;
    Some((kind, body, &bytes[size..]))
}

/// Checks an AVIF-branded, `mif1`-compatible HEIF whose primary item is AV1.
pub(crate) fn is_heif(media_type: &str, bytes: &[u8]) -> bool {
    if media_type != "image/heif" {
        return false;
    }
    let Some((b"ftyp", ftyp, mut rest)) = split_box(bytes) else {
        return false;
    };
    if ftyp.len() < 8 || ftyp.len() % 4 != 0 || &ftyp[..4] != b"avif" {
        return false;
    }
    if !ftyp[8..].chunks(4).any(|brand| brand == b"mif1") {
        return false;
    }
    let (mut meta, mut mdat) = (None, false);
    while !rest.is_empty() {
        let Some((kind, body, after)) = split_box(rest) else {
            return false;
        };
        match kind {
            b"meta" if meta.is_none() => meta = Some(body),
            b"meta" => return false,
            b"mdat" => mdat |= !body.is_empty(),
            _ => {}
        }
        rest = after;
    }
    mdat && meta.and_then(primary_item_type) == Some(b"av01".as_slice())
}

/// Walk both boxes to the end, even when the primary entry appears first.
fn primary_item_type(meta: &[u8]) -> Option<&[u8]> {
    let mut rest = meta.get(4..)?;
    let mut primary = None;
    let mut items = None;
    while !rest.is_empty() {
        let (kind, body, after) = split_box(rest)?;
        rest = after;
        match kind {
            b"pitm" if primary.is_none() => {
                primary = Some(match body.first()? {
                    0 => u16::from_be_bytes(body.get(4..)?.try_into().ok()?) as u32,
                    1 => u32::from_be_bytes(body.get(4..)?.try_into().ok()?),
                    _ => return None,
                });
            }
            b"iinf" if items.is_none() => items = Some(body),
            b"pitm" | b"iinf" => return None,
            _ => {}
        }
    }
    let primary = primary?;
    let items = items?;
    let (count, mut rest) = match items.first()? {
        0 => (
            u16::from_be_bytes(items.get(4..6)?.try_into().ok()?) as u32,
            &items[6..],
        ),
        1 => (
            u32::from_be_bytes(items.get(4..8)?.try_into().ok()?),
            &items[8..],
        ),
        _ => return None,
    };
    let mut item_type = None;
    for _ in 0..count {
        let (b"infe", entry, after) = split_box(rest)? else {
            return None;
        };
        rest = after;
        let (id, at) = match entry.first()? {
            2 => (
                u16::from_be_bytes(entry.get(4..6)?.try_into().ok()?) as u32,
                8,
            ),
            3 => (u32::from_be_bytes(entry.get(4..8)?.try_into().ok()?), 10),
            _ => continue,
        };
        let kind = entry.get(at..at + 4)?;
        if id == primary && item_type.replace(kind).is_some() {
            return None;
        }
    }
    item_type.filter(|_| rest.is_empty())
}

pub(crate) fn base64(bytes: &[u8]) -> String {
    const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut encoded = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let first = chunk[0];
        let second = chunk.get(1).copied().unwrap_or(0);
        let third = chunk.get(2).copied().unwrap_or(0);
        encoded.push(BASE64[(first >> 2) as usize] as char);
        encoded.push(BASE64[((first & 3) << 4 | second >> 4) as usize] as char);
        encoded.push(if chunk.len() >= 2 {
            BASE64[((second & 15) << 2 | third >> 6) as usize] as char
        } else {
            '='
        });
        encoded.push(if chunk.len() == 3 {
            BASE64[(third & 63) as usize] as char
        } else {
            '='
        });
    }
    encoded
}

/// A 32 by 32 red square, also used where a check needs any valid PNG.
pub(crate) const RED_PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 32, 0, 0, 0, 32, 8, 2,
    0, 0, 0, 252, 24, 237, 163, 0, 0, 0, 40, 73, 68, 65, 84, 120, 156, 237, 205, 177, 13, 0, 0, 12,
    194, 48, 254, 127, 186, 125, 2, 54, 75, 153, 227, 92, 50, 109, 123, 7, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 197, 30, 50, 195, 252, 46, 60, 190, 144, 144, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

/// The smallest container accepted by [`is_jpeg`]. It decodes to nothing useful.
pub(crate) const PLACEHOLDER_JPEG: &[u8] = &[
    0xff, 0xd8, 0xff, 0xc0, 0, 11, 8, 0, 1, 0, 1, 1, 1, 0x11, 0, 0xff, 0xda, 0, 8, 1, 1, 0, 0, 63,
    0, 0, 0xff, 0xd9,
];

/// Checks JPEG container framing without decoding compressed pixels.
pub(crate) fn is_jpeg(media_type: &str, bytes: &[u8]) -> bool {
    let Some(mut remaining) = bytes.strip_prefix(b"\xff\xd8") else {
        return false;
    };
    if media_type != "image/jpeg" {
        return false;
    }
    let mut frame = false;
    let mut scan = false;
    while let Some(markers) = remaining.strip_prefix(&[0xff]) {
        let Some(marker_at) = markers.iter().position(|byte| *byte != 0xff) else {
            return false;
        };
        let (marker, rest) = markers[marker_at..].split_first().unwrap();
        if *marker == 0xd9 {
            return frame && scan && rest.is_empty();
        }
        if matches!(marker, 0x00 | 0x01 | 0xd0..=0xd8) {
            return false;
        }
        let Some(length) = rest.first_chunk::<2>().copied().map(u16::from_be_bytes) else {
            return false;
        };
        let Some((segment, next)) = rest.split_at_checked(usize::from(length)) else {
            return false;
        };
        if segment.len() < 2 {
            return false;
        }
        remaining = next;
        match marker {
            0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => {
                if segment.len() < 11
                    || segment[3..5] == [0, 0]
                    || segment[5..7] == [0, 0]
                    || segment[7] == 0
                    || segment.len() != 8 + usize::from(segment[7]) * 3
                {
                    return false;
                }
                frame = true;
            }
            0xda => {
                if !frame
                    || segment.len() < 8
                    || segment[2] == 0
                    || segment.len() != 6 + usize::from(segment[2]) * 2
                {
                    return false;
                }
                let Some(end) = jpeg_scan_end(remaining) else {
                    return false;
                };
                remaining = &remaining[end..];
                scan = true;
            }
            _ => {}
        }
    }
    false
}

fn jpeg_scan_end(bytes: &[u8]) -> Option<usize> {
    let mut remaining = bytes;
    loop {
        let offset = remaining.iter().position(|byte| *byte == 0xff)?;
        let marker = remaining[offset..].iter().position(|byte| *byte != 0xff)?;
        let code = remaining[offset + marker];
        if !matches!(code, 0 | 0xd0..=0xd7) {
            let scan_length = bytes.len() - remaining.len() + offset;
            return (scan_length != 0).then_some(scan_length);
        }
        remaining = &remaining[offset + marker + 1..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_incomplete_or_mislabeled_png_containers() {
        assert!(is_png("image/png", RED_PNG));
        assert!(!is_png("image/jpeg", RED_PNG));
        for end in 0..RED_PNG.len() {
            assert!(!is_png("image/png", &RED_PNG[..end]));
        }
        let mut malformed = RED_PNG.to_vec();
        malformed[16..20].fill(0);
        assert!(!is_png("image/png", &malformed));
    }

    #[test]
    fn accepts_simple_opaque_webp_stills() {
        for bytes in [
            include_bytes!("../tests/fixtures/ollama/red-circle.webp").as_slice(),
            include_bytes!("../tests/fixtures/ollama/blue-squares.webp").as_slice(),
        ] {
            assert!(is_webp("image/webp", bytes));
            assert!(!is_webp("image/png", bytes));
            for end in 0..bytes.len() {
                assert!(!is_webp("image/webp", &bytes[..end]));
            }
            let mut extended = bytes.to_vec();
            extended[12..16].copy_from_slice(b"VP8X");
            assert!(!is_webp("image/webp", &extended));
        }
        let mut alpha = PLACEHOLDER_WEBP.to_vec();
        alpha[24] = 0x10;
        assert!(!is_webp("image/webp", &alpha));
    }

    #[test]
    fn heif_rejects_inconsistent_or_truncated_item_tables() {
        let valid = PLACEHOLDER_HEIF;
        let at = |kind: &[u8]| valid.windows(4).position(|bytes| bytes == kind).unwrap();
        let mut wrong_count = valid.to_vec();
        wrong_count[at(b"iinf") + 9] = 2;
        assert!(!is_heif("image/heif", &wrong_count));

        // The outer boxes still fit. The final child header does not.
        for inside_table in [false, true] {
            let mut truncated = valid.to_vec();
            truncated[at(b"meta") - 1] += 1;
            if inside_table {
                truncated[at(b"iinf") - 1] += 1;
            }
            truncated.insert(at(b"mdat") - 4, 0);
            assert!(!is_heif("image/heif", &truncated));
        }
    }

    #[test]
    fn accepts_only_complete_av1_heif() {
        for bytes in [
            include_bytes!("../tests/fixtures/omlx/red-circle.heif").as_slice(),
            include_bytes!("../tests/fixtures/omlx/blue-squares.heif").as_slice(),
            PLACEHOLDER_HEIF,
        ] {
            assert!(is_heif("image/heif", bytes));
            assert!(!is_heif("image/heic", bytes));
            assert!(!is_heif("image/avif", bytes));
            for end in 0..bytes.len() {
                assert!(!is_heif("image/heif", &bytes[..end]));
            }
            let mut trailing = bytes.to_vec();
            trailing.push(0);
            assert!(!is_heif("image/heif", &trailing));
        }
        let replace = |from: &[u8], to: &[u8]| {
            let mut bytes = PLACEHOLDER_HEIF.to_vec();
            let at = bytes.windows(4).position(|window| window == from).unwrap();
            bytes[at..at + 4].copy_from_slice(to);
            bytes
        };
        // HEVC primary item, HEIC brand, missing mif1, and another primary item.
        assert!(!is_heif("image/heif", &replace(b"av01", b"hvc1")));
        assert!(!is_heif("image/heif", &replace(b"avif", b"heic")));
        assert!(!is_heif("image/heif", &replace(b"mif1", b"miaf")));
        let mut other = PLACEHOLDER_HEIF.to_vec();
        other[45] = 2;
        assert!(!is_heif("image/heif", &other));
        // An empty media data box carries no image.
        let mut empty = PLACEHOLDER_HEIF[..PLACEHOLDER_HEIF.len() - 1].to_vec();
        let size = empty.len() - 5;
        empty[size] = 8;
        assert!(!is_heif("image/heif", &empty));
    }
}
