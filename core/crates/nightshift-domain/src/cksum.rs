//! The POSIX `cksum` checksum, which names a project's scheduled entries: CRC-32 with polynomial
//! `0x04C11DB7`, most significant bit first, over the bytes and then their length, inverted.

const POLY: u32 = 0x04C1_1DB7;

fn feed(mut crc: u32, byte: u8) -> u32 {
    crc ^= u32::from(byte) << 24;
    for _ in 0..8 {
        crc = if crc & 0x8000_0000 == 0 {
            crc << 1
        } else {
            (crc << 1) ^ POLY
        };
    }
    crc
}

/// The checksum `cksum` prints for `bytes`.
#[must_use]
pub fn cksum(bytes: &[u8]) -> u32 {
    let crc = bytes.iter().fold(0, |c, b| feed(c, *b));
    // The length goes in least significant byte first, with no zero bytes after the last.
    let length = bytes.len().to_le_bytes();
    let used = length.iter().rposition(|b| *b != 0).map_or(0, |i| i + 1);
    let crc = length[..used].iter().fold(crc, |c, b| feed(c, *b));
    !crc
}

#[cfg(test)]
mod tests {
    use super::cksum;

    #[test]
    fn matches_the_posix_tool() {
        // Values `printf %s TEXT | cksum` prints.
        assert_eq!(cksum(b""), 4_294_967_295);
        assert_eq!(cksum(b"a"), 1_220_704_766);
        assert_eq!(cksum(b"/Users/me/project"), 3_444_974_216);
    }
}
