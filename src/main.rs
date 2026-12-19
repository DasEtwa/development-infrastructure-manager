mod agent;
mod hub;
mod mcp;
use anyhow::{Context, Result, anyhow, bail, ensure};
use serde_json::{Value as V, json};
use std::{
    io::Read,
    net::SocketAddr,
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use subtle::ConstantTimeEq;
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}
fn st<'a>(v: &'a V, k: &str) -> Result<&'a str> {
    v[k].as_str().context("missing string")
}
fn valid(x: &str) -> bool {
    !x.is_empty()
        && x.len() <= 100
        && !x.starts_with('.')
        && x.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}
fn key<'a>(v: &'a V, k: &str) -> Result<&'a str> {
    let s = st(v, k)?;
    ensure!(valid(s));
    Ok(s)
}
fn secret(k: &str) -> Result<String> {
    let s = std::env::var(k)?;
    ensure!(s.len() >= 32);
    Ok(s)
}
fn address(s: &str) -> Result<SocketAddr> {
    let a: SocketAddr = s.parse()?;
    if let std::net::IpAddr::V4(ip) = a.ip() {
        let [x, y, ..] = ip.octets();
        ensure!(ip.is_loopback() || x == 100 && (64..128).contains(&y));
        Ok(a)
    } else {
        bail!("IPv4")
    }
}
fn post(addr: &str, token: &str, op: &str, a: &V, secs: u64) -> Result<V> {
    let v: V = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout_connect(Duration::from_secs(3))
        .timeout(Duration::from_secs(secs))
        .build()
        .post(&format!("http://{}/api", address(addr)?))
        .set("Authorization", &format!("Bearer {token}"))
        .send_json(json!({"op":op,"args":a}))?
        .into_json()?;
    Ok(v)
}
fn main() -> Result<()> {
    let path = std::env::args().nth(1).context("dim <config.json | mcp>")?;
    if path == "mcp" {
        return mcp::run();
    }
    let c: V = serde_json::from_slice(&std::fs::read(path)?)?;
    let hub = c["nodes"].is_object();
    let addr = address(st(&c, "listen")?)?;
    ensure!(!hub || addr.ip().is_loopback());
    let server = tiny_http::Server::http(addr).map_err(|_| anyhow!("bind"))?;
    if hub {
        hub::setup()?;
        let cfg = c.clone();
        thread::spawn(move || hub::schedule(cfg));
    }
    let roles: Vec<_> = c["roles"]
        .as_object()
        .context("roles")?
        .iter()
        .map(|(r, k)| {
            Ok((
                r.clone(),
                format!("Bearer {}", secret(k.as_str().context("env")?)?),
            ))
        })
        .collect::<Result<_>>()?;
    for (i, (r, token)) in roles.iter().enumerate() {
        ensure!(if hub {
            matches!(r.as_str(), "admin" | "operator" | "reader")
        } else {
            r == "hub"
        });
        ensure!(!roles[..i].iter().any(|(_, other)| other == token));
    }
    let server = std::sync::Arc::new(server);
    thread::scope(|scope| {
        for _ in 0..12 {
            scope.spawn(||{for mut req in server.incoming_requests(){
 use tiny_http::{Method,Response,Header};
 if hub&&req.method()==&Method::Get&&req.url()=="/"{
 let _=req.respond(Response::from_string(include_str!("../index.html")).with_header(Header::from_bytes("Content-Type","text/html; charset=utf-8").unwrap()).with_header(Header::from_bytes("Content-Security-Policy","default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'").unwrap()));continue
 }
 let result=(||->Result<V>{
 ensure!(req.method()==&Method::Post&&req.url()=="/api");
 let auth=req.headers().iter().find(|h|h.field.equiv("Authorization")).context("auth")?.value.as_str();
 let role=&roles.iter().find(|(_,s)|bool::from(s.as_bytes().ct_eq(auth.as_bytes()))).context("denied")?.0;
 let input:V=serde_json::from_reader(req.as_reader().take(16384))?;
 let op=st(&input,"op")?;let a=&input["args"];
 if hub{hub::serve(&c,role,op,a)}else{ensure!(role=="hub");agent::serve(&c,op,a)}
 })();
 let (code,v)=match result{Ok(v)=>(200,v),Err(_)=>(400,json!({"error":"Zugriff, Parameter, Dienst oder Freigabe prüfen"}))};
 let _=req.respond(Response::from_string(v.to_string()).with_status_code(code).with_header(Header::from_bytes("Content-Type","application/json").unwrap()));
 }});
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_addresses() {
        for a in [
            "0.0.0.0:80",
            "8.8.8.8:80",
            "100.128.0.1:20",
            "example.org:20",
            "192.168.10.1:80",
        ] {
            assert!(address(a).is_err())
        }
        assert!(address("100.64.1.1:8790").is_ok());
    }
    #[test]
    fn reject_paths() {
        for s in [
            "..",
            "../keys",
            "C:\\Windows",
            "x/y",
            "-a:b",
            "a?b",
            ".git",
            "",
        ] {
            assert!(!valid(s))
        }
    }
}
