//! Admin-Bereich der App: Schlüssel entsperren, Instanz vergleichen, veröffentlichen.
use crate::{pruefen, appupdate, discord, engine::{Engine, parse_invite}, history, http, launchers::*, link, location::Location, pack::Change, publish::*, releases, setup::Quelle, sign, status::GameServer, step::Step, update::read_json, util::*, vorgabe};
use anyhow::{Context, Result, bail};
use ed25519_dalek::SigningKey;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{collections::BTreeSet, fs, path::{Path, PathBuf}, time::{Duration, Instant, UNIX_EPOCH}};

#[derive(Default)]
pub struct Admin {
    key: Option<SigningKey>,
    wrong: u32,
    blocked: Option<Instant>,
    /// Änderungen, die der Admin zuletzt gesehen hat
    seen: Option<Vec<String>>,
    /// zuletzt geprüfte .mrpack-Datei
    pack: Option<Checked>,
}

/// Was der Admin beim Prüfen gesehen hat. Nur genau das wird veröffentlicht.
#[derive(Clone, PartialEq)]
struct Checked {
    file: PathBuf,
    sha256: String,
    previous: Option<u64>,
    changes: Vec<String>,
    warnings: Vec<String>,
}

impl Checked {
    fn new(file: &Path, p: &Plan) -> Checked {
        Checked { file: file.into(), sha256: p.latest.pack_sha256.clone(), previous: p.latest.previous, changes: p.changes.iter().map(Change::to_string).collect(), warnings: p.warnings.clone() }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Conf {
    source: Option<PathBuf>,
    /// Adresse, von der die Spieler laden
    to: String,
    /// statt hochzuladen in diesen Ordner schreiben
    folder: Option<PathBuf>,
}

fn args<T: DeserializeOwned>(v: Value) -> Result<T> {
    serde_json::from_value(v).context("Ungültige Eingabe")
}

/// Nächste Versionsnummer: 4.2 → 4.3
fn bump(v: Option<&str>) -> String {
    let Some(v) = v else { return "1.0".into() };
    let cut = v.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    match v[cut..].parse::<u64>() {
        Ok(n) => format!("{}{}", &v[..cut], n + 1),
        Err(_) => format!("{v}.1"),
    }
}

/// Muster, das auch die nächste Version derselben Mod trifft: `mod-1.2.jar` → `mod-*.jar`
fn pattern(file: &str) -> String {
    match file.find(|c: char| c.is_ascii_digit()) {
        Some(n) if n >= 4 && file[..n].ends_with(['-', '_', ' ', '+']) => format!("{}*.jar", &file[..n]),
        _ => file.into(),
    }
}

/// Minecraft- und NeoForge-Version aus den Dateien des Launchers
fn versions_of(dir: &Path) -> Option<(String, String)> {
    let text = |v: &Value| v.as_str().map(String::from);
    if let Ok(Some(v)) = read_json::<Value>(&dir.parent()?.join("mmc-pack.json")) {
        let get = |uid: &str| v["components"].as_array()?.iter().find(|c| c["uid"] == uid).and_then(|c| text(&c["version"]));
        return Some((get("net.minecraft")?, get("net.neoforged")?));
    }
    let v: Value = read_json(&dir.join("minecraftinstance.json")).ok()??;
    let neo = v["baseModLoader"]["name"].as_str()?.strip_prefix("neoforge-")?.to_string();
    Some((text(&v["gameVersion"]).or_else(|| text(&v["baseModLoader"]["minecraftVersion"]))?, neo))
}

/// Instanzen mit Mods in allen gefundenen Launchern, zuletzt geänderte zuerst
fn sources(dirs: &Dirs) -> Vec<Value> {
    let mut out = Vec::new();
    for l in dirs.detect() {
        let mut places: Vec<PathBuf> = l.roots.iter().filter_map(|r| fs::read_dir(r).ok()).flatten().flatten().map(|e| e.path()).collect();
        if l.kind == Kind::Minecraft {
            places.push(l.data.clone());
        }
        for p in places {
            let Some(dir) = ["minecraft", ".minecraft", "instance", ""].iter().map(|s| if s.is_empty() { p.clone() } else { p.join(s) }).find(|d| d.join("mods").is_dir()) else { continue };
            let jars = fs::read_dir(dir.join("mods")).into_iter().flatten().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "jar")).count();
            let time = fs::metadata(dir.join("mods")).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
            if jars > 0 {
                out.push((time, json!({"name": p.file_name().unwrap_or_default().to_string_lossy(), "launcher": l.kind.name(), "dir": dir, "mods": jars})));
            }
        }
    }
    out.sort_by_key(|x| std::cmp::Reverse(x.0));
    out.into_iter().map(|x| x.1).collect()
}

impl Engine {
    fn admin_dir(&self) -> PathBuf {
        self.dirs.app.join("admin")
    }
    fn key_file(&self) -> PathBuf {
        self.admin_dir().join("admin.key.json")
    }
    pub(crate) fn has_admin(&self) -> bool {
        self.key_file().is_file()
    }
    fn conf(&self) -> Result<Conf> {
        Ok(read_json(&self.admin_dir().join("veroeffentlichen.json"))?.unwrap_or_default())
    }
    fn save_conf(&self, c: &Conf) -> Result<()> {
        write_atomic(&self.admin_dir().join("veroeffentlichen.json"), &serde_json::to_vec_pretty(c)?)
    }

    fn rules(&self) -> Result<Rules> {
        match fs::read_to_string(self.admin_dir().join("pack-regeln.toml")) {
            Ok(t) => toml::from_str(&t).context("pack-regeln.toml ist ungültig"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let v = |k: &str| self.pack().and_then(|p| p.versions.get(k).cloned());
                Ok(Rules {
                    name: "Psychose".into(),
                    minecraft: v("minecraft").unwrap_or_else(|| "1.21.1".into()),
                    neoforge: v("neoforge").unwrap_or_default(),
                    include: vec!["config".into()],
                    exclude: vec!["*.bak".into(), "*.log".into()],
                    ..Default::default()
                })
            }
            Err(e) => Err(e).context("pack-regeln.toml lesen"),
        }
    }
    fn save_rules(&self, r: &Rules) -> Result<()> {
        write_atomic(&self.admin_dir().join("pack-regeln.toml"), toml::to_string_pretty(r)?.as_bytes())
    }

    fn admin(&self) -> std::sync::MutexGuard<'_, Admin> {
        self.admin.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn key(&self) -> Result<SigningKey> {
        self.admin().key.clone().context("Der Admin-Bereich ist gesperrt")
    }

    fn secret(&self, file: &str) -> Result<Option<String>> {
        match fs::read_to_string(self.admin_dir().join(file)) {
            Ok(t) => sign::reveal(&self.key()?, &t).map(Some),
            Err(_) => Ok(None),
        }
    }
    fn token(&self) -> Result<Option<String>> {
        self.secret("zugang.txt")
    }

    fn unlock(&self, code: &str) -> Result<Value> {
        if !self.key_file().is_file() {
            return Ok(json!({"missing": true}));
        }
        if self.admin().blocked.is_some_and(|t| t > Instant::now()) {
            bail!("Zu viele Versuche. Warte einen Moment.");
        }
        match sign::unlock(&self.key_file(), code) {
            Ok(k) => *self.admin() = Admin { key: Some(k), ..Default::default() },
            Err(e) => {
                let mut a = self.admin();
                a.wrong += 1;
                if a.wrong.is_multiple_of(3) {
                    a.blocked = Some(Instant::now() + Duration::from_secs(10 * u64::from(a.wrong / 3)));
                }
                return Err(e);
            }
        }
        Ok(json!({}))
    }

    pub(crate) fn admin_call(&self, name: &str, v: Value) -> Result<Value> {
        #[derive(Deserialize)]
        struct Code {
            code: String,
            file: Option<PathBuf>,
        }
        if name == "unlock" {
            return self.unlock(&args::<Code>(v)?.code);
        }
        if name == "create" || name == "import" {
            let c: Code = args(v)?;
            let to = self.key_file();
            fs::create_dir_all(self.admin_dir())?;
            if to.exists() {
                bail!("Auf diesem Gerät gibt es schon einen Admin-Schlüssel");
            }
            if name == "create" {
                sign::generate(&to, &c.code)?;
            } else {
                let from = c.file.context("Datei fehlt")?;
                sign::unlock(&from, &c.code)?; // nur übernehmen, wenn der Code passt
                write_atomic(&to, &fs::read(from)?)?;
            }
            self.log_admin(if name == "create" { "Admin-Schlüssel angelegt" } else { "Admin-Schlüssel übernommen" }, vec![to.display().to_string()]);
            return self.unlock(&c.code);
        }
        let key = self.key()?;
        match name {
            "lock" => {
                *self.admin() = Admin::default();
                Ok(Value::Null)
            }
            "status" => self.admin_status(&key),
            "config" => self.admin_config(&key, v),
            "compare" => self.compare(&key),
            "rule" => self.admin_rule(v),
            "category" => {
                #[derive(Deserialize)]
                struct A {
                    path: String,
                    category: String,
                }
                let a: A = args(v)?;
                let file = a.path.strip_prefix("mods/").context("Das ist keine Mod")?;
                self.edit_rule(file, |r| r.category = Some(a.category.clone()))
            }
            "add" => {
                #[derive(Deserialize)]
                struct A {
                    files: Vec<PathBuf>,
                }
                let to = self.conf()?.source.context("Es ist noch keine Instanz ausgewählt")?;
                self.add_mods(&args::<A>(v)?.files, &to)
            }
            "publish" => self.publish(&key, v),
            "pack" => self.admin_pack(&key, v),
            "mirror" => self.admin_mirror(&key),
            "test" => self.admin_test(&key),
            "preset" => self.preset(&key),
            "app" => {
                let c = self.conf()?;
                if c.to.is_empty() {
                    return Ok(Value::Null);
                }
                let from: Location = c.to.parse()?;
                let keys = self.admin_keys(&key)?;
                let (app, server) = (appupdate::latest(&from, &keys)?, appupdate::latest_index(appupdate::SERVER_INDEX, &from, &keys)?);
                if app.is_none() && server.is_none() {
                    return Ok(Value::Null);
                }
                let links = |r: &Option<appupdate::AppRelease>| -> serde_json::Map<String, Value> {
                    r.iter().flat_map(|r| &r.files).map(|(os, f)| (os.trim_start_matches("server-").into(), from.url(&f.path).into())).collect()
                };
                Ok(json!({"version": app.as_ref().map(|r| &r.app), "links": links(&app), "server": server.as_ref().map(|r| &r.app), "server_links": links(&server)}))
            }
            "app_publish" => self.publish_app(&key, v),
            "reports" => {
                // Berichte können an beiden Orten liegen, das Kürzel sagt beim Öffnen, an welchem
                let mut list: Option<Vec<Value>> = None;
                if let Some((base, auth)) = self.report_box()? {
                    let (code, body) = http::send(http::Method::Get, &format!("{base}/berichte"), &[("authorization", &auth)], &[])?;
                    match code {
                        // Ein reiner Webserver antwortet hier vielleicht mit seiner Startseite
                        200 => list = serde_json::from_slice(&body).ok(),
                        401 => bail!("Der Server lehnt den Zugang ab"),
                        _ => {}
                    }
                }
                let game = self.game_address()?;
                if !game.is_empty() {
                    match link::list(&game, &key) {
                        Ok(Some(l)) => {
                            let more = l.iter().map(|e| {
                                let mut v = serde_json::to_value(e)?;
                                v["id"] = format!("mc-{}", e.id).into();
                                Ok(v)
                            });
                            list.get_or_insert_default().extend(more.collect::<Result<Vec<_>>>()?);
                        }
                        Err(e) if list.is_none() => return Err(e),
                        _ => {}
                    }
                }
                Ok(list.map_or(json!({"off": true}), |mut l| {
                    // Schreiben darf jeder, auch an der App vorbei
                    for (k, max) in [("title", 160), ("from", pruefen::NAME), ("cause", 400)] {
                        l.iter_mut().filter(|x| x.is_object()).for_each(|x| x[k] = pruefen::plain(x[k].as_str().unwrap_or_default(), max, false).into());
                    }
                    l.sort_by_key(|x| std::cmp::Reverse(x["time"].as_u64()));
                    json!({"list": l})
                }))
            }
            "report" | "report_done" => {
                let id = v["id"].as_str().unwrap_or_default();
                if let Some(id) = id.strip_prefix("mc-") {
                    let game = self.game_address()?;
                    if name == "report" {
                        return Ok(json!({"text": pruefen::plain(&link::get(&game, &key, id)?, crate::report::MAX, true)}));
                    }
                    link::delete(&game, &key, id)?;
                    return Ok(json!({}));
                }
                let id = Some(id).filter(|i| !i.is_empty() && i.chars().all(|c| c.is_ascii_hexdigit())).context("Ungültiger Bericht")?;
                let (base, auth) = self.report_box()?.context("Kein Server für Berichte")?;
                let m = if name == "report" { http::Method::Get } else { http::Method::Delete };
                let (code, body) = http::send(m, &format!("{base}/berichte/{id}"), &[("authorization", &auth)], &[])?;
                if code != 200 {
                    bail!("Der Server antwortet mit Fehler {code}: {}", http::short(&body));
                }
                Ok(json!({"text": pruefen::plain(&String::from_utf8_lossy(&body), crate::report::MAX, true)}))
            }
            _ => bail!("Unbekannter Befehl admin_{name}"),
        }
    }

    /// Adresse und Zugang des Servers, der Berichte sammelt. Der Zugang geht nur an den Ort, für den er gespeichert wurde.
    fn report_box(&self) -> Result<Option<(String, String)>> {
        let (c, r) = (self.conf()?, self.rules()?);
        let (base, file) = match c.to.parse() {
            _ if !r.reports.is_empty() => (r.reports, "berichte.txt"),
            Ok(Location::Web { base, .. }) => (base, "zugang.txt"),
            _ => return Ok(None),
        };
        Ok(self.secret(file)?.map(|t| (base, format!("Bearer {t}"))))
    }

    fn admin_keys(&self, key: &SigningKey) -> Result<Vec<String>> {
        let mut keys = self.rules()?.admins;
        keys.push(sign::public(key));
        Ok(keys)
    }

    /// Verteilt eine neue Version der App an alle Spieler.
    fn publish_app(&self, key: &SigningKey, v: Value) -> Result<Value> {
        #[derive(Deserialize)]
        struct A {
            files: Vec<PathBuf>,
        }
        let list = args::<A>(v)?.files;
        let c = self.conf()?;
        if c.to.is_empty() {
            bail!("Bitte zuerst eintragen, wo das Modpack liegen soll");
        }
        let r = self.job("App wird verteilt", |say| {
            let target = self.open_target(&c.to.parse()?, c.folder, say)?;
            let before = target.read(appupdate::INDEX)?.map(|raw| appupdate::open(&raw, &self.admin_keys(key)?)).transpose()?;
            let (r, files) = appupdate::prepare(&list, before.as_ref(), history::now())?;
            target.upload(&files, (appupdate::INDEX, &sign::seal(&r, key)?), &format!("App {}", r.app), say)?;
            Ok(r)
        })?;
        self.log_admin(&format!("App {} verteilt", r.app), r.files.keys().cloned().collect());
        Ok(json!({"version": r.app}))
    }

    fn open_target(&self, to: &Location, folder: Option<PathBuf>, say: &(dyn Fn(Step) + Sync)) -> Result<Target> {
        let mut target = Target::new(to, folder, self.token()?).map_err(|_| anyhow::anyhow!("Zum Hochladen fehlt noch der Zugang"))?;
        say(Step::new("Verbinde mit dem Speicherort"));
        target.connect()?;
        Ok(target)
    }

    /// Holt App und Server-Programm aus den Releases des Projekts auf den eigenen Speicherort.
    fn admin_mirror(&self, key: &SigningKey) -> Result<Value> {
        let c = self.conf()?;
        if c.to.is_empty() {
            bail!("Bitte zuerst eintragen, wo das Modpack liegen soll");
        }
        let (app, server) = self.job("Updater wird kopiert", |say| {
            let target = self.open_target(&c.to.parse()?, c.folder, say)?;
            appupdate::mirror(&self.project, &target, &self.admin_keys(key)?, key, history::now(), say)
        })?;
        let lines: Vec<String> = [("App", &app), ("Server-Programm", &server)].iter().filter_map(|(n, v)| Some(format!("{n} {}", v.as_ref()?))).collect();
        if !lines.is_empty() {
            self.log_admin("Updater auf den eigenen Speicherort kopiert", lines);
        }
        Ok(json!({"app": app, "server": server}))
    }

    /// Prüft, ob Spieler von der Adresse laden können und ob das Hochladen klappen würde.
    fn admin_test(&self, key: &SigningKey) -> Result<Value> {
        let c = self.conf()?;
        let said = |ok: bool, text: String| Ok(json!({"ok": ok, "text": text}));
        if c.to.is_empty() {
            return said(false, "Trage zuerst ein, wo das Modpack liegt.".into());
        }
        let from: Location = c.to.parse()?;
        if let Location::Releases { .. } = from {
            return match from.latest(&[]) {
                Ok(l) => said(true, format!("Version {} ist erreichbar.", l.version)),
                Err(e) => said(false, format!("{e:#}")),
            };
        }
        let raw = match http::get_opt(&from.url("latest.json"), &[("cache-control", "no-cache")], 1 << 20) {
            Ok(r) => r,
            Err(e) => return said(false, format!("Die Adresse ist nicht erreichbar: {e:#}")),
        };
        let found = match &raw {
            None => "Die Adresse ist erreichbar. Dort ist noch nichts veröffentlicht.".to_string(),
            Some(r) if serde_json::from_slice::<Value>(r).is_err() => return said(false, "Statt latest.json kommt dort etwas anderes, zum Beispiel eine Webseite. Zeigt die Adresse auf den richtigen Ordner?".into()),
            Some(r) => match sign::open(r, &self.admin_keys(key)?) {
                Ok(l) => format!("Version {} ist erreichbar.", l.version),
                Err(e) => return said(false, format!("Dort liegt eine latest.json, die nicht passt: {e:#}")),
            },
        };
        if let Some(dir) = &c.folder {
            // Einmal wirklich schreiben, die Rechte allein sagen wenig
            let probe = dir.join(format!("psychose-test-{}.tmp", random_hex(4)?));
            if !dir.is_dir() || fs::write(&probe, "").is_err() {
                return said(false, format!("{found} In den Ordner {} lässt sich nicht schreiben. Gibt es ihn und darfst du hinein?", dir.display()));
            }
            let _ = fs::remove_file(probe);
            return match fs::read(dir.join("latest.json")) {
                Ok(local) if raw.as_ref() != Some(&local) => said(false, format!("{found} Im Ordner liegt ein anderer Stand. Lade den Inhalt des Ordners noch auf den Webserver hoch.")),
                _ => said(true, found),
            };
        }
        let (Location::Web { base, .. }, Some(token)) = (&from, self.token()?) else { return said(true, found) };
        // `psychose serve` lehnt einen falschen Zugang ab und kennt diese Datei nicht
        match http::send(http::Method::Put, &format!("{base}/zugang-test"), &[("authorization", &format!("Bearer {token}"))], &[]) {
            Ok((404, _)) => said(true, format!("{found} Der Zugang zum Hochladen stimmt.")),
            Ok((401, _)) => said(false, format!("{found} Der Server lehnt den Zugang ab. Stimmt das Token?")),
            Ok(_) => said(false, format!("{found} Dieser Server nimmt keine Uploads an. Trage unten einen „Ordner“ ein und lade ihn selbst hoch.")),
            Err(e) => said(false, format!("{found} Das Hochladen ließ sich nicht prüfen: {e:#}")),
        }
    }

    /// Erzeugt Config-Datei und Einladungscode. Beide gehören zusammen, ein neuer Code braucht auch eine neue Datei.
    fn preset(&self, key: &SigningKey) -> Result<Value> {
        let to = self.conf()?.to;
        if to.is_empty() {
            bail!("Trage zuerst ein, wo das Modpack liegt");
        }
        let (text, code) = vorgabe::create(&Engine::invite(&to, &self.admin_keys(key)?.into_iter().collect()))?;
        write_atomic(&self.admin_dir().join("einladung.txt"), sign::hide(key, &code)?.as_bytes())?;
        write_atomic(&self.admin_dir().join(vorgabe::FILE), text.as_bytes())?;
        Ok(json!({}))
    }

    /// Adresse des Minecraft-Servers. Bei Releases steht sie im Modpack.
    fn game_address(&self) -> Result<String> {
        Ok(Some(self.rules()?.server.address).filter(|a| !a.is_empty()).or_else(|| Some(self.pack()?.game.address)).unwrap_or_default())
    }

    fn log_admin(&self, title: &str, lines: Vec<String>) {
        let _ = history::add(&self.dirs, "Admin", title, lines, false);
    }

    fn admin_status(&self, key: &SigningKey) -> Result<Value> {
        let (mut c, mut r) = (self.conf()?, self.rules()?);
        let list = sources(&self.dirs);
        // Quelle und Adresse selbst finden, solange der Admin nichts anderes gewählt hat
        if c.source.is_none() {
            c.source = list.first().and_then(|s| s["dir"].as_str()).map(PathBuf::from);
        }
        if c.to.is_empty() {
            c.to = self.quelle().map(|q| q.from).unwrap_or_default();
        }
        self.save_conf(&c)?;
        if let Some((mc, neo)) = c.source.as_deref().and_then(versions_of)
            && (&r.minecraft, &r.neoforge) != (&mc, &neo)
        {
            (r.minecraft, r.neoforge) = (mc, neo);
            self.save_rules(&r)?;
        }
        let public = sign::public(key);
        let mut keys: BTreeSet<String> = r.admins.iter().cloned().collect();
        keys.insert(public.clone());
        let invite = (!c.to.is_empty()).then(|| Engine::invite(&c.to, &keys));
        let file = self.admin_dir().join(vorgabe::FILE);
        let preset = self.secret("einladung.txt")?.filter(|code| {
            let q = fs::read_to_string(&file).ok().and_then(|t| vorgabe::open(&t, code).ok());
            invite.is_some() && q.is_some_and(|q| Engine::invite(&q.from, &q.keys.into_iter().collect()) == invite.clone().unwrap_or_default())
        }).map(|code| json!({"code": code, "file": file}));
        let release = matches!(c.to.parse(), Ok(Location::Releases { .. }));
        let server = (!c.to.is_empty()).then(|| format!("./psychose update --side server --dir /pfad/zum/server --einladung '{}'", invite.as_deref().unwrap_or_default()));
        Ok(json!({"public": public, "source": c.source, "to": c.to, "folder": c.folder, "token": self.token()?.is_some(), "discord": self.secret("discord.txt")?.is_some(), "sources": list,
            "minecraft": r.minecraft, "neoforge": r.neoforge, "reports": r.reports, "game": r.server, "include": r.include, "exclude": r.exclude, "invite": invite, "server": server, "release": release, "preset": preset, "address": self.game_address()?, "unknown": self.pack().map(|p| p.mods.into_iter().filter(|m| !m.known).map(|m| m.name).collect::<Vec<_>>()),
            "key_file": self.key_file(), "rules_file": self.admin_dir().join("pack-regeln.toml")}))
    }

    fn admin_config(&self, key: &SigningKey, v: Value) -> Result<Value> {
        #[derive(Deserialize)]
        struct A {
            source: Option<PathBuf>,
            to: Option<String>,
            folder: Option<String>,
            token: Option<String>,
            reports: Option<String>,
            reports_token: Option<String>,
            discord: Option<String>,
            #[serde(default)]
            discord_off: bool,
            game: Option<GameServer>,
            minecraft: Option<String>,
            neoforge: Option<String>,
            include: Option<Vec<String>>,
            exclude: Option<Vec<String>>,
        }
        let a: A = args(v)?;
        let (mut c, mut r) = (self.conf()?, self.rules()?);
        if let Some(s) = a.source {
            let dir = [s.clone(), s.join("minecraft"), s.join(".minecraft"), s.join("instance")].into_iter().find(|d| d.join("mods").is_dir()).context("In diesem Ordner gibt es keinen Ordner mods")?;
            c.source = Some(dir);
        }
        if let Some(t) = a.to {
            let t = t.trim().trim_end_matches('/').to_string();
            // „besitzer/repo“ allein meint das Repo mit den Modpack-Releases
            let t = if t.contains(':') || t.is_empty() { t } else { format!("release:{t}") };
            t.parse::<Location>()?;
            if t != c.to {
                // Ein Zugang gilt nur für den Ort, für den er eingegeben wurde
                let _ = fs::remove_file(self.admin_dir().join("zugang.txt"));
            }
            c.to = t;
        }
        if let Some(f) = a.folder {
            c.folder = (!f.is_empty()).then(|| PathBuf::from(f));
        }
        if let Some(t) = a.reports {
            let t = t.trim().trim_end_matches('/').to_string();
            if !t.is_empty() {
                http::check_url(&t)?;
            }
            if t != r.reports {
                let _ = fs::remove_file(self.admin_dir().join("berichte.txt"));
            }
            r.reports = t;
        }
        if let Some(mut g) = a.game {
            g.address = g.address.trim().into();
            g.check()?;
            r.server = g;
        }
        r.minecraft = a.minecraft.unwrap_or(r.minecraft);
        r.neoforge = a.neoforge.unwrap_or(r.neoforge);
        r.include = a.include.unwrap_or(r.include);
        r.exclude = a.exclude.unwrap_or(r.exclude);
        if let Some(d) = a.discord.as_deref().map(str::trim).filter(|d| !d.is_empty()) {
            discord::check(d)?;
        }
        if a.discord_off {
            let _ = fs::remove_file(self.admin_dir().join("discord.txt"));
        }
        self.save_conf(&c)?;
        self.save_rules(&r)?;
        for (t, file) in [(a.token, "zugang.txt"), (a.discord, "discord.txt"), (a.reports_token, "berichte.txt")] {
            if let Some(t) = t.filter(|t| !t.trim().is_empty()) {
                write_atomic(&self.admin_dir().join(file), sign::hide(key, t.trim())?.as_bytes())?;
            }
        }
        {
            let mut a = self.admin();
            (a.seen, a.pack) = (None, None);
        }
        // Bei Releases gibt es kein Veröffentlichen in der App, der Admin spielt trotzdem mit und braucht die Serveradresse
        if matches!(c.to.parse(), Ok(Location::Releases { .. })) && self.quelle().is_none() {
            self.connect(&Quelle { from: c.to, keys: self.admin_keys(key)?, paused: false })?;
            self.refresh();
        }
        Ok(Value::Null)
    }

    fn edit_rule(&self, file: &str, f: impl FnOnce(&mut ModRule)) -> Result<Value> {
        let mut r = self.rules()?;
        match r.mods.iter_mut().find(|m| matches(&m.pattern, file)) {
            Some(m) => f(m),
            None => {
                let mut m = ModRule { pattern: pattern(file), ..Default::default() };
                f(&mut m);
                r.mods.push(m);
            }
        }
        self.save_rules(&r)?;
        Ok(Value::Null)
    }

    /// Entscheidung zu einer Mod, die es bei Modrinth nicht gibt
    fn admin_rule(&self, v: Value) -> Result<Value> {
        #[derive(Deserialize)]
        struct A {
            file: String,
            action: String,
            #[serde(default)]
            url: String,
        }
        let a: A = args(v)?;
        match a.action.as_str() {
            "ignore" => self.edit_rule(&a.file, |r| (r.ignore, r.host, r.url) = (true, false, None)),
            "host" => self.edit_rule(&a.file, |r| (r.ignore, r.host, r.url) = (false, true, None)),
            "url" => {
                http::check_url(&a.url)?;
                // Der Link gilt nur für genau diese Datei
                let mut r = self.rules()?;
                r.mods.insert(0, ModRule { pattern: a.file, url: Some(a.url), ..Default::default() });
                self.save_rules(&r)?;
                Ok(Value::Null)
            }
            _ => bail!("Unbekannte Entscheidung"),
        }
    }

    fn draft<T>(&self, key: &SigningKey, version: &str, notes: &str, say: &(dyn Fn(Step) + Sync), f: impl FnOnce(Plan, &Target) -> Result<T>) -> Result<T> {
        let (c, rules) = (self.conf()?, self.rules()?);
        let source = c.source.context("Bitte zuerst die Instanz mit dem Modpack auswählen")?;
        if c.to.is_empty() {
            bail!("Bitte zuerst eintragen, wo das Modpack liegen soll");
        }
        if rules.neoforge.is_empty() {
            bail!("Bitte die NeoForge-Version eintragen, sie ließ sich nicht erkennen");
        }
        let to: Location = c.to.parse()?;
        let target = self.open_target(&to, c.folder, say)?;
        let d = Draft { source: &source, rules: &rules, public: &to, version, notes, modrinth: &self.modrinth, time: history::now(), progress: say };
        f(plan(&d, &target, key)?, &target)
    }

    fn compare(&self, key: &SigningKey) -> Result<Value> {
        self.admin().seen = None;
        let probe = format!("vergleich-{}", random_hex(4)?);
        let res = self.job("Instanz wird verglichen", |say| {
            self.draft(key, &probe, "", say, |p, _| {
                let seen: Vec<String> = p.changes.iter().map(Change::to_string).collect();
                let bytes: usize = p.files.iter().map(|f| f.1.len()).sum();
                let out = json!({"previous": p.previous, "next": bump(p.previous.as_deref()), "changes": p.changes, "warnings": p.warnings, "files": p.files.len(), "bytes": bytes});
                self.admin().seen = Some(seen);
                Ok(out)
            })
        });
        match res {
            Err(e) => match e.downcast_ref::<Stop>() {
                Some(Stop::Unknown(l)) => Ok(json!({"unknown": l})),
                Some(Stop::Unchanged) => Ok(json!({"unchanged": true})),
                None => Err(e),
            },
            ok => ok,
        }
    }

    /// Wie `draft`, für eine .mrpack-Datei. Dafür braucht es weder Instanz noch NeoForge-Version.
    fn pack_draft<T>(&self, key: &SigningKey, file: &Path, version: &str, notes: &str, say: &(dyn Fn(Step) + Sync), f: impl FnOnce(Plan, &Target) -> Result<T>) -> Result<T> {
        let c = self.conf()?;
        if c.to.is_empty() {
            bail!("Bitte zuerst eintragen, wo das Modpack liegen soll");
        }
        let to: Location = c.to.parse()?;
        if let Location::Releases { .. } = to {
            bail!("Bei GitHub-Releases lädst du die .mrpack-Datei selbst als Release hoch.");
        }
        let target = self.open_target(&to, c.folder, say)?;
        let rules = self.rules()?;
        let d = PackDraft { file, admins: &rules.admins, reports: &rules.reports, public: &to, version, notes, modrinth: &self.modrinth, time: history::now(), progress: say };
        f(plan_pack(&d, &target, key)?, &target)
    }

    fn admin_pack(&self, key: &SigningKey, v: Value) -> Result<Value> {
        #[derive(Deserialize)]
        struct A {
            file: PathBuf,
        }
        let file = args::<A>(v)?.file;
        self.admin().pack = None;
        let probe = format!("vergleich-{}", random_hex(4)?);
        let res = self.job("Modpack wird geprüft", |say| {
            self.pack_draft(key, &file, &probe, "", say, |p, _| {
                let mut next = releases::version_id(&file)?;
                let taken = |v: &str| p.latest.changelog.iter().any(|e| e.version == v);
                if next.is_empty() || taken(&next) {
                    next = bump(p.previous.as_deref());
                    while taken(&next) {
                        next = bump(Some(&next));
                    }
                }
                let bytes: usize = p.files.iter().map(|f| f.1.len()).sum();
                self.admin().pack = Some(Checked::new(&file, &p));
                Ok(json!({"previous": p.previous, "next": next, "changes": p.changes, "warnings": p.warnings, "files": p.files.len(), "bytes": bytes, "file": file}))
            })
        });
        match res {
            Err(e) if matches!(e.downcast_ref::<Stop>(), Some(Stop::Unchanged)) => Ok(json!({"unchanged": true})),
            r => r,
        }
    }

    fn publish(&self, key: &SigningKey, v: Value) -> Result<Value> {
        #[derive(Deserialize)]
        struct A {
            version: String,
            notes: String,
            file: Option<PathBuf>,
        }
        let a: A = args(v)?;
        let (version, notes) = (a.version.trim(), a.notes.trim());
        let title = format!("Version {version} wird veröffentlicht");
        let upload = |p: &Plan, target: &Target, say: &(dyn Fn(Step) + Sync)| target.upload(&p.files, ("latest.json", &sign::seal(&p.latest, key)?), &format!("Version {version}"), say);
        if let Some(file) = a.file {
            let seen = self.admin().pack.clone().filter(|p| p.file == file).context("Bitte zuerst die Datei prüfen")?;
            let changed = "Die Datei hat sich seit dem Prüfen geändert. Bitte noch einmal prüfen.";
            if digest_file("sha256", &file)? != seen.sha256 {
                bail!(changed);
            }
            let list = self.job(&title, |say| {
                self.pack_draft(key, &file, version, notes, say, |p, target| {
                    if p.latest.pack_sha256 != seen.sha256 {
                        bail!(changed);
                    }
                    if Checked::new(&file, &p) != seen {
                        bail!("Seit dem Prüfen hat sich am Speicherort etwas geändert. Bitte prüfe die Datei noch einmal.");
                    }
                    upload(&p, target, say)?;
                    Ok(p.changes)
                })
            })?;
            self.admin().pack = None;
            return self.published(key, version, notes, list);
        }
        let seen = self.admin().seen.clone().context("Bitte zuerst vergleichen")?;
        let list = self.job(&title, |say| {
            self.draft(key, version, notes, say, |p, target| {
                let now: Vec<String> = p.changes.iter().map(Change::to_string).collect();
                if now != seen {
                    bail!("Der Ordner hat sich seit dem Vergleich geändert. Bitte sieh dir die Änderungen noch einmal an.");
                }
                upload(&p, target, say)?;
                Ok(p.changes)
            })
        })?;
        self.admin().seen = None;
        self.published(key, version, notes, list)
    }

    /// Verlauf, Discord und Verbinden, egal ob aus der Instanz oder als .mrpack veröffentlicht
    fn published(&self, key: &SigningKey, version: &str, notes: &str, list: Vec<Change>) -> Result<Value> {
        self.log_admin(&format!("Version {version} veröffentlicht"), list.iter().map(Change::to_string).collect());
        // Die Version ist schon draußen, ein Fehler bei Discord ändert daran nichts
        let discord = match self.secret("discord.txt")? {
            Some(url) => discord::announce(&url, version, notes, &list).err().map(|e| e.to_string()),
            None => None,
        };
        if let Some(e) = &discord {
            let _ = history::add(&self.dirs, "Admin", "Nachricht in Discord nicht gesendet", vec![e.clone()], true);
        }
        // Der Admin spielt selbst mit, also gleich verbinden
        if self.quelle().is_none() {
            let invite = self.admin_status(key)?["invite"].as_str().unwrap_or("").to_string();
            self.connect(&parse_invite(&invite)?)?;
        }
        Ok(json!({"version": version, "discord": discord}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nummern_und_muster() {
        for (a, b) in [("4.2", "4.3"), ("4.9", "4.10"), ("1.0-beta", "1.0-beta.1"), ("7", "8")] {
            assert_eq!(bump(Some(a)), b);
        }
        assert_eq!(bump(None), "1.0");
        assert_eq!(pattern("andere-mod-1.2.jar"), "andere-mod-*.jar");
        assert_eq!(pattern("x1.jar"), "x1.jar");
        assert_eq!(pattern("mod.jar"), "mod.jar");
    }
}
