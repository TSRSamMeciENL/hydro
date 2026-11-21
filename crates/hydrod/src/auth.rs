//! Bearer-key guard for the API: the owner token or a paired device's key.

use std::net::SocketAddr;

use axum::extract::{ConnectInfo, FromRequestParts, Request, State};
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use axum::middleware::Next;
use axum::response::Response;
use uuid::Uuid;

use crate::api::ApiErr;
use crate::Daemon;

/// Who made an authenticated request; handlers read it from the request extensions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Principal {
    /// The token in `<state>/token`, used by the desktop.
    Owner,
    Device { id: Uuid, name: String },
}

/// Accepts `Authorization: Bearer <key>` or `?token=<key>` (browsers cannot set headers on WebSockets).
pub async fn require_token(State(daemon): State<Daemon>, mut req: Request, next: Next) -> Result<Response, ApiErr> {
    let header = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "));
    let query = req
        .uri()
        .query()
        .and_then(|q| q.split('&').find_map(|kv| kv.strip_prefix("token=")));
    let Some(given) = header.or(query) else { return Err(ApiErr::unauthorized()) };
    let principal = if constant_time_eq(given.as_bytes(), daemon.token().as_bytes()) {
        Principal::Owner
    } else {
        let ip = req.extensions().get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip().to_string());
        let given = given.to_string();
        let device = daemon.inner.devices.lock().await.authenticate(&given, ip);
        let device = device.ok_or_else(ApiErr::unauthorized)?;
        Principal::Device { id: device.id, name: device.name }
    };
    req.extensions_mut().insert(principal);
    Ok(next.run(req).await)
}

/// Extractor for routes only the owner may call; a device gets `403 owner only`.
pub struct Owner;

impl<S: Send + Sync> FromRequestParts<S> for Owner {
    type Rejection = ApiErr;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, ApiErr> {
        match parts.extensions.get::<Principal>() {
            Some(Principal::Owner) => Ok(Owner),
            Some(Principal::Device { .. }) => Err(ApiErr::forbidden("owner only")),
            None => Err(ApiErr::unauthorized()),
        }
    }
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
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
