//! Base64 with the standard alphabet and padding (RFC 4648, section 4).

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub(crate) fn encode(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let byte = |index: usize| chunk.get(index).copied().unwrap_or(0);
        let group = u32::from_be_bytes([0, byte(0), byte(1), byte(2)]);
        for position in 0..4 {
            // One byte needs two characters, two bytes need three.
            if position <= chunk.len() {
                let index = (group >> (18 - 6 * position)) & 63;
                text.push(char::from(ALPHABET[index as usize]));
            } else {
                text.push('=');
            }
        }
    }
    text
}

/// Returns `None` for everything that [`encode`] would not produce.
pub(crate) fn decode(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len() / 4 * 3);
    for chunk in text.as_bytes().chunks(4) {
        let used = chunk.iter().position(|c| *c == b'=').unwrap_or(4);
        if chunk.len() != 4 || used < 2 || chunk[used..].iter().any(|c| *c != b'=') {
            return None;
        }
        let mut group = 0;
        for character in &chunk[..used] {
            let index = ALPHABET.iter().position(|c| c == character)?;
            group = (group << 6) | u32::try_from(index).ok()?;
        }
        group <<= 6 * (4 - used);
        bytes.extend_from_slice(&group.to_be_bytes()[1..used]);
    }
    // Rejects padding in the middle and unused bits that are not zero.
    (encode(&bytes) == text).then_some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_vectors_of_the_rfc() {
        for (bytes, text) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(encode(bytes.as_bytes()), text);
            assert_eq!(decode(text).as_deref(), Some(bytes.as_bytes()));
        }
        assert_eq!(encode(&[0xFB, 0xFF, 0xFE]), "+//+");
    }

    #[test]
    fn every_byte_survives_a_round_trip() {
        let bytes: Vec<u8> = (0..=255).collect();
        for start in 0..4 {
            assert_eq!(
                decode(&encode(&bytes[start..])).as_deref(),
                Some(&bytes[start..])
            );
        }
    }

    #[test]
    fn invalid_text_is_rejected() {
        for text in [
            "Z", "Zg", "Zg=", "Z===", "====", "Zh==", "Zg==Zg==", "Zm9 ", "Zm9-", "Zgä",
        ] {
            assert_eq!(decode(text), None, "{text}");
        }
    }
}
