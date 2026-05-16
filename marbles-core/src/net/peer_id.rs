//! Short, human-readable peer IDs for the QR-code handoff.
//!
//! Six base32 characters → ~30 bits of entropy. Collisions are vanishingly
//! unlikely against peerjs's public cloud over a session lifetime. Keep the
//! ID short so the QR stays small and easy to scan from a phone.

use rand::Rng;

const ALPHABET: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";

/// Generate a fresh peer ID like `mqz4xp`. The prefix `mb-` makes it
/// obvious in logs that it came from Marbles.
pub fn generate() -> String {
    let mut rng = rand::thread_rng();
    let mut id = String::with_capacity(9);
    id.push_str("mb-");
    for _ in 0..6 {
        let idx = rng.gen_range(0..ALPHABET.len());
        id.push(ALPHABET[idx] as char);
    }
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_prefixed_lowercase_ids() {
        let id = generate();
        assert!(id.starts_with("mb-"));
        assert_eq!(id.len(), 9);
        assert!(id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'));
    }
}
