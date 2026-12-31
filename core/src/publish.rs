//! Vergleicht die lokale Instanz des Admins mit der letzten Version und veröffentlicht den neuen Stand.
use crate::pruefen::forbidden;
use crate::{http::{self, Method}, location::{Location, encode}, pack::*, releases, sign, status::GameServer, step::{Progress, Step}, util::*};
use anyhow::{Context, Result, bail};
use base64::{Engine, prelude::BASE64_STANDARD as B64};
use ed25519_dalek::SigningKey;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::{BTreeMap, BTreeSet}, fs, io::Read, path::{Path, PathBuf}, sync::Mutex};

pub const MODRINTH: &str = "https://api.modrinth.com";

/// pack-regeln.toml des Admins
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub minecraft: String,
    #[serde(default)]
    pub neoforge: String,
    /// Ordner oder Dateien, die neben den Mods mitgeliefert werden, zum Beispiel "config"
    #[serde(default)]
    pub include: Vec<String>,
    #[serde(default)]
    pub exclude: Vec<String>,
    /// Muster für Configs, die auf dem Server auch geänderte Dateien ersetzen
    #[serde(default)]
    pub force: Vec<String>,
    /// öffentliche Schlüssel weiterer Admins
    #[serde(default)]
    pub admins: Vec<String>,
    /// Server mit `psychose serve`, der Fehlerberichte annimmt. Nur nötig, wenn das Pack selbst woanders liegt.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reports: String,
    /// Minecraft-Server der Gruppe, die Adresse ist im Pack öffentlich lesbar
    #[serde(default, skip_serializing_if = "GameServer::is_empty")]
    pub server: GameServer,
    #[serde(default, rename = "mod")]
    pub mods: Vec<ModRule>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModRule {
    /// Dateiname mit `*` als Platzhalter
    #[serde(rename = "match")]
    pub pattern: String,
    pub name: Option<String>,
    pub category: Option<String>,
    pub side: Option<Side>,
    /// eigene Mod des Admins, gehört nicht ins Pack
    #[serde(default)]
    pub ignore: bool,
    /// Datei selbst hochladen. Nur mit Erlaubnis des Autors.
    #[serde(default)]
    pub host: bool,
    /// fester Download-Link für Mods außerhalb von Modrinth
    pub url: Option<String>,
    #[serde(default)]
    pub optional: bool,
    #[serde(default)]
    pub default: bool,
}

/// Wohin hochgeladen wird. Gelesen wird immer über die öffentliche Adresse.
pub enum Target {
    Github { api: String, repo: String, branch: String, token: String, /** Stand des Branches, wandert mit jedem Hochladen weiter */ head: Mutex<Option<String>> },
    /// eigener Server mit `psychose serve`
    Server { base: String, token: String },
    /// Ordner eines vorhandenen Webservers oder zum Hochladen per SFTP
    Folder(PathBuf),
}

/// Fehler, auf die die Oberfläche mit einer Frage statt einer Meldung reagiert
#[derive(Debug)]
pub enum Stop {
    /// Dateien, zu denen der Admin etwas entscheiden muss
    Unknown(Vec<String>),
    Unchanged,
}

impl std::fmt::Display for Stop {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Stop::Unknown(l) => write!(
                f,
                "Diese Mods sind nicht bei Modrinth:\n  {}\nBitte in den Regeln festlegen, was mit ihnen passiert: url = \"…\", host = true (nur mit Erlaubnis des Autors) oder ignore = true.",
                l.join("\n  ")
            ),
            Stop::Unchanged => write!(f, "Seit der letzten Version hat sich nichts geändert"),
        }
    }
}

impl std::error::Error for Stop {}

pub struct Plan {
    /// letzte veröffentlichte Version
    pub previous: Option<String>,
    pub latest: Latest,
    pub changes: Vec<Change>,
    pub warnings: Vec<String>,
    /// Pfad am Speicherort und Inhalt
    pub files: Vec<(String, Vec<u8>)>,
}

impl Target {
    pub fn new(to: &Location, folder: Option<PathBuf>, token: Option<String>) -> Result<Target> {
        if let Some(f) = folder {
            return Ok(Target::Folder(f));
        }
        if let Location::Releases { home, .. } = to {
            return Target::new(home, None, token);
        }
        let token = token.filter(|t| !t.trim().is_empty()).context("Zum Hochladen fehlt der Zugang: Umgebungsvariable PSYCHOSE_TOKEN setzen")?;
        let token = token.trim().to_string();
        Ok(match to {
            Location::Github { owner, repo, branch, api, .. } => {
                Target::Github { api: format!("{api}/repos/{owner}/{repo}"), repo: format!("{owner}/{repo}"), branch: branch.clone(), token, head: Mutex::new(None) }
            }
            Location::Web { base, .. } => Target::Server { base: base.clone(), token },
            Location::Releases { .. } => unreachable!(),
        })
    }

    /// Prüft den Zugang und merkt sich bei GitHub den Stand, auf dem die neue Version aufbaut.
    pub fn connect(&mut self) -> Result<()> {
        let Target::Github { api, repo, branch, token, head } = self else { return Ok(()) };
        let info = github(Method::Get, api, token, None).with_context(|| format!("Kein Zugriff auf {repo}. Gibt es das Repo und darf der Token hinein?"))?;
        if info["private"].as_bool() != Some(false) {
            bail!("{repo} ist privat, Spieler könnten daraus nicht laden. Bitte ein öffentliches Repo nehmen.");
        }
        let url = format!("{api}/git/ref/heads/{branch}");
        let (code, body) = github_raw(Method::Get, &url, token, None)?;
        let sha = match code {
            200 => serde_json::from_slice::<Value>(&body)?["object"]["sha"].as_str().map(String::from),
            // Ganz leeres Repo: Git braucht einen ersten Commit
            409 => {
                let first = json!({"message": "Repo für das Modpack anlegen", "branch": branch, "content": B64.encode("Modpack-Dateien, erzeugt vom Psychose Updater.\n")});
                github(Method::Put, &format!("{api}/contents/README.md"), token, Some(first))?["commit"]["sha"].as_str().map(String::from)
            }
            404 => bail!("Den Branch {branch} gibt es in {repo} nicht"),
            _ => bail!("GitHub antwortet mit Fehler {code}: {}", http::short(&body)),
        };
        *head.get_mut().unwrap() = Some(sha.context("Unerwartete Antwort von GitHub")?);
        Ok(())
    }

    /// Liest ohne Zwischenspeicher, damit nie auf einem alten Stand aufgebaut wird.
    pub fn read(&self, path: &str) -> Result<Option<Vec<u8>>> {
        match self {
            Target::Github { api, token, head, .. } => {
                let head = head.lock().unwrap().clone().context("Nicht verbunden")?;
                let auth = format!("Bearer {token}");
                http::get_opt(&format!("{api}/contents/{}?ref={head}", encode(path)), &[("authorization", &auth), ("accept", "application/vnd.github.raw+json")], 32 << 20)
            }
            Target::Server { base, .. } => http::get_opt(&format!("{base}/{}", encode(path)), &[("cache-control", "no-cache")], 32 << 20),
            Target::Folder(d) => match fs::read(d.join(path)) {
                Ok(b) => Ok(Some(b)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(e).with_context(|| format!("{path} lesen")),
            },
        }
    }

    /// Lädt alles hoch. `last` (latest.json, app.json oder server-app.json) kommt zuletzt, vorher sehen Spieler nichts von der neuen Version.
    pub fn upload(&self, files: &[(String, Vec<u8>)], last: (&str, &[u8]), message: &str, progress: Progress) -> Result<()> {
        let (all, n) = (files.len() as u64, std::sync::atomic::AtomicU64::new(0));
        let step = |p: &str| progress(Step::of(format!("Lade {p} hoch"), n.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1, all));
        match self {
            Target::Folder(d) => {
                for (p, b) in files {
                    step(p);
                    write_atomic(&d.join(p), b)?;
                }
                write_atomic(&d.join(last.0), last.1)
            }
            Target::Server { base, token } => {
                let auth = format!("Bearer {token}");
                let put = |p: &str, b: &[u8]| -> Result<()> {
                    let (code, body) = http::send(Method::Put, &format!("{base}/{}", encode(p)), &[("authorization", &auth)], b)?;
                    match code {
                        200 | 201 | 204 => Ok(()),
                        401 => bail!("Der Server lehnt den Zugang ab. Stimmt PSYCHOSE_TOKEN?"),
                        // Bis 0.1 nahm der Server nur die direkt folgende Nummer und keine .mrpack an
                        409 if p == "latest.json" => bail!("{} Kommt das jedes Mal, läuft dort noch ein altes „psychose serve“. Dann zuerst das Programm auf dem Server erneuern.", http::short(&body)),
                        404 | 405 => bail!("Der Server nimmt {p} nicht an. Dort muss „psychose serve“ ab Version 0.2.0 laufen."),
                        _ => bail!("{p} hochladen: Fehler {code}: {}", http::short(&body)),
                    }
                };
                parallel(files, |(p, b)| {
                    step(p);
                    put(p, b)
                })?;
                put(last.0, last.1)
            }
            Target::Github { api, branch, token, head, .. } => {
                let mut now = head.lock().unwrap();
                let head = now.as_ref().context("Nicht verbunden")?;
                let sha = |v: Value| v["sha"].as_str().map(String::from).context("Unerwartete Antwort von GitHub");
                let commit = github(Method::Get, &format!("{api}/git/commits/{head}"), token, None)?;
                let mut tree = commit["tree"]["sha"].as_str().context("Unerwartete Antwort von GitHub")?.to_string();
                let last = (last.0.to_string(), last.1.to_vec());
                let (mut batch, mut size) = (Vec::new(), 0);
                let mut flush = |batch: &mut Vec<Value>| -> Result<()> {
                    if !batch.is_empty() {
                        tree = sha(github(Method::Post, &format!("{api}/git/trees"), token, Some(json!({"base_tree": tree, "tree": std::mem::take(batch)})))?)?;
                    }
                    Ok(())
                };
                for (p, b) in files.iter().chain([&last]) {
                    if *p != last.0 {
                        step(p);
                    }
                    let mut e = json!({"path": p, "mode": "100644", "type": "blob"});
                    // Texte gehen gesammelt in einer Anfrage, GitHub begrenzt die Zahl der Schreibzugriffe
                    match std::str::from_utf8(b) {
                        Ok(t) if b.len() < 1 << 20 => {
                            e["content"] = t.into();
                            size += b.len();
                        }
                        _ => {
                            if b.len() > 95 << 20 {
                                bail!("{p} ist zu groß für GitHub (höchstens 95 MB)");
                            }
                            let blob = json!({"content": B64.encode(b), "encoding": "base64"});
                            e["sha"] = sha(github(Method::Post, &format!("{api}/git/blobs"), token, Some(blob))?)?.into();
                        }
                    }
                    batch.push(e);
                    if size > 4 << 20 || batch.len() >= 500 {
                        flush(&mut batch)?;
                        size = 0;
                    }
                }
                flush(&mut batch)?;
                let c = sha(github(Method::Post, &format!("{api}/git/commits"), token, Some(json!({"message": message, "tree": tree, "parents": [head]})))?)?;
                let (code, body) = github_raw(Method::Patch, &format!("{api}/git/refs/heads/{branch}"), token, Some(json!({"sha": c, "force": false})))?;
                match code {
                    200 => {
                        *now = Some(c);
                        Ok(())
                    }
                    422 => bail!("Inzwischen hat jemand anderes etwas veröffentlicht. Bitte noch einmal starten."),
                    _ => bail!("GitHub antwortet mit Fehler {code}: {}", http::short(&body)),
                }
            }
        }
    }
}

fn github_raw(m: Method, url: &str, token: &str, body: Option<Value>) -> Result<(u16, Vec<u8>)> {
    let auth = format!("Bearer {token}");
    let h = [("authorization", auth.as_str()), ("accept", "application/vnd.github+json"), ("x-github-api-version", "2022-11-28"), ("content-type", "application/json")];
    http::send(m, url, &h, &body.map(|b| b.to_string().into_bytes()).unwrap_or_default())
}

fn github(m: Method, url: &str, token: &str, body: Option<Value>) -> Result<Value> {
    let (code, b) = github_raw(m, url, token, body)?;
    match code {
        200 | 201 => Ok(serde_json::from_slice(&b)?),
        401 => bail!("GitHub lehnt den Token ab"),
        403 | 404 => bail!("GitHub verweigert den Zugriff ({code}). Der Token braucht Schreibrecht auf \"Contents\". {}", http::short(&b)),
        _ => bail!("GitHub antwortet mit Fehler {code}: {}", http::short(&b)),
    }
}

/// Sammelt Dateien, Pfade mit `/`. Verknüpfungen werden nicht verfolgt.
fn walk(root: &Path, rel: &str, out: &mut Vec<String>) -> Result<()> {
    let p = root.join(rel);
    let meta = p.symlink_metadata().with_context(|| format!("{} lesen", p.display()))?;
    if meta.is_file() {
        out.push(rel.into());
    } else if meta.is_dir() {
        for e in fs::read_dir(&p)? {
            let name = e?.file_name();
            walk(root, &format!("{rel}/{}", name.to_str().context("Dateiname ist kein gültiger Text")?), out)?;
        }
    }
    Ok(())
}

/// Eindeutige Zugangsdaten. Damit wird nicht veröffentlicht, denn was einmal öffentlich war, bleibt es.
fn certain_secret(text: &str) -> Option<&'static str> {
    // Text nach dem Anfang, der mindestens so viele passende Zeichen haben muss
    let long = |start: &str, n: usize| text.match_indices(start).any(|(i, _)| text[i + start.len()..].chars().take_while(|c| c.is_ascii_alphanumeric() || "_-".contains(*c)).count() >= n);
    if ["ghp_", "gho_", "ghu_", "ghs_", "ghr_", "github_pat_"].iter().any(|s| long(s, 30)) {
        Some("einen GitHub-Token")
    } else if long("discord.com/api/webhooks/", 5) || long("discordapp.com/api/webhooks/", 5) {
        Some("einen Discord-Webhook")
    } else if text.contains("-----BEGIN ") && text.contains("PRIVATE KEY-----") {
        Some("einen privaten Schlüssel")
    } else if serde_json::from_str::<Value>(text).is_ok_and(|v| ["public", "salt", "nonce", "secret"].iter().all(|k| v[k].is_string())) {
        Some("den Admin-Schlüssel")
    } else {
        None
    }
}

/// Hinweis auf Passwörter oder Tokens in Configs, denn alles Veröffentlichte ist für jeden lesbar.
fn looks_secret(text: &str) -> bool {
    text.lines().any(|l| {
        let Some((k, v)) = l.split_once(['=', ':']) else { return false };
        let (k, v) = (k.to_lowercase(), v.trim().trim_matches(['"', '\'', ',', ' ']));
        !k.trim_start().starts_with(['#', '/'])
            && ["password", "passwort", "token", "secret", "api_key", "apikey", "webhook"].iter().any(|w| k.contains(w))
            && v.len() >= 8
            && !v.contains(' ')
    })
}

fn slug(s: &str) -> String {
    let s: String = s.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    s.split('-').filter(|x| !x.is_empty()).collect::<Vec<_>>().join("-")
}

pub(crate) fn category(tags: &[Value]) -> &'static str {
    let has = |t: &[&str]| tags.iter().any(|x| t.contains(&x.as_str().unwrap_or("")));
    match () {
        _ if has(&["library"]) => "Bibliothek",
        _ if has(&["optimization"]) => "Performance",
        _ if has(&["technology", "storage", "transportation"]) => "Technik",
        _ if has(&["worldgen"]) => "Welt",
        _ if has(&["adventure", "mobs", "equipment", "magic"]) => "Abenteuer",
        _ => "Komfort",
    }
}

/// Sucht Mods über ihre Prüfsumme: Prüfsumme → (Version, Projekt)
pub(crate) fn lookup(api: &str, hashes: &[String]) -> Result<BTreeMap<String, (Value, Value)>> {
    if hashes.is_empty() {
        return Ok(BTreeMap::new());
    }
    let body = json!({"hashes": hashes, "algorithm": "sha512"}).to_string();
    let (code, raw) = http::send(Method::Post, &format!("{api}/v2/version_files"), &[("content-type", "application/json")], body.as_bytes()).context("Mods bei Modrinth suchen")?;
    if code != 200 {
        bail!("Modrinth antwortet mit Fehler {code}: {}", http::short(&raw));
    }
    let versions: BTreeMap<String, Value> = serde_json::from_slice(&raw)?;
    let ids: BTreeSet<&str> = versions.values().filter_map(|v| v["project_id"].as_str()).collect();
    let mut projects = BTreeMap::new();
    for part in ids.into_iter().collect::<Vec<_>>().chunks(100) {
        let q = encode(&serde_json::to_string(part)?);
        let list: Vec<Value> = serde_json::from_slice(&http::get(&format!("{api}/v2/projects?ids={q}"), 32 << 20)?)?;
        projects.extend(list.into_iter().filter_map(|p| Some((p["id"].as_str()?.to_string(), p))));
    }
    Ok(versions
        .into_iter()
        .filter_map(|(h, v)| {
            let p = projects.get(v["project_id"].as_str()?)?.clone();
            Some((h, (v, p)))
        })
        .collect())
}

pub struct Draft<'a> {
    pub source: &'a Path,
    pub rules: &'a Rules,
    pub public: &'a Location,
    pub version: &'a str,
    pub notes: &'a str,
    pub modrinth: &'a str,
    pub time: u64,
    pub progress: Progress<'a>,
}

pub fn plan(d: &Draft, target: &Target, key: &SigningKey) -> Result<Plan> {
    let mut keys = d.rules.admins.clone();
    keys.push(sign::public(key));
    (d.progress)(Step::new("Lade die letzte veröffentlichte Version"));
    let before = target.read("latest.json")?.map(|raw| sign::open(&raw, &keys)).transpose()?;
    let mut warnings = Vec::new();
    let old: Meta = match &before {
        // Vorher war es eine .mrpack-Datei. Lässt sie sich nicht lesen, fehlt nur der Vergleich.
        Some(l) if l.format == 2 => previous_meta(l, target, d.public, d.modrinth).unwrap_or_else(|e| {
            warnings.push(format!("Die letzte Version ließ sich nicht lesen: {e:#}"));
            Meta { changelog: l.changelog.clone(), ..Default::default() }
        }),
        Some(l) => previous_meta(l, target, d.public, d.modrinth)?,
        None => Meta::default(),
    };
    if d.version.trim().is_empty() || old.changelog.iter().any(|e| e.version == d.version) {
        bail!("Die Version {:?} gibt es schon oder sie ist leer", d.version);
    }

    let sequence = next_sequence(before.as_ref(), d.time);
    let base = format!("versions/{sequence}-{}", random_hex(4)?);
    let previous = before.as_ref().map(|l| l.version.clone());
    let (mut files, mut index) = (Vec::new(), Vec::new());
    let versions: BTreeMap<String, String> = [("minecraft", &d.rules.minecraft), ("neoforge", &d.rules.neoforge)].into_iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
    let mut meta = Meta { versions: versions.clone(), reports: d.rules.reports.clone(), game: d.rules.server.clone(), ..Default::default() };

    let mut jars = Vec::new();
    for e in fs::read_dir(d.source.join("mods")).with_context(|| format!("In {} gibt es keinen Ordner mods", d.source.display()))? {
        let e = e?;
        let name = e.file_name().to_str().context("Dateiname ist kein gültiger Text")?.to_string();
        let rule = d.rules.mods.iter().find(|r| matches(&r.pattern, &name)).cloned().unwrap_or_default();
        if name.to_lowercase().ends_with(".jar") && e.path().is_file() && !rule.ignore && ![crate::setup::HELPER_FILE, crate::gameserver::MOD_FILE].contains(&&*format!("mods/{name}")) {
            (d.progress)(Step::new(format!("Lese {name}")));
            jars.push((digest_file("sha512", &e.path())?, name, rule));
        }
    }
    jars.sort_by(|a, b| a.1.cmp(&b.1));
    (d.progress)(Step::new(format!("Suche {} Mods bei Modrinth", jars.len())));
    let found = lookup(d.modrinth, &jars.iter().map(|j| j.0.clone()).collect::<Vec<_>>())?;
    let (mut unknown, mut slugs) = (Vec::new(), BTreeSet::new());
    for (hash, file, rule) in jars {
        let hit = found.get(&hash).and_then(|(v, p)| {
            let f = v["files"].as_array()?.iter().find(|f| f["hashes"]["sha512"] == hash.as_str())?;
            Some((f["url"].as_str()?.to_string(), v, p))
        });
        let stem = file[..file.len() - 4].to_string();
        let text = |v: &Value| v.as_str().map(String::from);
        let side = hit.as_ref().map_or(Side::Both, |(_, _, p)| match (p["client_side"].as_str(), p["server_side"].as_str()) {
            (_, Some("unsupported")) => Side::Client,
            (Some("unsupported"), _) => Side::Server,
            _ => Side::Both,
        });
        let url = if let Some(u) = &rule.url {
            http::check_url(u)?;
            u.clone()
        } else if let (Some((u, ..)), false) = (&hit, rule.host) {
            u.clone()
        } else if rule.host {
            let data = fs::read(d.source.join("mods").join(&file))?;
            crate::pruefen::jar(std::io::Cursor::new(&data), &file)?;
            let path = format!("files/{}/{file}", &sha256(&data)[..16]);
            safe_rel(&path)?;
            let url = d.public.url(&path);
            files.push((path, data));
            url
        } else {
            unknown.push(file);
            continue;
        };
        let info = ModInfo {
            name: rule.name.clone().or_else(|| hit.as_ref().and_then(|h| text(&h.2["title"]))).unwrap_or_else(|| stem.clone()),
            version: hit.as_ref().and_then(|h| text(&h.1["version_number"])).unwrap_or_else(|| stem.clone()),
            category: rule.category.clone().unwrap_or_else(|| hit.as_ref().map_or("Komfort", |h| category(h.2["categories"].as_array().map_or(&[], |c| c))).into()),
            side: rule.side.unwrap_or(side),
            optional: rule.optional,
            project: hit.as_ref().and_then(|h| text(&h.1["project_id"])),
        };
        if hit.is_none() {
            warnings.push(format!("{} ist nicht bei Modrinth veröffentlicht. Nur mitliefern, wenn du der Quelle vertraust", info.name));
        }
        let mut update = BTreeMap::new();
        if let Some((_, v, _)) = &hit {
            let t = [("mod-id", &v["project_id"]), ("version", &v["id"])];
            update.insert("modrinth".into(), t.into_iter().filter_map(|(k, v)| Some((k.to_string(), toml::Value::from(v.as_str()?)))).collect());
        }
        let m = ModFile {
            name: info.name.clone(),
            filename: file.clone(),
            side: info.side,
            download: Download { url, hash_format: "sha512".into(), hash: hash.clone() },
            option: rule.optional.then_some(ModOption { optional: true, default: rule.default }),
            update,
        };
        let mut id = slug(&hit.as_ref().and_then(|h| text(&h.2["slug"])).unwrap_or_else(|| info.name.clone()));
        if id.is_empty() || !slugs.insert(id.clone()) {
            warnings.push(format!("{} ist vielleicht doppelt im Ordner mods ({file})", info.name));
            id = format!("{id}-{}", &hash[..8]);
        }
        let (b, h) = to_toml(&m)?;
        let path = format!("mods/{id}.pw.toml");
        index.push(IndexFile { file: path.clone(), hash: h, hash_format: None, metafile: true, preserve: false });
        files.push((format!("{base}/{path}"), b));
        meta.files.insert(format!("mods/{file}"), hash);
        meta.mods.push(info);
    }
    if !unknown.is_empty() {
        return Err(Stop::Unknown(unknown).into());
    }

    (d.progress)(Step::new("Vergleiche Configs"));
    let mut list = Vec::new();
    for i in &d.rules.include {
        let i = i.trim_end_matches('/');
        safe_rel(i)?;
        if i == "mods" || i.starts_with("mods/") {
            bail!("mods wird automatisch erfasst und gehört nicht in include");
        }
        walk(d.source, i, &mut list)?;
    }
    list.sort();
    list.dedup();
    for path in list.into_iter().filter(|p| !d.rules.exclude.iter().any(|x| matches(x, p))) {
        safe_rel(&path)?;
        if let Some(why) = forbidden(&path) {
            bail!("{path} kann nicht ins Modpack: {why}. Trage die Datei unter „Nie mitliefern“ ein.");
        }
        let data = fs::read(d.source.join(&path))?;
        let text = std::str::from_utf8(&data).unwrap_or_default();
        if let Some(what) = certain_secret(text) {
            bail!("{path} enthält {what}. Das Modpack ist öffentlich, deshalb wurde nichts hochgeladen. Nimm ihn heraus oder trage die Datei unter „Nie mitliefern“ ein.");
        }
        if looks_secret(text) {
            warnings.push(format!("{path} enthält vielleicht ein Passwort oder einen Token"));
        }
        if d.rules.force.iter().any(|x| matches(x, &path)) {
            meta.force.insert(path.clone());
        }
        let h = sha256(&data);
        meta.files.insert(path.clone(), h.clone());
        index.push(IndexFile { file: path.clone(), hash: h, hash_format: None, metafile: false, preserve: false });
        files.push((format!("{base}/{path}"), data));
    }

    let changes = diff(&old, &meta);
    if changes.is_empty() {
        return Err(Stop::Unchanged.into());
    }
    meta.changelog = vec![Entry { version: d.version.into(), time: d.time, notes: d.notes.into(), changes: changes.clone() }];
    meta.changelog.extend(old.changelog);

    let (ib, ih) = to_toml(&Index { hash_format: "sha256".into(), files: index })?;
    let (pb, ph) = to_toml(&Pack {
        name: d.rules.name.clone(),
        author: String::new(),
        version: d.version.into(),
        pack_format: DEFAULT_FORMAT.into(),
        index: IndexRef { file: "index.toml".into(), hash_format: "sha256".into(), hash: ih },
        versions,
    })?;
    let mb = serde_json::to_vec_pretty(&meta)?;
    let latest = Latest { format: 1, sequence, previous: Some(before.map_or(0, |l| l.sequence)), version: d.version.into(), path: base.clone(), pack_sha256: ph, meta_sha256: sha256(&mb), changelog: vec![] };
    files.extend([(format!("{base}/index.toml"), ib), (format!("{base}/pack.toml"), pb), (format!("{base}/psychose.json"), mb)]);

    // Der Stand muss sich so lesen lassen, wie ihn die Spieler lesen
    let by: BTreeMap<&str, &Vec<u8>> = files.iter().map(|(p, b)| (p.as_str(), b)).collect();
    Release::load(&latest, |p, _| by.get(p).map(|b| b.to_vec()).with_context(|| format!("{p} fehlt")))?;
    Ok(Plan { previous, latest, changes, warnings, files })
}

/// Zählt mindestens eins weiter und sonst mit der Uhr. So geht der Wechsel zwischen GitHub-Releases und eigenem Server in beide Richtungen.
fn next_sequence(before: Option<&Latest>, time: u64) -> u64 {
    before.map_or(0, |l| l.sequence).saturating_add(1).max(time)
}

/// Stand der letzten Version, egal auf welchem Weg sie veröffentlicht wurde
fn previous_meta(l: &Latest, target: &Target, public: &Location, modrinth: &str) -> Result<Meta> {
    if l.format == 1 {
        let raw = target.read(&format!("{}/psychose.json", l.path))?.context("psychose.json der letzten Version fehlt")?;
        if sha256(&raw) != l.meta_sha256 {
            bail!("psychose.json der letzten Version ist verändert worden");
        }
        return Ok(serde_json::from_slice(&raw)?);
    }
    let tmp = std::env::temp_dir().join(format!("psychose-{}", random_hex(8)?));
    let run = || -> Result<Meta> {
        let file = match target {
            Target::Folder(d) => {
                let file = d.join(&l.path);
                if digest_file("sha256", &file)? != l.pack_sha256 {
                    bail!("Die .mrpack-Datei der letzten Version ist verändert worden");
                }
                file
            }
            _ => releases::fetch(&Latest { path: public.url(&l.path), ..l.clone() }, &tmp)?,
        };
        Ok(Meta { changelog: l.changelog.clone(), ..releases::read(l, &file, modrinth)?.meta })
    };
    let res = run();
    let _ = fs::remove_dir_all(&tmp);
    res
}

/// Eine fertige .mrpack-Datei, die veröffentlicht werden soll
pub struct PackDraft<'a> {
    pub file: &'a Path,
    /// öffentliche Schlüssel weiterer Admins
    pub admins: &'a [String],
    /// eigener Server für Berichte. Er gilt nur, wenn er auch im Modpack steht.
    pub reports: &'a str,
    pub public: &'a Location,
    pub version: &'a str,
    pub notes: &'a str,
    pub modrinth: &'a str,
    pub time: u64,
    pub progress: Progress<'a>,
}

/// Mehr Einträge behält latest.json nicht, und sie muss klein genug zum Laden bleiben
const CHANGELOG: usize = 20;
const LATEST_MAX: usize = 900 << 10;

/// Name in der Adresse: nur Zeichen, die jeder Webserver versteht
fn pack_name(file: &Path) -> String {
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    let stem: String = stem.chars().take(80).map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '-' }).collect();
    let name = format!("{}.mrpack", stem.trim_start_matches('.'));
    if safe_rel(&name).is_ok() && name != ".mrpack" { name } else { "pack.mrpack".into() }
}

const CHUNK: usize = 4 << 20;

/// Die ganze Datei ist öffentlich, auch was der Updater beim Spieler weglässt. Nur in fertige Mods wird nicht hineingesehen.
fn secrets(file: &Path, used: &[Item], warnings: &mut Vec<String>) -> Result<()> {
    let used: BTreeSet<&str> = used.iter().filter_map(|i| match &i.source {
        Fetch::Zip { name, .. } if i.managed.is_none() => Some(name.as_str()),
        _ => None,
    }).collect();
    let mut z = zip::ZipArchive::new(fs::File::open(file)?)?;
    for i in 0..z.len() {
        let mut e = z.by_index(i)?;
        let name = e.name().to_string();
        if e.is_dir() || name.to_ascii_lowercase().ends_with(".jar") {
            continue;
        }
        let (mut data, mut warned) = (Vec::new(), !used.contains(name.as_str()));
        loop {
            let n = e.by_ref().take(CHUNK as u64).read_to_end(&mut data)?;
            let text = String::from_utf8_lossy(&data);
            if let Some(what) = certain_secret(&text) {
                bail!("{name} enthält {what}. Das Modpack ist öffentlich, deshalb wurde nichts hochgeladen. Bitte beim Export abwählen.");
            }
            if !warned && std::str::from_utf8(&data).is_ok() && looks_secret(&text) {
                warnings.push(format!("{name} enthält vielleicht ein Passwort oder einen Token"));
                warned = true;
            }
            if n < CHUNK {
                break;
            }
            // Überlappen, falls etwas genau auf der Grenze liegt
            data.drain(..data.len() - 1024);
        }
    }
    Ok(())
}

/// Wie `plan`, aber für eine .mrpack-Datei: Sie wird so geprüft, wie die Spieler sie lesen, und als Ganzes hochgeladen.
pub fn plan_pack(d: &PackDraft, target: &Target, key: &SigningKey) -> Result<Plan> {
    if matches!(d.public, Location::Releases { .. }) {
        bail!("Bei „release:“ lädst du die .mrpack-Datei selbst als Release auf GitHub hoch. Zum Veröffentlichen von hier trage die Adresse deines Servers oder ein GitHub-Repo ein.");
    }
    let mut keys = d.admins.to_vec();
    keys.push(sign::public(key));
    let size = fs::metadata(d.file).with_context(|| format!("{} lesen", d.file.display()))?.len();
    let limit = if matches!(target, Target::Server { .. }) { crate::serve::MAX } else { 4 << 30 };
    if size > limit {
        bail!("Die Datei ist zu groß, höchstens {} MB", limit >> 20);
    }
    (d.progress)(Step::new("Lade die letzte veröffentlichte Version"));
    let before = target.read("latest.json")?.map(|raw| sign::open(&raw, &keys)).transpose()?;
    (d.progress)(Step::new("Lese das Modpack"));
    let data = fs::read(d.file).with_context(|| format!("{} lesen", d.file.display()))?;
    let hash = sha256(&data);
    if before.as_ref().is_some_and(|l| l.format == 2 && l.pack_sha256 == hash) {
        return Err(Stop::Unchanged.into());
    }
    let mut warnings = Vec::new();
    let old = before.as_ref().map(|l| previous_meta(l, target, d.public, d.modrinth));
    // Ohne die letzte Version fehlt nur der Vergleich, das hält nichts auf
    let (old, compare) = match old {
        None => (Meta::default(), true),
        Some(Ok(m)) => (m, true),
        // Der Changelog steht nur dort, ohne ihn wäre er für immer weg
        Some(Err(e)) if before.as_ref().is_some_and(|l| l.format == 1) => return Err(e.context("Die letzte Version ließ sich nicht lesen")),
        Some(Err(e)) => {
            warnings.push(format!("Die Änderungen ließen sich nicht vergleichen: {e:#}"));
            (Meta { changelog: before.as_ref().map(|l| l.changelog.clone()).unwrap_or_default(), ..Default::default() }, false)
        }
    };
    if d.version.trim().is_empty() || old.changelog.iter().any(|e| e.version == d.version) {
        bail!("Die Version {:?} gibt es schon oder sie ist leer", d.version);
    }

    let sequence = next_sequence(before.as_ref(), d.time);
    let mut latest = Latest {
        format: 2,
        sequence,
        previous: Some(before.as_ref().map_or(0, |l| l.sequence)),
        version: d.version.into(),
        path: format!("packs/{sequence}-{}/{}", random_hex(4)?, pack_name(d.file)),
        pack_sha256: hash.clone(),
        meta_sha256: String::new(),
        changelog: vec![],
    };
    (d.progress)(Step::new("Prüfe das Modpack"));
    let release = releases::read(&latest, d.file, d.modrinth)?;
    secrets(d.file, &release.items, &mut warnings)?;
    if digest_file("sha256", d.file)? != hash {
        bail!("Die Datei wird gerade verändert. Bitte noch einmal starten.");
    }
    if !d.reports.is_empty() && release.meta.reports != d.reports {
        warnings.push(format!("Berichte gehen nicht an {}. Das gilt nur, wenn im Modpack in config/psychose-regeln.toml steht: reports = \"{}\"", d.reports, d.reports));
    }
    for m in release.meta.mods.iter().filter(|m| m.project.is_none()) {
        warnings.push(format!("{} ist nicht bei Modrinth veröffentlicht. Nur mitliefern, wenn du der Quelle vertraust", m.name));
    }
    let changes = if compare { diff(&old, &release.meta) } else { vec![] };
    latest.changelog = vec![Entry { version: d.version.into(), time: d.time, notes: d.notes.into(), changes: changes.clone() }];
    latest.changelog.extend(old.changelog);
    latest.changelog.truncate(CHANGELOG);
    while latest.changelog.len() > 1 && sign::seal(&latest, key)?.len() > LATEST_MAX {
        latest.changelog.pop();
    }
    if sign::seal(&latest, key)?.len() > LATEST_MAX {
        bail!("Der Text zur Version ist zu lang");
    }
    let previous = before.map(|l| l.version);
    Ok(Plan { previous, changes, warnings, files: vec![(latest.path.clone(), data)], latest })
}

/// Changelog aus dem Vergleich zweier Versionen
pub(crate) fn diff(old: &Meta, new: &Meta) -> Vec<Change> {
    let id = |m: &ModInfo| m.project.clone().unwrap_or_else(|| m.name.clone());
    let of = |m: &Meta| -> BTreeMap<String, ModInfo> { m.mods.iter().map(|x| (id(x), x.clone())).collect() };
    let (a, b) = (of(old), of(new));
    let mut out = Vec::new();
    let mut add = |kind, text| out.push(Change { kind, text });
    if old.reports != new.reports && !(old.changelog.is_empty() && new.reports.is_empty()) {
        add(Kind::Change, if new.reports.is_empty() { "Fehlerberichte abgeschaltet".into() } else { format!("Fehlerberichte gehen an {}", new.reports) });
    }
    if old.game.address != new.game.address {
        add(Kind::Change, if new.game.is_empty() { "Server entfernt".into() } else { format!("Serveradresse: {}", new.game.address) });
    }
    if old.game.restarts != new.game.restarts {
        add(Kind::Change, if new.game.restarts.is_empty() { "Keine festen Neustarts mehr".into() } else { format!("Der Server startet täglich neu: {}", new.game.restarts.join(", ")) });
    }
    if (&old.game.name, &old.game.zone) != (&new.game.name, &new.game.zone) && old.game.address == new.game.address && old.game.restarts == new.game.restarts {
        add(Kind::Change, "Angaben zum Server".into());
    }
    for (k, name) in [("minecraft", "Minecraft"), ("neoforge", "NeoForge")] {
        if let (Some(o), Some(n)) = (old.versions.get(k), new.versions.get(k))
            && o != n
        {
            add(Kind::Change, format!("{name} {o} auf {n}"));
        }
    }
    for (k, m) in &b {
        match a.get(k) {
            None => add(Kind::Add, format!("{} {}", m.name, m.version)),
            Some(o) if o.version != m.version => add(Kind::Change, format!("{} {} auf {}", m.name, o.version, m.version)),
            Some(o) if (o.side, o.optional, &o.category) != (m.side, m.optional, &m.category) => add(Kind::Change, format!("{}: Einordnung", m.name)),
            _ => {}
        }
    }
    for (k, m) in &a {
        if !b.contains_key(k) {
            add(Kind::Remove, m.name.clone());
        }
    }
    let changed: BTreeSet<&String> = old.files.keys().chain(new.files.keys()).filter(|p| old.files.get(*p) != new.files.get(*p)).collect();
    let (jars, configs): (Vec<&String>, Vec<_>) = changed.into_iter().partition(|p| p.starts_with("mods/"));
    // Gleiche Versionsnummer, aber andere Datei
    for p in jars {
        if old.files.contains_key(p) && new.files.contains_key(p) {
            add(Kind::Change, format!("{} (neue Datei)", &p[5..]));
        }
    }
    if !configs.is_empty() || old.force != new.force {
        add(Kind::Change, if configs.len() > 1 { format!("Einstellungen: {} Dateien", configs.len()) } else { "Einstellungen: eine Datei".into() });
    }
    out.sort_by_key(|c| c.kind as u8);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geheimnisse() {
        assert!(looks_secret("a=1\nbotToken = \"abcdefgh123\"") && looks_secret("\"password\": \"hunter2hunter2\","));
        for t in [format!("x = \"ghp_{}\"", "a1".repeat(18)), format!("url: https://discord.com/api/webhooks/{}/abc", 123456), r#"{"public":"a","salt":"b","nonce":"c","secret":"d"}"#.into()] {
            assert!(certain_secret(&t).is_some(), "{t}");
        }
        assert!(certain_secret("ghp_ kurz\nhttps://discord.com/api/webhooks/\nßghp_").is_none());
        assert!(!looks_secret("token = \"\"\n# password = abcdefghij\nuseToken = true"));
    }
}
