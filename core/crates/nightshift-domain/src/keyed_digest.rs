//! HMAC-SHA-256: proof that somebody holds a key, which does not show the key.

use sha2::{Digest, Sha256};

const BLOCK: usize = 64;
const INNER: u8 = 0x36;
const OUTER: u8 = 0x5c;

/// The digest of `message` under `key`, in lower-case hex.
#[must_use]
pub fn hex(key: &[u8], message: &[u8]) -> String {
    let mut block = [0_u8; BLOCK];
    if key.len() > BLOCK {
        let short = Sha256::digest(key);
        block[..short.len()].copy_from_slice(&short);
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let pad = |with: u8| block.map(|b| b ^ with);
    let inner = Sha256::new()
        .chain_update(pad(INNER))
        .chain_update(message)
        .finalize();
    let outer = Sha256::new()
        .chain_update(pad(OUTER))
        .chain_update(inner)
        .finalize();
    outer
        .iter()
        .flat_map(|b| [b >> 4, b & 0xf])
        .filter_map(|digit| char::from_digit(u32::from(digit), 16))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::hex;

    /// Test cases 2 and 6 of RFC 4231.
    #[test]
    fn the_published_examples_come_out() {
        assert_eq!(
            hex(b"Jefe", b"what do ya want for nothing?"),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        assert_eq!(
            hex(
                &[0xaa; 131],
                b"Test Using Larger Than Block-Size Key - Hash Key First"
            ),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
    }
}
