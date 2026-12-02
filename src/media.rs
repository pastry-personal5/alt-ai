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

#[cfg(test)]
pub(crate) const RED_PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 32, 0, 0, 0, 32, 8, 2,
    0, 0, 0, 252, 24, 237, 163, 0, 0, 0, 40, 73, 68, 65, 84, 120, 156, 237, 205, 177, 13, 0, 0, 12,
    194, 48, 254, 127, 186, 125, 2, 54, 75, 153, 227, 92, 50, 109, 123, 7, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 197, 30, 50, 195, 252, 46, 60, 190, 144, 144, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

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
}
