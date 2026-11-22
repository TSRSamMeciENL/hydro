//! Choosing the listen address. Hydro is a remote shell: it never listens on all interfaces implicitly.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

pub const DEFAULT_PORT: u16 = 7420;

#[derive(Debug, Clone, Default)]
pub struct BindOpts {
    pub bind: Option<SocketAddr>,
    pub tailscale: bool,
    pub port: Option<u16>,
}

/// Resolves the listen address; `tailscale_ip` is called only for `--tailscale`.
pub fn resolve(opts: &BindOpts, tailscale_ip: impl FnOnce() -> anyhow::Result<IpAddr>) -> anyhow::Result<SocketAddr> {
    match (opts.bind, opts.tailscale) {
        (Some(_), true) => anyhow::bail!("--bind and --tailscale cannot be used together"),
        (Some(_), _) if opts.port.is_some() => anyhow::bail!("--port cannot be used with --bind; put the port in --bind"),
        (Some(addr), false) => Ok(addr),
        (None, true) => Ok(SocketAddr::new(tailscale_ip()?, opts.port.unwrap_or(DEFAULT_PORT))),
        (None, false) => Ok(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), opts.port.unwrap_or(DEFAULT_PORT))),
    }
}

/// Asks the local Tailscale client (on PATH, else where its installer puts it) for this machine's tailnet IPv4 address.
pub fn tailscale_ipv4() -> anyhow::Result<IpAddr> {
    let exe = crate::tailscale::exe().unwrap_or_else(|| "tailscale".into());
    let out = std::process::Command::new(exe)
        .args(["ip", "-4"])
        .output()
        .map_err(|e| anyhow::anyhow!("running `tailscale ip -4`: {e} (is Tailscale installed?)"))?;
    if !out.status.success() {
        anyhow::bail!("`tailscale ip -4` failed: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let first = text.lines().next().unwrap_or("").trim();
    first.parse().map_err(|_| anyhow::anyhow!("unexpected `tailscale ip -4` output: {first:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_tailscale() -> anyhow::Result<IpAddr> {
        panic!("tailscale must not be queried")
    }

    #[test]
    fn defaults_to_loopback() {
        let addr = resolve(&BindOpts::default(), no_tailscale).unwrap();
        assert_eq!(addr, "127.0.0.1:7420".parse().unwrap());
        let addr = resolve(&BindOpts { port: Some(9000), ..Default::default() }, no_tailscale).unwrap();
        assert_eq!(addr, "127.0.0.1:9000".parse().unwrap());
    }

    #[test]
    fn tailscale_uses_the_tailnet_ip() {
        let opts = BindOpts { tailscale: true, ..Default::default() };
        let addr = resolve(&opts, || Ok("100.125.66.87".parse().unwrap())).unwrap();
        assert_eq!(addr, "100.125.66.87:7420".parse().unwrap());
    }

    #[test]
    fn explicit_bind_is_used_as_given() {
        let opts = BindOpts { bind: Some("0.0.0.0:8000".parse().unwrap()), ..Default::default() };
        assert_eq!(resolve(&opts, no_tailscale).unwrap(), "0.0.0.0:8000".parse().unwrap());
    }

    #[test]
    fn conflicting_flags_are_rejected() {
        let both = BindOpts { bind: Some("127.0.0.1:1".parse().unwrap()), tailscale: true, port: None };
        assert_eq!(resolve(&both, no_tailscale).unwrap_err().to_string(), "--bind and --tailscale cannot be used together");
        let port = BindOpts { bind: Some("127.0.0.1:1".parse().unwrap()), tailscale: false, port: Some(2) };
        assert_eq!(resolve(&port, no_tailscale).unwrap_err().to_string(), "--port cannot be used with --bind; put the port in --bind");
    }

    #[test]
    fn tailscale_errors_propagate() {
        let opts = BindOpts { tailscale: true, ..Default::default() };
        let err = resolve(&opts, || anyhow::bail!("tailscale down")).unwrap_err();
        assert_eq!(err.to_string(), "tailscale down");
    }
}
