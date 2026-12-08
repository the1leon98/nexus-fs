//! Decoding of text files that are read in parts.

use nexus_protocol::{ContentEncoding, ErrorCode, NexusError, ReadEncoding};

use crate::base64;
use crate::error::Result;

const UTF8_BOM: &[u8] = &[0xEF, 0xBB, 0xBF];
/// Longest character in bytes. Smaller parts could end up without a single complete character.
pub(super) const MAX_CHARACTER: u64 = 4;

/// Part of a file.
pub(super) struct Part<'a> {
    pub bytes: &'a [u8],
    /// Position of the part in the file.
    pub offset: u64,
    /// Whether the file ends with this part.
    pub is_last: bool,
    /// First bytes of the file, where a byte order mark can be.
    pub head: &'a [u8],
}

/// A decoded part.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Decoded {
    pub content: String,
    pub encoding: ContentEncoding,
    /// Number of bytes that were decoded. A character that is cut off at the end is left for the
    /// next part.
    pub consumed: usize,
}

pub(super) fn decode(part: &Part<'_>, encoding: ReadEncoding) -> Result<Decoded> {
    match (encoding, part.head) {
        (ReadEncoding::Base64, _) => Ok(Decoded {
            content: base64::encode(part.bytes),
            encoding: ContentEncoding::Base64,
            consumed: part.bytes.len(),
        }),
        (ReadEncoding::Auto, [0xFF, 0xFE, ..]) => {
            utf16(part, ContentEncoding::Utf16le, u16::from_le_bytes).and_then(without_nul)
        }
        (ReadEncoding::Auto, [0xFE, 0xFF, ..]) => {
            utf16(part, ContentEncoding::Utf16be, u16::from_be_bytes).and_then(without_nul)
        }
        (ReadEncoding::Auto, _) => utf8(part).and_then(without_nul),
        (ReadEncoding::Utf8, _) => utf8(part),
    }
}

fn utf8(part: &Part<'_>) -> Result<Decoded> {
    if part.offset > 0 && matches!(part.bytes.first(), Some(0x80..=0xBF)) {
        return Err(inside_character());
    }
    let text = match str::from_utf8(part.bytes) {
        Ok(text) => text,
        // Without a length, the text ends in the middle of a character.
        Err(error) if error.error_len().is_none() && !part.is_last => {
            str::from_utf8(&part.bytes[..error.valid_up_to()]).map_err(|_| binary())?
        }
        Err(_) => return Err(binary()),
    };
    let has_mark = part.offset == 0 && part.bytes.starts_with(UTF8_BOM);
    Ok(Decoded {
        content: if has_mark {
            &text['\u{FEFF}'.len_utf8()..]
        } else {
            text
        }
        .to_owned(),
        encoding: ContentEncoding::Utf8,
        consumed: text.len(),
    })
}

fn utf16(part: &Part<'_>, encoding: ContentEncoding, unit: fn([u8; 2]) -> u16) -> Result<Decoded> {
    if !part.offset.is_multiple_of(2) {
        return Err(inside_character());
    }
    let (pairs, rest) = part.bytes.as_chunks::<2>();
    if part.is_last && !rest.is_empty() {
        return Err(binary());
    }
    let mut units: Vec<u16> = pairs.iter().copied().map(unit).collect();
    if part.offset > 0 && matches!(units.first(), Some(0xDC00..=0xDFFF)) {
        return Err(inside_character());
    }
    if !part.is_last && matches!(units.last(), Some(0xD800..=0xDBFF)) {
        units.pop();
    }
    let consumed = units.len() * 2;
    let start = usize::from(part.offset == 0 && !units.is_empty());
    Ok(Decoded {
        content: String::from_utf16(&units[start..]).map_err(|_| binary())?,
        encoding,
        consumed,
    })
}

/// Text files do not contain NUL, but many binary files do.
fn without_nul(decoded: Decoded) -> Result<Decoded> {
    if decoded.content.contains('\0') {
        Err(binary())
    } else {
        Ok(decoded)
    }
}

fn binary() -> NexusError {
    NexusError::new(ErrorCode::BinaryContent, "The file is not a text file")
}

fn inside_character() -> NexusError {
    NexusError::new(
        ErrorCode::InvalidArgument,
        "The offset is in the middle of a character",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "aä€😀\r\nz";

    fn le(text: &str) -> Vec<u8> {
        let units = std::iter::once(0xFEFF).chain(text.encode_utf16());
        units.flat_map(u16::to_le_bytes).collect()
    }

    fn be(text: &str) -> Vec<u8> {
        let units = std::iter::once(0xFEFF).chain(text.encode_utf16());
        units.flat_map(u16::to_be_bytes).collect()
    }

    fn part(file: &[u8], offset: usize, length: usize) -> Part<'_> {
        let end = (offset + length).min(file.len());
        Part {
            bytes: &file[offset..end],
            offset: offset as u64,
            is_last: end == file.len(),
            head: &file[..file.len().min(2)],
        }
    }

    fn whole(file: &[u8], encoding: ReadEncoding) -> Result<Decoded> {
        decode(&part(file, 0, file.len()), encoding)
    }

    #[test]
    fn parts_of_any_size_add_up_to_the_text() {
        let with_mark = [UTF8_BOM, TEXT.as_bytes()].concat();
        for (file, encoding) in [
            (TEXT.as_bytes().to_vec(), ContentEncoding::Utf8),
            (with_mark, ContentEncoding::Utf8),
            (le(TEXT), ContentEncoding::Utf16le),
            (be(TEXT), ContentEncoding::Utf16be),
        ] {
            for length in 4..=file.len() {
                let (mut offset, mut text) = (0, String::new());
                while offset < file.len() {
                    let decoded = decode(&part(&file, offset, length), ReadEncoding::Auto).unwrap();
                    assert_eq!(decoded.encoding, encoding);
                    assert!(decoded.consumed > 0);
                    offset += decoded.consumed;
                    text += &decoded.content;
                }
                assert_eq!(text, TEXT, "{encoding:?} in parts of {length}");
            }
        }
    }

    #[test]
    fn binary_files_are_recognized() {
        let lone_surrogate = [0xFF, 0xFE, 0x00, 0xD8];
        for file in [
            &b"a\0b"[..],
            b"\x89PNG\r\n",
            b"cut off \xE2\x82",
            b"\xFF\xFEa",
            &lone_surrogate,
            b"\xFF\xFE\0\0",
        ] {
            let error = whole(file, ReadEncoding::Auto).unwrap_err();
            assert_eq!(error.code, ErrorCode::BinaryContent, "{file:?}");
            let decoded = whole(file, ReadEncoding::Base64).unwrap();
            assert_eq!(base64::decode(&decoded.content).as_deref(), Some(file));
        }
        assert_eq!(whole(b"a\0b", ReadEncoding::Utf8).unwrap().content, "a\0b");
        assert!(whole(&le("a"), ReadEncoding::Utf8).is_err());
    }

    #[test]
    fn empty_files_are_text() {
        assert_eq!(whole(b"", ReadEncoding::Auto).unwrap().content, "");
        assert_eq!(whole(UTF8_BOM, ReadEncoding::Auto).unwrap().content, "");
        assert_eq!(whole(&le(""), ReadEncoding::Auto).unwrap().content, "");
    }

    #[test]
    fn offsets_inside_a_character_are_rejected() {
        let smile = le("😀");
        for (file, offset) in [("ä".as_bytes(), 1), (&smile, 3), (&smile, 4)] {
            let error = decode(&part(file, offset, 4), ReadEncoding::Auto).unwrap_err();
            assert_eq!(error.code, ErrorCode::InvalidArgument, "{offset}");
        }
    }
}
