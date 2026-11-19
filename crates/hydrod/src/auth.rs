//! Bearer-token guard for the API.

use axum::extract::{Request, State};
use axum::http::header::AUTHORIZATION;
use axum::middleware::Next;
use axum::response::Response;

use crate::api::ApiErr;
use crate::Daemon;

/// Accepts `Authorization: Bearer <token>` or `?token=<token>` (browsers cannot set headers on WebSockets).
pub async fn require_token(State(daemon): State<Daemon>, req: Request, next: Next) -> Result<Response, ApiErr> {
    let header = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "));
    let query = req
        .uri()
        .query()
        .and_then(|q| q.split('&').find_map(|kv| kv.strip_prefix("token=")));
    match header.or(query) {
        Some(given) if constant_time_eq(given.as_bytes(), daemon.token().as_bytes()) => Ok(next.run(req).await),
        _ => Err(ApiErr::unauthorized()),
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::constant_time_eq;

    #[test]
    fn compares_bytes() {
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"abcd"));
    }
}
