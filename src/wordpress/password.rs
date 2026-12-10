//! Checks a password against a hash WordPress stored, the way `wp_check_password`
//! does, so imported users can log in once and move to a Laravel hash.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, KeyInit, Mac};
use md5::{Digest, Md5};
use sha2::Sha384;
use subtle::ConstantTimeEq;

/// Whether `password` matches `hash`: a WordPress 6.8+ `$wp$` hash, a phpass
/// `$P$` hash, plain bcrypt, or a pre-2.5 MD5 hash.
pub async fn check(password: &str, hash: &str) -> bool {
    // WordPress refuses longer passwords outright.
    if password.len() > 4096 {
        return false;
    }
    if hash.len() <= 32 {
        return hex::encode(Md5::digest(password))
            .as_bytes()
            .ct_eq(hash.as_bytes())
            .into();
    }
    if let Some(bcrypt) = hash.strip_prefix("$wp") {
        // WordPress 6.8 pre-hashes with HMAC-SHA384, so bcrypt's 72-byte limit
        // doesn't cut long passwords short.
        let mut mac = Hmac::<Sha384>::new_from_slice(b"wp-sha384").expect("HMAC takes any key");
        mac.update(password.as_bytes());
        return laravel::hash::check(STANDARD.encode(mac.finalize().into_bytes()), bcrypt).await;
    }
    if hash.starts_with("$P$") || hash.starts_with("$H$") {
        let (password, hash) = (password.to_owned(), hash.to_owned());
        return tokio::task::spawn_blocking(move || phpass(&password, &hash).is_some_and(|ok| ok))
            .await
            .unwrap_or(false);
    }
    laravel::hash::check(password, hash).await
}

const ITOA64: &[u8] = b"./0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

/// phpass's portable hash: MD5 of the salt and password, iterated 2^n times.
fn phpass(password: &str, hash: &str) -> Option<bool> {
    let bytes = hash.as_bytes();
    if bytes.len() != 34 {
        return None;
    }
    let rounds = ITOA64.iter().position(|&c| c == bytes[3])?;
    if !(7..=30).contains(&rounds) {
        return None;
    }
    let salt = &bytes[4..12];
    let mut digest = Md5::new().chain_update(salt).chain_update(password).finalize();
    for _ in 0..1u32 << rounds {
        digest = Md5::new().chain_update(digest).chain_update(password).finalize();
    }
    let expected = [&bytes[..12], encode64(&digest).as_bytes()].concat();
    Some(expected.ct_eq(bytes).into())
}

/// phpass's own base-64, which packs bytes little-endian.
fn encode64(input: &[u8]) -> String {
    let mut output = String::new();
    for chunk in input.chunks(3) {
        let value = chunk.iter().rev().fold(0u32, |acc, &b| (acc << 8) | u32::from(b));
        for i in 0..=chunk.len() {
            output.push(ITOA64[(value >> (6 * i) & 0x3f) as usize] as char);
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::check;

    // Made by WordPress 7.2: `wp_hash_password`, phpass's `HashPassword`,
    // `password_hash` and `md5`.
    const PASSWORD: &str = "Tr0ub4dor & 3 ünïcode";
    const HASHES: [&str; 4] = [
        "$wp$2y$10$IyM2kV8wOaP7f9jKE2yXpuCs/vRdHMlLLbOCEET.dMNA/foUSad1K",
        "$P$BjRrgJS3BcwInKvaXr4wZHNvSlqYcY.",
        "$2y$04$xf5ZJUv32Nc7V3iuUiw5p.X27Fvmkkjrzs7Jq57c1RzYRuc9T4/Iu",
        "2599ca130c7a76ede6bcfacfba60f232",
    ];

    #[tokio::test]
    async fn checks_every_kind_of_hash_wordpress_stores() {
        for hash in HASHES {
            assert!(check(PASSWORD, hash).await, "{hash}");
            assert!(!check("Tr0ub4dor & 3 unicode", hash).await, "{hash}");
            assert!(!check(&format!("{PASSWORD} "), hash).await, "{hash}");
        }
    }
}
