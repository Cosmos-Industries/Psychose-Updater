use anyhow::{Context, Result, bail};
use std::{io::Read, sync::OnceLock, time::Duration};
use ureq::{Agent, tls::{RootCerts, TlsConfig}};

const UA: &str = concat!("psychose-updater/", env!("CARGO_PKG_VERSION"));

/// Unverschlüsselt ist nur auf dem eigenen Rechner erlaubt (Tests, Reverse Proxy).
pub fn check_url(url: &str) -> Result<()> {
    let local = ["http://127.0.0.1", "http://localhost", "http://[::1]"].iter().any(|l| {
        url.strip_prefix(l).is_some_and(|r| r.is_empty() || r.starts_with([':', '/']) && !r.split('/').next().unwrap_or("").contains('@'))
    });
    if !url.starts_with("https://") && !local {
        bail!("Nur https-Adressen sind erlaubt: {url}");
    }
    Ok(())
}

fn agent(url: &str) -> Result<&'static Agent> {
    static AGENTS: OnceLock<[Agent; 2]> = OnceLock::new();
    check_url(url)?;
    let make = |https_only| {
        Agent::config_builder()
            .max_idle_connections_per_host(crate::pack::LINES)
            .max_idle_connections(4 * crate::pack::LINES)
            .user_agent(UA)
            .https_only(https_only) // gilt auch für Weiterleitungen
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_recv_response(Some(Duration::from_secs(60)))
            .timeout_recv_body(Some(Duration::from_secs(1800)))
            .tls_config(TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build())
            .build()
            .into()
    };
    let a = AGENTS.get_or_init(|| [make(true), make(false)]);
    Ok(&a[usize::from(url.starts_with("http://"))])
}

type Headers<'a> = &'a [(&'a str, &'a str)];

/// Führt `f` bis zu dreimal aus, wenn das Netz oder der Server kurz ausfällt.
fn retry<T>(url: &str, mut f: impl FnMut() -> Result<(u16, T), ureq::Error>) -> Result<(u16, T)> {
    let mut wait = 500;
    for last in [false, false, true] {
        match f() {
            Ok(r) if last || !matches!(r.0, 429 | 500..=599) => return Ok(r),
            Err(e) if last => return Err(e).with_context(|| format!("{url} ist nicht erreichbar")),
            _ => std::thread::sleep(Duration::from_millis(wait)),
        }
        wait *= 3;
    }
    unreachable!()
}

/// Holt eine kleine Datei. `None` heißt: gibt es dort nicht (404).
pub fn get_opt(url: &str, headers: Headers, limit: u64) -> Result<Option<Vec<u8>>> {
    let a = agent(url)?;
    let (code, body) = retry(url, || {
        let mut rq = a.get(url);
        for (k, v) in headers {
            rq = rq.header(*k, *v);
        }
        let mut r = rq.call()?;
        Ok((r.status().as_u16(), r.body_mut().with_config().limit(limit).read_to_vec()?))
    })?;
    match code {
        200 => Ok(Some(body)),
        404 => Ok(None),
        _ => bail!("{url} antwortet mit Fehler {code}: {}", short(&body)),
    }
}

pub fn get(url: &str, limit: u64) -> Result<Vec<u8>> {
    get_opt(url, &[], limit)?.with_context(|| format!("{url} gibt es nicht (404)"))
}

pub fn exists(url: &str) -> Result<bool> {
    let a = agent(url)?;
    Ok(retry(url, || Ok((a.head(url).call()?.status().as_u16(), ())))?.0 == 200)
}

/// Öffnet einen großen Download zum fortlaufenden Lesen.
pub fn open(url: &str) -> Result<impl Read + use<>> {
    let a = agent(url)?;
    let (code, body) = retry(url, || {
        let r = a.get(url).call()?;
        Ok((r.status().as_u16(), r.into_body()))
    })?;
    if code != 200 {
        bail!("{url} antwortet mit Fehler {code}");
    }
    Ok(body.into_with_config().limit(4 << 30).reader())
}

pub enum Method {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

/// Anfrage mit Inhalt. Liefert Status und Antwort, damit der Aufrufer Fehler erklären kann.
pub fn send(m: Method, url: &str, headers: Headers, body: &[u8]) -> Result<(u16, Vec<u8>)> {
    let a = agent(url)?;
    retry(url, || {
        let mut r = if let Method::Get | Method::Delete = m {
            let mut rq = if let Method::Get = m { a.get(url) } else { a.delete(url) };
            for (k, v) in headers {
                rq = rq.header(*k, *v);
            }
            rq.call()?
        } else {
            let mut rq = match m {
                Method::Post => a.post(url),
                Method::Put => a.put(url),
                _ => a.patch(url),
            };
            for (k, v) in headers {
                rq = rq.header(*k, *v);
            }
            rq.send(body)?
        };
        Ok((r.status().as_u16(), r.body_mut().with_config().limit(64 << 20).read_to_vec()?))
    })
}

pub fn short(b: &[u8]) -> String {
    String::from_utf8_lossy(b).chars().take(200).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn nur_https() {
        for u in ["https://a.de/x", "http://127.0.0.1:80/x", "http://localhost"] {
            assert!(super::check_url(u).is_ok(), "{u}");
        }
        for u in ["http://a.de", "http://localhost.a.de", "http://127.0.0.1:1@a.de/", "ftp://x", "file:///etc"] {
            assert!(super::check_url(u).is_err(), "{u}");
        }
    }
}
