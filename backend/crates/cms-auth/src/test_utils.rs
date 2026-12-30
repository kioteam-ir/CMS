use std::time::{SystemTime, UNIX_EPOCH};

use jsonwebtoken::{EncodingKey, Header, encode};
use serde::Serialize;

/// Helper for minting HS256 JWTs in unit and integration tests.
pub fn sign_hs256<T: Serialize>(secret: &str, claims: &T) -> String {
    encode(
        &Header::default(),
        claims,
        &EncodingKey::from_secret(secret.as_bytes()),
    )
    .expect("test HS256 token encoding must succeed")
}

/// Returns a Unix timestamp `offset_secs` seconds in the future.
pub fn exp_in_future(offset_secs: u64) -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock must be after UNIX_EPOCH")
        .as_secs()
        + offset_secs
}
