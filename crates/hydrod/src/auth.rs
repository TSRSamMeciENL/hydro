//! Bearer-key guard for the API: the owner token or a paired device's key.

use std::net::{IpAddr, SocketAddr};

use axum::extract::{ConnectInfo, FromRequestParts, OriginalUri, Request, State};
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use axum::middleware::Next;
use axum::response::Response;
use hydro_proto::AuditActor;
use serde_json::json;
use tokio_util::sync::CancellationToken;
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

impl Principal {
    pub fn actor(&self) -> AuditActor {
        match self {
            Self::Owner => AuditActor::Owner,
            Self::Device { id, name } => AuditActor::Device { id: *id, name: name.clone() },
        }
    }
}

/// Who made a request and from where, for the audit log; `unknown` without an authenticated principal.
pub struct Who {
    pub actor: AuditActor,
    pub ip: Option<IpAddr>,
}

impl<S: Send + Sync> FromRequestParts<S> for Who {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        let actor = parts.extensions.get::<Principal>().map_or(AuditActor::Unknown, Principal::actor);
        Ok(Who { actor, ip: client_ip(&parts.extensions) })
    }
}

/// Cancelled when the request's principal loses access (its device is revoked); long-lived connections such as
/// WebSockets end with it. Handlers read it from the request extensions.
#[derive(Clone)]
pub struct Session(pub CancellationToken);

/// The client's address, when the server was started with connect info.
pub fn client_ip(extensions: &axum::http::Extensions) -> Option<IpAddr> {
    extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip())
}

/// Accepts `Authorization: Bearer <key>` or `?token=<key>` (browsers cannot set headers on WebSockets).
/// A wrong key counts toward the IP's lockout; a request without a key (or with an empty one) does not. A locked
/// IP still passes with the exact owner token, so no one can lock the desktop out.
pub async fn require_token(State(daemon): State<Daemon>, mut req: Request, next: Next) -> Result<Response, ApiErr> {
    let ip = client_ip(req.extensions());
    let header = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "));
    let query = req
        .uri()
        .query()
        .and_then(|q| q.split('&').find_map(|kv| kv.strip_prefix("token=")));
    let given = header.or(query).filter(|k| !k.is_empty());
    let owner = given.is_some_and(|k| constant_time_eq(k.as_bytes(), daemon.token().as_bytes()));
    if !owner && daemon.locked_out(ip) {
        return Err(ApiErr::too_many_attempts());
    }
    let Some(given) = given else { return Err(ApiErr::unauthorized()) };
    let (principal, session) = if owner {
        (Principal::Owner, CancellationToken::new())
    } else {
        let given = given.to_string();
        // The session is taken under the registry lock so a concurrent revoke cannot miss it.
        let mut devices = daemon.inner.devices.lock().await;
        let Some(device) = devices.authenticate(&given, ip.map(|ip| ip.to_string())) else {
            drop(devices);
            // The path only: the query may carry the guessed key.
            let path = req.extensions().get::<OriginalUri>().map_or(req.uri(), |u| &u.0).path().to_string();
            daemon.audit("auth.failed", AuditActor::Unknown, ip, json!({ "path": path }));
            daemon.record_failure(ip);
            return Err(ApiErr::unauthorized());
        };
        let session = daemon.inner.sessions.lock().unwrap().entry(device.id).or_default().clone();
        drop(devices);
        daemon.note_device_use(device.id, &device.name, ip);
        (Principal::Device { id: device.id, name: device.name }, session)
    };
    req.extensions_mut().insert(principal);
    req.extensions_mut().insert(Session(session));
    Ok(next.run(req).await)
}

/// Extractor for routes only the owner may call; a device gets `403 owner only`.
pub struct Owner;

impl<S: Send + Sync> FromRequestParts<S> for Owner {
    type Rejection = ApiErr;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, ApiErr> {
        match parts.extensions.get::<Principal>() {
            Some(Principal::Owner) => Ok(Owner),
            Some(Principal::Device { .. }) => Err(ApiErr::forbidden("solo el propietario")),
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
