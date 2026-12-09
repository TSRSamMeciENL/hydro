//! Bearer-key guard for the API: the owner token or a paired device's key.

use std::net::{IpAddr, SocketAddr};

use axum::extract::{ConnectInfo, FromRequestParts, OriginalUri, Request, State};
use axum::http::header::{AUTHORIZATION, HeaderName};
use axum::http::request::Parts;
use axum::http::HeaderMap;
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
    /// [`Peer::label`]: the address, or the Tailscale account a request proxied by `tailscale serve` came from.
    pub ip: Option<Peer>,
}

impl<S: Send + Sync> FromRequestParts<S> for Who {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        let actor = parts.extensions.get::<Principal>().map_or(AuditActor::Unknown, Principal::actor);
        Ok(Who { actor, ip: parts.extensions.get::<Peer>().cloned() })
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

/// Where a request came from, for the lockout and the audit log.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Peer {
    /// The connection's own address.
    Ip(IpAddr),
    /// Proxied by `tailscale serve`: the Tailscale account the proxy vouched for.
    Tailscale(String),
}

impl Peer {
    /// As the audit log and a device's address show it: `100.64.0.5`, `tailscale:ana@example.com`.
    pub fn label(&self) -> String {
        match self {
            Self::Ip(ip) => ip.to_string(),
            Self::Tailscale(login) => format!("tailscale:{login}"),
        }
    }
}

/// The header `tailscale serve` adds to a request it proxies: the account Tailscale authenticated for that phone.
const TAILSCALE_LOGIN: HeaderName = HeaderName::from_static("tailscale-user-login");

/// Where a request came from. Behind `tailscale serve` every request reaches hydrod from loopback, so its address
/// says nothing; Tailscale vouches for the account it authenticated in `Tailscale-User-Login`. That header is only
/// trusted from a loopback peer and only while Serve publishes this daemon: a browser cannot set it (the CORS layer
/// allows the two headers a client needs, so a page's preflight for it fails), and the only process that can is a
/// local one, which already reads this user's owner token. Anything else keeps today's per-address behaviour.
pub async fn peer(daemon: &Daemon, headers: &HeaderMap, extensions: &axum::http::Extensions) -> Option<Peer> {
    let ip = client_ip(extensions)?;
    if !ip.is_loopback() {
        return Some(Peer::Ip(ip));
    }
    let login = headers.get(TAILSCALE_LOGIN).and_then(|value| value.to_str().ok()).map(str::trim).filter(|s| is_login(s));
    let Some(login) = login else { return Some(Peer::Ip(ip)) };
    if !daemon.served_by_tailscale().await {
        return Some(Peer::Ip(ip));
    }
    Some(Peer::Tailscale(login.to_string()))
}

/// A Tailscale login as Tailscale reports one: an account address or a tag (`tag:server`), never empty or oversized,
/// and never anything but printable ASCII.
fn is_login(login: &str) -> bool {
    !login.is_empty() && login.len() <= 320 && login.bytes().all(|b| b.is_ascii_graphic())
}

/// Accepts `Authorization: Bearer <key>` or `?token=<key>` (browsers cannot set headers on WebSockets).
/// A wrong key counts toward the peer's lockout; a request without a key (or with an empty one) does not. A locked
/// peer still passes with the exact owner token, so no one can lock the desktop out.
pub async fn require_token(State(daemon): State<Daemon>, mut req: Request, next: Next) -> Result<Response, ApiErr> {
    let peer = peer(&daemon, req.headers(), req.extensions()).await;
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
    if !owner && daemon.locked_out(peer.as_ref()) {
        return Err(ApiErr::too_many_attempts());
    }
    let Some(given) = given else { return Err(ApiErr::unauthorized()) };
    let (principal, session) = if owner {
        (Principal::Owner, CancellationToken::new())
    } else {
        let given = given.to_string();
        // The session is taken under the registry lock so a concurrent revoke cannot miss it.
        let mut devices = daemon.inner.devices.lock().await;
        let Some(device) = devices.authenticate(&given, peer.as_ref().map(Peer::label)) else {
            drop(devices);
            // The path only: the query may carry the guessed key.
            let path = req.extensions().get::<OriginalUri>().map_or(req.uri(), |u| &u.0).path().to_string();
            daemon.audit("auth.failed", AuditActor::Unknown, peer.clone(), json!({ "path": path }));
            daemon.record_failure(peer.as_ref());
            return Err(ApiErr::unauthorized());
        };
        let session = daemon.inner.sessions.lock().unwrap().entry(device.id).or_default().clone();
        drop(devices);
        daemon.note_device_use(device.id, &device.name, peer.clone());
        (Principal::Device { id: device.id, name: device.name }, session)
    };
    req.extensions_mut().insert(principal);
    req.extensions_mut().insert(Session(session));
    if let Some(peer) = peer {
        req.extensions_mut().insert(peer);
    }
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
