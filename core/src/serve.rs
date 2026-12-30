//! Kleiner Webserver für den eigenen Speicherort: liefert das Pack aus und nimmt Veröffentlichungen an.
//! Gedacht hinter einem Reverse Proxy (Caddy, nginx), der https übernimmt.
use crate::{location::decode, sign, util::*};
use anyhow::{Context, Result, anyhow, bail};
use std::{fs, io::Read, net::SocketAddr, path::PathBuf, sync::{Arc, Mutex}};
use tiny_http::{Header, Method, Request, Response, Server};

const MAX: u64 = 512 << 20;

pub struct Host {
    server: Arc<Server>,
    dir: PathBuf,
    token: String,
    keys: Vec<String>,
    write: Mutex<()>,
}

impl Host {
    pub fn bind(listen: &str, dir: PathBuf, token: String, keys: Vec<String>) -> Result<Host> {
        if token.len() < 24 {
            bail!("PSYCHOSE_TOKEN braucht mindestens 24 Zeichen, zum Beispiel {}", random_hex(24)?);
        }
        if keys.is_empty() {
            bail!("Mindestens ein Admin-Schlüssel wird gebraucht (--key)");
        }
        fs::create_dir_all(&dir)?;
        let server = Server::http(listen).map_err(|e| anyhow!("{listen} öffnen: {e}"))?;
        Ok(Host { server: Arc::new(server), dir, token, keys, write: Mutex::new(()) })
    }

    pub fn addr(&self) -> Option<SocketAddr> {
        self.server.server_addr().to_ip()
    }

    pub fn run(&self) {
        std::thread::scope(|s| {
            for _ in 0..16 {
                s.spawn(|| {
                    while let Ok(rq) = self.server.recv() {
                        self.handle(rq);
                    }
                });
            }
        });
    }

    fn handle(&self, mut rq: Request) {
        let path = rq.url().split('?').next().unwrap_or("").trim_start_matches('/').to_string();
        let allowed = |p: &str| p == "latest.json" || p.starts_with("versions/") || p.starts_with("files/");
        let path = decode(&path).ok().filter(|p| allowed(p));
        let res = match (rq.method().clone(), path) {
            (Method::Get | Method::Head, Some(p)) => match fs::File::open(self.dir.join(&p)) {
                Ok(f) if f.metadata().is_ok_and(|m| m.is_file()) => {
                    let cache = if p == "latest.json" { "no-cache" } else { "public, max-age=31536000, immutable" };
                    let h = |k: &str, v: &str| Header::from_bytes(k, v).unwrap();
                    let r = Response::from_file(f)
                        .with_header(h("Cache-Control", cache))
                        .with_header(h("Content-Type", "application/octet-stream"))
                        .with_header(h("X-Content-Type-Options", "nosniff"));
                    let _ = rq.respond(r);
                    return;
                }
                _ => (404, "Nicht gefunden".to_string()),
            },
            (Method::Put, _) if !self.authorized(&rq) => (401, "Kein Zugang".into()),
            (Method::Put, Some(p)) => match self.store(&mut rq, &p) {
                Ok(()) => (201, String::new()),
                Err(e) => (409, format!("{e:#}")),
            },
            _ => (404, "Nicht gefunden".into()),
        };
        let _ = rq.respond(Response::from_string(res.1).with_status_code(res.0));
    }

    fn authorized(&self, rq: &Request) -> bool {
        let given = rq.headers().iter().find(|h| h.field.equiv("Authorization")).and_then(|h| h.value.as_str().strip_prefix("Bearer "));
        // Vergleich der Prüfsummen, damit die Antwortzeit nichts über den Token verrät
        given.is_some_and(|g| sha256(g.as_bytes()) == sha256(self.token.as_bytes()))
    }

    fn store(&self, rq: &mut Request, path: &str) -> Result<()> {
        if rq.body_length().is_some_and(|l| l as u64 > MAX) {
            bail!("Datei ist zu groß");
        }
        let mut data = Vec::new();
        rq.as_reader().take(MAX + 1).read_to_end(&mut data)?;
        if data.len() as u64 > MAX {
            bail!("Datei ist zu groß");
        }
        let _one = self.write.lock().unwrap_or_else(|e| e.into_inner());
        let file = self.dir.join(path);
        let old = fs::read(&file).ok();
        if old.as_ref() == Some(&data) {
            return Ok(()); // wiederholter Versuch nach Verbindungsabbruch
        }
        if path != "latest.json" {
            if old.is_some() {
                bail!("{path} gibt es schon, veröffentlichte Dateien ändern sich nicht");
            }
            return write_atomic(&file, &data);
        }
        let new = sign::open(&data, &self.keys)?;
        let before = old.map(|o| sign::open(&o, &self.keys)).transpose().context("Vorhandene latest.json")?.map_or(0, |l| l.sequence);
        if new.sequence != before + 1 {
            bail!("Inzwischen hat jemand anderes etwas veröffentlicht. Bitte noch einmal starten.");
        }
        safe_rel(&new.path)?;
        for (f, h) in [("pack.toml", &new.pack_sha256), ("psychose.json", &new.meta_sha256)] {
            if digest_file("sha256", &self.dir.join(&new.path).join(f))? != *h {
                bail!("{f} passt nicht zur neuen Version");
            }
        }
        write_atomic(&file, &data)
    }
}
