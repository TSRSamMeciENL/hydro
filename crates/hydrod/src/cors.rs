//! CORS for `/api/*`: a client served by one machine may call another machine's daemon. Any origin may call, with
//! the `Authorization` and `Content-Type` headers only and never with credentials (cookies): the bearer key is the
//! only authentication, so allowing an origin grants nothing by itself.

use axum::extract::Request;
use axum::http::header::{
    ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS, ACCESS_CONTROL_ALLOW_ORIGIN, ACCESS_CONTROL_MAX_AGE,
    ACCESS_CONTROL_REQUEST_METHOD, ORIGIN,
};
use axum::http::{HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

const METHODS: &str = "GET, POST, PUT, PATCH, DELETE";
const HEADERS: &str = "authorization, content-type";
/// How long a browser may cache a preflight answer, in seconds.
const MAX_AGE: &str = "600";

/// Answers preflights without reaching the route (they carry no key, so they authenticate nothing) and marks every
/// other cross-origin response readable. Requests without `Origin` (same-origin, non-browser) are left untouched.
pub async fn cors(req: Request, next: Next) -> Response {
    if !req.headers().contains_key(ORIGIN) {
        return next.run(req).await;
    }
    if req.method() == Method::OPTIONS && req.headers().contains_key(ACCESS_CONTROL_REQUEST_METHOD) {
        let headers = [
            (ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
            (ACCESS_CONTROL_ALLOW_METHODS, METHODS),
            (ACCESS_CONTROL_ALLOW_HEADERS, HEADERS),
            (ACCESS_CONTROL_MAX_AGE, MAX_AGE),
        ];
        return (StatusCode::NO_CONTENT, headers).into_response();
    }
    let mut res = next.run(req).await;
    res.headers_mut().insert(ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    res
}
