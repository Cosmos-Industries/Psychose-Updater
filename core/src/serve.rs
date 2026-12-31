//! Kleiner Webserver für den eigenen Speicherort: liefert das Pack aus und nimmt Veröffentlichungen an.
//! Gedacht hinter einem Reverse Proxy (Caddy, nginx), der https übernimmt.
use crate::{appupdate, gameserver::{self, Running}, location::decode, report::MAX as MAX_REPORT, sign, util::*};
use anyhow::{Context, Result, anyhow, bail};
use std::{fs, io::Read, net::SocketAddr, path::PathBuf, sync::{Arc, Mutex}, time::{Duration, Instant, UNIX_EPOCH}};
use tiny_http::{Header, Method, Request, Response, Server};

pub const MAX: u64 = 512 << 20;
const MAX_INDEX: u64 = 4 << 20;
/// Fehlerberichte darf jeder Spieler schicken, deshalb sind Größe, Zahl und Tempo begrenzt.
const REPORTS: usize = 200;
const PER_HOUR: usize = 40;

/// Dateien, die sich ändern und auf alles andere zeigen
fn index(path: &str) -> bool {
    ["latest.json", appupdate::INDEX, appupdate::SERVER_INDEX].contains(&path)
}

pub struct Host {
    server: Arc<Server>,
    dir: PathBuf,
    token: String,
    keys: Vec<String>,
    write: Mutex<()>,
    recent: Mutex<Vec<Instant>>,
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
        Ok(Host { server: Arc::new(server), dir, token, keys, write: Mutex::new(()), recent: Mutex::default() })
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
        if let Some(id) = path.strip_prefix("berichte").filter(|r| r.is_empty() || r.starts_with('/')) {
            let (code, text) = self.reports(&mut rq, id.trim_start_matches('/')).unwrap_or_else(|e| (500, format!("{e:#}")));
            let _ = rq.respond(Response::from_string(text).with_status_code(code));
            return;
        }
        if path == "server" {
            let (code, text) = self.game(&mut rq).unwrap_or_else(|e| (400, format!("{e:#}")));
            let _ = rq.respond(Response::from_string(text).with_status_code(code).with_header(Header::from_bytes("Cache-Control", "no-store").unwrap()));
            return;
        }
        let allowed = |p: &str| index(p) || ["app/", "versions/", "files/", "packs/"].iter().any(|d| p.starts_with(d));
        let path = decode(&path).ok().filter(|p| allowed(p));
        let res = match (rq.method().clone(), path) {
            (Method::Get | Method::Head, Some(p)) => match fs::File::open(self.dir.join(&p)) {
                Ok(f) if f.metadata().is_ok_and(|m| m.is_file()) => {
                    let cache = if index(&p) { "no-cache" } else { "public, max-age=31536000, immutable" };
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

    /// Version, die auf dem Minecraft-Server läuft: lesen darf jeder, melden nur wer den Zugang hat.
    fn game(&self, rq: &mut Request) -> Result<(u16, String)> {
        let file = self.dir.join("server.json");
        match rq.method() {
            Method::Get => Ok(fs::read_to_string(file).map_or((404, "Noch keine Meldung".into()), |t| (200, t))),
            Method::Put if !self.authorized(rq) => Ok((401, "Kein Zugang".into())),
            Method::Put => {
                let mut data = Vec::new();
                rq.as_reader().take(gameserver::MAX).read_to_end(&mut data)?;
                let run: Running = serde_json::from_slice(&data).context("Ungültige Meldung")?;
                write_atomic(&file, &serde_json::to_vec(&run)?)?;
                println!("Auf dem Minecraft-Server läuft Version {}", run.version);
                Ok((201, String::new()))
            }
            _ => Ok((405, "Geht nicht".into())),
        }
    }

    /// Annehmen darf jeder, lesen und löschen nur der Admin.
    fn reports(&self, rq: &mut Request, id: &str) -> Result<(u16, String)> {
        let dir = self.dir.join("berichte");
        if *rq.method() == Method::Post && id.is_empty() {
            let mut data = Vec::new();
            rq.as_reader().take(MAX_REPORT as u64 + 1).read_to_end(&mut data)?;
            if data.len() > MAX_REPORT || std::str::from_utf8(&data).map_or(true, |t| t.trim().is_empty()) {
                return Ok((413, "Bericht ist leer, zu groß oder kein Text".into()));
            }
            let _one = self.write.lock().unwrap_or_else(|e| e.into_inner());
            let file = dir.join(format!("{}.txt", &sha256(&data)[..16]));
            if !file.exists() {
                let mut r = self.recent.lock().unwrap_or_else(|e| e.into_inner());
                r.retain(|t| t.elapsed() < Duration::from_secs(3600));
                if r.len() >= PER_HOUR || fs::read_dir(&dir).map_or(0, |d| d.count()) >= REPORTS {
                    return Ok((429, "Zu viele Berichte".into()));
                }
                r.push(Instant::now());
                write_atomic(&file, &data)?;
                println!("Neuer Fehlerbericht: {}", file.display());
            }
            return Ok((201, String::new()));
        }
        if !self.authorized(rq) {
            return Ok((401, "Kein Zugang".into()));
        }
        if id.is_empty() {
            let mut list: Vec<(u64, serde_json::Value)> = Vec::new();
            for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
                let time = e.metadata()?.modified()?.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
                let text = fs::read_to_string(e.path()).unwrap_or_default();
                let get = |k: &str| text.lines().take(12).find_map(|l| l.strip_prefix(k)).unwrap_or("").to_string();
                list.push((time, serde_json::json!({"id": e.path().file_stem().unwrap_or_default().to_string_lossy(), "time": time, "title": text.lines().next(), "from": get("Von: "), "cause": get("Ursache: ")})));
            }
            list.sort_by_key(|x| std::cmp::Reverse(x.0));
            return Ok((200, serde_json::to_string(&list.into_iter().map(|x| x.1).collect::<Vec<_>>())?));
        }
        if !id.chars().all(|c| c.is_ascii_hexdigit()) {
            return Ok((404, "Nicht gefunden".into()));
        }
        let file = dir.join(format!("{id}.txt"));
        match rq.method() {
            _ if !file.is_file() => Ok((404, "Nicht gefunden".into())),
            Method::Get => Ok((200, fs::read_to_string(file)?)),
            Method::Delete => {
                fs::remove_file(file)?;
                Ok((200, String::new()))
            }
            _ => Ok((405, "Geht nicht".into())),
        }
    }

    fn authorized(&self, rq: &Request) -> bool {
        let given = rq.headers().iter().find(|h| h.field.equiv("Authorization")).and_then(|h| h.value.as_str().strip_prefix("Bearer "));
        // Vergleich der Prüfsummen, damit die Antwortzeit nichts über den Token verrät
        given.is_some_and(|g| sha256(g.as_bytes()) == sha256(self.token.as_bytes()))
    }

    /// Schreibt direkt auf die Platte, denn daneben läuft oft ein Minecraft-Server, der den Speicher braucht.
    fn store_file(&self, rq: &mut Request, path: &str) -> Result<()> {
        let tmp = self.dir.join(format!("upload-{}.tmp", random_hex(6)?));
        let mut run = || -> Result<()> {
            let mut out = fs::File::create(&tmp)?;
            if std::io::copy(&mut rq.as_reader().take(MAX + 1), &mut out)? > MAX {
                bail!("Datei ist zu groß");
            }
            out.sync_all()?;
            let _one = self.write.lock().unwrap_or_else(|e| e.into_inner());
            let file = self.dir.join(path);
            if file.exists() {
                // Gleicher Inhalt ist ein wiederholter Versuch nach Verbindungsabbruch
                if digest_file("sha256", &file)? != digest_file("sha256", &tmp)? {
                    bail!("{path} gibt es schon, veröffentlichte Dateien ändern sich nicht");
                }
                return Ok(());
            }
            fs::create_dir_all(file.parent().context("Pfad ohne Ordner")?)?;
            Ok(fs::rename(&tmp, &file)?)
        };
        let res = run();
        let _ = fs::remove_file(&tmp);
        res
    }

    fn store(&self, rq: &mut Request, path: &str) -> Result<()> {
        if rq.body_length().is_some_and(|l| l as u64 > MAX) {
            bail!("Datei ist zu groß");
        }
        if !index(path) {
            return self.store_file(rq, path);
        }
        let mut data = Vec::new();
        rq.as_reader().take(MAX_INDEX + 1).read_to_end(&mut data)?;
        if data.len() as u64 > MAX_INDEX {
            bail!("Datei ist zu groß");
        }
        let _one = self.write.lock().unwrap_or_else(|e| e.into_inner());
        let file = self.dir.join(path);
        let old = fs::read(&file).ok();
        if old.as_ref() == Some(&data) {
            return Ok(()); // wiederholter Versuch nach Verbindungsabbruch
        }
        if path != "latest.json" {
            let new = appupdate::open_index(path, &data, &self.keys)?;
            if let Some(o) = old
                && !appupdate::newer(&new.app, &appupdate::open_index(path, &o, &self.keys).with_context(|| format!("Vorhandene {path}"))?.app)
            {
                bail!("Diese Version ist nicht neuer als die vorhandene");
            }
            if let Some(f) = new.files.values().find(|f| !appupdate::check(&self.dir.join(&f.path), f)) {
                bail!("{} fehlt oder passt nicht", f.path);
            }
            return write_atomic(&file, &data);
        }
        let new = sign::open(&data, &self.keys)?;
        let before = old.map(|o| sign::open(&o, &self.keys)).transpose().context("Vorhandene latest.json")?.map_or(0, |l| l.sequence);
        // Ohne `previous` kommt die Datei von einem älteren Updater, der nur weiterzählt
        let next = new.previous == Some(before) || new.previous.is_none() && new.sequence == before + 1;
        if new.sequence <= before || !next {
            bail!("Inzwischen hat jemand anderes etwas veröffentlicht. Bitte noch einmal starten.");
        }
        safe_rel(&new.path)?;
        if new.format == 2 {
            if !new.path.starts_with("packs/") || digest_file("sha256", &self.dir.join(&new.path)).ok() != Some(new.pack_sha256) {
                bail!("Das Modpack fehlt oder passt nicht zur neuen Version");
            }
            return write_atomic(&file, &data);
        }
        for (f, h) in [("pack.toml", &new.pack_sha256), ("psychose.json", &new.meta_sha256)] {
            if digest_file("sha256", &self.dir.join(&new.path).join(f))? != *h {
                bail!("{f} passt nicht zur neuen Version");
            }
        }
        write_atomic(&file, &data)
    }
}
