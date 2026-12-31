//! Modpack als GitHub-Release: Das neueste Release mit einer .mrpack-Datei gilt, auch Alpha und Beta.
//! Die Datei exportiert der Admin in Prism oder Modrinth. Hier wird sie so gelesen wie ein veröffentlichtes Pack.
use crate::{gameserver, http, pruefen, pack::*, publish::{ModRule, Rules, category, diff, lookup}, serverlist, setup::HELPER_FILE, status::GameServer, util::*};
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use serde_json::Value;
use std::{collections::{BTreeMap, BTreeSet}, fs, io::{Read, Write}, path::{Path, PathBuf}};

/// Regeln im Modpack: Kategorien, Seiten, Neustarts und so weiter, siehe `Rules`
const RULES: &str = "config/psychose-regeln.toml";
const MAX_SIZE: u64 = 4 << 30;

#[derive(Deserialize)]
pub(crate) struct GitRelease {
    pub tag_name: String,
    #[serde(default)]
    pub draft: bool,
    published_at: Option<String>,
    body: Option<String>,
    #[serde(default)]
    pub assets: Vec<Asset>,
}

#[derive(Deserialize)]
pub(crate) struct Asset {
    pub name: String,
    pub browser_download_url: String,
    pub digest: Option<String>,
    #[serde(default)]
    pub size: u64,
    updated_at: Option<String>,
}

/// `2026-12-30T09:49:07Z` in Sekunden seit 1970
fn seconds(s: &str) -> Option<u64> {
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let (y, m, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    u64::try_from(days * 86_400 + n(11..13)? * 3600 + n(14..16)? * 60 + n(17..19)?).ok()
}

pub(crate) fn parse(raw: &[u8]) -> Result<Vec<GitRelease>> {
    serde_json::from_slice(raw).context("Unerwartete Antwort von GitHub")
}

pub fn latest(list: &str) -> Result<Latest> {
    let all = parse(&http::get(list, 16 << 20).context("Releases des Modpacks abfragen")?)?;
    let mut found: Vec<(u64, GitRelease, Asset)> = all
        .into_iter()
        .filter(|r| !r.draft)
        .filter_map(|mut r| {
            let i = r.assets.iter().position(|a| a.name.to_lowercase().ends_with(".mrpack"))?;
            Some((seconds(r.published_at.as_deref()?)?, r.assets.swap_remove(i), r))
        })
        .map(|(t, a, r)| (t, r, a))
        .collect();
    found.sort_by_key(|x| std::cmp::Reverse(x.0));
    let changelog = found.iter().map(|(time, r, _)| Entry { version: pruefen::plain(&r.tag_name, 60, false), time: *time, notes: pruefen::plain(r.body.as_deref().unwrap_or_default().trim(), 20_000, true), changes: vec![] }).collect();
    let (time, r, a) = found.into_iter().next().context("Es gibt noch kein Release mit einer .mrpack-Datei")?;
    // Tauscht der Admin die Datei im selben Release aus, ist das auch eine neue Version
    let sequence = a.updated_at.as_deref().and_then(seconds).unwrap_or(0).max(time);
    let hash = a.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")).unwrap_or_default().to_ascii_lowercase();
    Ok(Latest { format: 1, sequence, previous: None, version: pruefen::plain(&r.tag_name, 60, false), path: a.browser_download_url, pack_sha256: hash, meta_sha256: String::new(), changelog })
}

/// Lädt die .mrpack-Datei, falls sie noch nicht da ist. Ältere werden entfernt.
pub(crate) fn fetch(l: &Latest, dir: &Path) -> Result<PathBuf> {
    let name = if l.pack_sha256.is_empty() { sha256(format!("{} {}", l.path, l.sequence).as_bytes()) } else { l.pack_sha256.clone() };
    if !name.chars().all(|c| c.is_ascii_hexdigit()) {
        bail!("Ungültige Prüfsumme im Release");
    }
    let ok = |hash: &str| l.pack_sha256.is_empty() || hash == l.pack_sha256;
    let to = dir.join(format!("{name}.mrpack"));
    if to.is_file() && ok(&digest_file("sha256", &to)?) {
        return Ok(to);
    }
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("{}.tmp", random_hex(6)?));
    let res = (|| {
        let mut f = fs::File::create(&tmp)?;
        std::io::copy(&mut http::open(&l.path)?, &mut f).context("Modpack laden")?;
        f.sync_all()?;
        drop(f);
        if !ok(&digest_file("sha256", &tmp)?) {
            bail!("Prüfsumme des Modpacks stimmt nicht");
        }
        Ok(fs::rename(&tmp, &to)?)
    })();
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res?;
    for e in fs::read_dir(dir)?.flatten().filter(|e| e.path() != to && e.path().extension().is_some_and(|x| x == "mrpack")) {
        let _ = fs::remove_file(e.path());
    }
    Ok(to)
}

/// Kopiert eine Datei aus dem Modpack.
pub fn extract(file: &Path, name: &str, to: &mut impl Write) -> Result<()> {
    let mut z = zip::ZipArchive::new(fs::File::open(file).context("Das Modpack ist nicht mehr im Zwischenspeicher")?)?;
    std::io::copy(&mut z.by_name(name)?.take(MAX_SIZE), to)?;
    Ok(())
}

#[derive(Deserialize)]
struct MrIndex {
    files: Vec<MrFile>,
    dependencies: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct MrFile {
    path: String,
    hashes: BTreeMap<String, String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
    downloads: Vec<String>,
}

/// Gehört nicht ins Modpack oder dem Spieler
fn skip(path: &str) -> bool {
    let low = path.to_lowercase();
    let top = low.split('/').next().unwrap_or("");
    protected(&low)
        || top.starts_with('.')
        || matches!(top, "logs" | "crash-reports" | "backups" | "debug" | "local" | "downloads" | "libraries" | "versions" | "psychose-server" | "psychose.json" | "usercache.json" | "usernamecache.json" | "realms_persistence.json")
        || top == "mods" && (low.matches('/').count() != 1 || !low.ends_with(".jar"))
        || low.ends_with(".disabled")
        || [RULES, HELPER_FILE, gameserver::MOD_FILE].contains(&&*low)
}

/// Mod oder Ressourcenpaket, bevor Modrinth dazu befragt wurde
struct Found {
    path: String,
    hash: String,
    side: Side,
    optional: bool,
    source: Fetch,
}

fn text(z: &mut zip::ZipArchive<fs::File>, name: &str) -> Result<Option<Vec<u8>>> {
    let mut b = Vec::new();
    match z.by_name(name) {
        Ok(f) => f.take(32 << 20).read_to_end(&mut b).map(|_| Some(b)).context("Modpack lesen"),
        Err(zip::result::ZipError::FileNotFound) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Versionsnummer, die beim Export eingetragen wurde
pub fn version_id(file: &Path) -> Result<String> {
    let mut z = zip::ZipArchive::new(fs::File::open(file).with_context(|| format!("{} lesen", file.display()))?).context("Die .mrpack-Datei ist beschädigt")?;
    let index: Value = serde_json::from_slice(&text(&mut z, "modrinth.index.json")?.context("Das ist kein Modpack im Modrinth-Format")?).context("modrinth.index.json ist beschädigt")?;
    Ok(pruefen::plain(index["versionId"].as_str().unwrap_or_default().trim(), 60, false))
}

/// Liest eine .mrpack-Datei, die schon auf der Platte liegt. Der Changelog bleibt leer.
pub(crate) fn read(l: &Latest, file: &Path, modrinth: &str) -> Result<Release> {
    let mut z = zip::ZipArchive::new(fs::File::open(file)?).context("Die .mrpack-Datei ist beschädigt")?;
    let index: MrIndex = serde_json::from_slice(&text(&mut z, "modrinth.index.json")?.context("Das ist kein Modpack im Modrinth-Format")?).context("modrinth.index.json ist beschädigt")?;
    let rules: Rules = match text(&mut z, &format!("overrides/{RULES}"))? {
        Some(b) => toml::from_str(std::str::from_utf8(&b)?).with_context(|| format!("{RULES} im Modpack ist ungültig"))?,
        None => Rules::default(),
    };
    let versions: BTreeMap<String, String> = index.dependencies.into_iter().filter(|(k, _)| k == "minecraft" || k == "neoforge").collect();
    if versions.len() != 2 {
        bail!("Das Modpack ist nicht für NeoForge");
    }

    let (mut found, mut configs) = (Vec::new(), Vec::new());
    for f in index.files.into_iter().filter(|f| !skip(&f.path)) {
        let env = |k: &str| f.env.get(k).map_or("", |s| s);
        let side = match (env("client"), env("server")) {
            ("unsupported", "unsupported") => continue,
            (_, "unsupported") => Side::Client,
            ("unsupported", _) => Side::Server,
            _ => Side::Both,
        };
        let url = f.downloads.iter().find(|u| pruefen::source(u)).with_context(|| format!("{} kommt nicht von Modrinth, CurseForge, GitHub oder GitLab. Lege die Datei beim Export selbst ins Modpack", f.path))?;
        let hash = f.hashes.get("sha512").with_context(|| format!("{} hat keine Prüfsumme", f.path))?.to_ascii_lowercase();
        found.push(Found { side, optional: env("client") == "optional", hash, source: Fetch::Url(url.clone()), path: f.path });
    }
    let mut total = 0;
    for i in 0..z.len() {
        let mut e = z.by_index(i)?;
        let Ok(name) = std::str::from_utf8(e.name_raw()).map(String::from) else { bail!("Ein Dateiname im Modpack ist kein gültiger Text") };
        let Some((path, side)) = [("overrides/", Side::Both), ("client-overrides/", Side::Client), ("server-overrides/", Side::Server)].iter().find_map(|(p, s)| Some((name.strip_prefix(p)?.to_string(), *s))) else { continue };
        if e.is_dir() || path.is_empty() || skip(&path) || rules.exclude.iter().any(|x| matches(x, &path)) {
            continue;
        }
        if let Some(why) = pruefen::forbidden(&path) {
            bail!("{path} darf nicht im Modpack sein: {why}. Bitte beim Export abwählen.");
        }
        total += e.size();
        if total > MAX_SIZE {
            bail!("Das Modpack ist zu groß");
        }
        let jar = path.starts_with("mods/");
        let hash = digest(if jar { "sha512" } else { "sha256" }, (&mut e).take(MAX_SIZE)).with_context(|| format!("{path} lesen"))?;
        let source = Fetch::Zip { file: file.to_path_buf(), name: e.name().to_string() };
        let side = if side == Side::Both && ["resourcepacks/", "shaderpacks/"].iter().any(|p| path.starts_with(p)) { Side::Client } else { side };
        if jar { found.push(Found { path, hash, side, optional: false, source }) } else { configs.push((path, hash, side, source)) }
    }

    let known = lookup(modrinth, &found.iter().map(|f| f.hash.clone()).collect::<Vec<_>>())?;
    let mut meta = Meta { versions: versions.clone(), reports: rules.reports.clone(), ..Default::default() };
    let (mut items, mut names) = (Vec::new(), BTreeSet::new());
    for f in found {
        let filename = f.path.rsplit('/').next().unwrap_or_default().to_string();
        let rule = rules.mods.iter().find(|r| matches(&r.pattern, &filename)).cloned().unwrap_or_default();
        let ModRule { ignore, optional, default, .. } = rule;
        if ignore {
            continue;
        }
        let hit = known.get(&f.hash);
        // Beigelegte Mods, die Modrinth nicht kennt, hat noch niemand geprüft
        if let (None, Fetch::Zip { file, name }) = (hit, &f.source) {
            let mut b = Vec::new();
            extract(file, name, &mut b)?;
            pruefen::jar(std::io::Cursor::new(b), &filename)?;
        }
        let of = |v: Option<&Value>| v.and_then(Value::as_str).map(String::from);
        let stem = filename.rsplit_once('.').map_or(&*filename, |x| x.0).to_string();
        // Nicht jeder Launcher trägt ein, ob eine Mod nur auf eine Seite gehört. Reine Client-Mods bringen den Server zum Absturz.
        let side = rule.side.unwrap_or(match hit {
            Some((_, p)) if f.side == Side::Both => match (p["client_side"].as_str(), p["server_side"].as_str()) {
                (_, Some("unsupported")) => Side::Client,
                (Some("unsupported"), _) => Side::Server,
                _ => Side::Both,
            },
            _ => f.side,
        });
        let mut name = rule.name.or_else(|| of(hit.map(|h| &h.1["title"]))).unwrap_or_else(|| stem.clone());
        if !names.insert(name.to_lowercase()) {
            name = format!("{name} ({filename})");
            names.insert(name.to_lowercase());
        }
        let info = ModInfo {
            name: name.clone(),
            version: of(hit.map(|h| &h.0["version_number"])).unwrap_or(stem),
            category: rule.category.unwrap_or_else(|| hit.map_or("Komfort", |h| category(h.1["categories"].as_array().map_or(&[], |c| c))).into()),
            side,
            optional: optional || f.optional,
            project: of(hit.map(|h| &h.0["project_id"])),
        };
        let option = info.optional.then_some(ModOption { optional: true, default: default || f.optional && !optional });
        let url = if let Fetch::Url(u) = &f.source { u.clone() } else { String::new() };
        let managed = ModFile { name, filename, side, download: Download { url, hash_format: "sha512".into(), hash: f.hash.clone() }, option, update: BTreeMap::new() };
        meta.files.insert(f.path.clone(), f.hash.clone());
        meta.mods.push(info);
        items.push(Item { path: f.path, format: "sha512".into(), hash: f.hash, source: f.source, side, managed: Some(managed), preserve: false });
    }
    if !items.iter().any(|i| i.path.starts_with("mods/")) {
        bail!("Im Modpack sind keine Mods. Beim Export den Ordner mods mit auswählen.");
    }
    // Dateien nur für eine Seite gehen vor
    let special: BTreeMap<String, Side> = configs.iter().filter(|c| c.2 != Side::Both).map(|c| (c.0.clone(), c.2)).collect();
    for (path, hash, mut side, source) in configs {
        if side == Side::Both {
            side = match special.get(&path) {
                Some(Side::Client) => Side::Server,
                Some(_) => Side::Client,
                None => side,
            };
        }
        if rules.force.iter().any(|x| matches(x, &path)) {
            meta.force.insert(path.clone());
        }
        meta.files.insert(path.clone(), hash.clone());
        items.push(Item { path, format: "sha256".into(), hash, source, side, managed: None, preserve: false });
    }
    for side in [Side::Client, Side::Server] {
        check(items.iter().filter(|i| i.side.wants(side)))?;
    }

    meta.game = rules.server.clone();
    if meta.game.address.is_empty()
        && let Some((name, address)) = text(&mut z, "overrides/servers.dat")?.and_then(|b| serverlist::first(&b))
    {
        let name = if meta.game.name.is_empty() { name } else { meta.game.name.clone() };
        meta.game = GameServer { address, name, ..meta.game };
    }
    if let Err(e) = meta.game.check() {
        eprintln!("Server im Modpack: {e:#}");
        meta.game = GameServer::default();
    }
    Ok(Release { latest: l.clone(), versions, meta, items })
}

pub fn load(l: &Latest, modrinth: &str, cache: &Path) -> Result<Release> {
    let dir = cache.join("releases");
    let file = fetch(l, &dir)?;
    let Release { latest, versions, mut meta, items } = read(l, &file, modrinth)?;

    // Was sich geändert hat, ergibt sich aus der letzten Version, die dieser Computer kannte
    let own = dir.join(format!("{}.json", l.sequence));
    let read = |p: &Path| -> Option<Meta> { serde_json::from_slice(&fs::read(p).ok()?).ok() };
    let mut old: Vec<(u64, Meta)> = fs::read_dir(&dir)?.flatten().filter_map(|e| Some((e.path().file_name()?.to_str()?.strip_suffix(".json")?.parse().ok()?, read(&e.path())?))).collect();
    old.sort_by_key(|o| o.0);
    meta.changelog = l.changelog.clone();
    for e in &mut meta.changelog {
        // Vom Admin mitgelieferte Änderungen gehen vor
        if e.changes.is_empty()
            && let Some(o) = old.iter().flat_map(|o| &o.1.changelog).find(|o| o.version == e.version && !o.changes.is_empty())
        {
            e.changes = o.changes.clone();
        }
    }
    if meta.changelog.first().is_some_and(|e| e.changes.is_empty())
        && let Some(before) = meta.changelog.get(1).map(|e| e.version.clone())
        && let Some(o) = old.iter().rev().find(|o| o.0 != l.sequence && o.1.changelog.first().is_some_and(|e| e.version == before))
    {
        meta.changelog[0].changes = diff(&o.1, &meta);
    }
    write_atomic(&own, &serde_json::to_vec(&meta)?)?;
    for (n, _) in old.iter().rev().skip(3) {
        let _ = fs::remove_file(dir.join(format!("{n}.json")));
    }
    Ok(Release { latest, versions, meta, items })
}

#[cfg(test)]
mod tests {
    #[test]
    fn zeit_und_pfade() {
        assert_eq!(super::seconds("2026-12-30T09:49:07Z"), Some(1_798_624_147));
        assert_eq!(super::seconds("2024-02-29T00:00:00Z"), Some(1_709_164_800));
        assert_eq!(super::seconds("gestern"), None);
        for p in ["options.txt", "servers.dat", "saves/Welt/level.dat", "mods/.index/x.pw.toml", "mods/x.jar.disabled", ".psychose/state.json", "logs/latest.log", "mods/psychose-start.jar", "config/psychose-regeln.toml"] {
            assert!(super::skip(p), "{p}");
        }
        for p in ["mods/a.jar", "config/x.toml", "kubejs/server_scripts/a.js", "resourcepacks/p.zip", "defaultconfigs/a.toml"] {
            assert!(!super::skip(p), "{p}");
        }
    }
}
