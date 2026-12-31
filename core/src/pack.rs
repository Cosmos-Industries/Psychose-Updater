//! packwiz-Format (pack.toml, index.toml, *.pw.toml) plus unsere Zusatzdatei psychose.json.
use crate::pruefen::forbidden;
use crate::util::{digest, safe_rel, sha256};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, BTreeSet}, fmt};

pub const DEFAULT_FORMAT: &str = "packwiz:1.1.0";

/// Unterschriebener Zeiger auf die aktuelle Version. Über die Prüfsummen sichert er alle weiteren Dateien ab.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Latest {
    pub format: u32,
    /// steigt mit jeder Veröffentlichung, damit niemand eine alte Version unterschieben kann
    pub sequence: u64,
    /// Nummer, auf der diese Version aufbaut, bei der ersten 0. So merkt der Server, wenn zwei Admins gleichzeitig veröffentlichen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous: Option<u64>,
    pub version: String,
    /// Ordner mit pack.toml und psychose.json, bei `format` 2 die .mrpack-Datei
    pub path: String,
    pub pack_sha256: String,
    pub meta_sha256: String,
    /// nur bei .mrpack-Dateien, sonst steht der Changelog in psychose.json
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changelog: Vec<Entry>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Client,
    Server,
    #[default]
    #[serde(alias = "")]
    Both,
}

impl Side {
    pub fn wants(self, other: Side) -> bool {
        self == Side::Both || other == Side::Both || self == other
    }
}

#[derive(Serialize, Deserialize)]
pub struct Pack {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub author: String,
    #[serde(default)]
    pub version: String,
    #[serde(rename = "pack-format", default)]
    pub pack_format: String,
    pub index: IndexRef,
    pub versions: BTreeMap<String, String>,
}

#[derive(Serialize, Deserialize)]
pub struct IndexRef {
    pub file: String,
    #[serde(rename = "hash-format")]
    pub hash_format: String,
    pub hash: String,
}

#[derive(Serialize, Deserialize)]
pub struct Index {
    #[serde(rename = "hash-format")]
    pub hash_format: String,
    #[serde(default)]
    pub files: Vec<IndexFile>,
}

#[derive(Serialize, Deserialize)]
pub struct IndexFile {
    pub file: String,
    pub hash: String,
    #[serde(rename = "hash-format", default, skip_serializing_if = "Option::is_none")]
    pub hash_format: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub metafile: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub preserve: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModFile {
    pub name: String,
    pub filename: String,
    #[serde(default)]
    pub side: Side,
    pub download: Download,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub option: Option<ModOption>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub update: BTreeMap<String, toml::Table>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Download {
    #[serde(default)]
    pub url: String,
    #[serde(rename = "hash-format")]
    pub hash_format: String,
    pub hash: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModOption {
    pub optional: bool,
    #[serde(default)]
    pub default: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Add,
    Change,
    Remove,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Change {
    pub kind: Kind,
    pub text: String,
}

impl fmt::Display for Change {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let k = match self.kind {
            Kind::Add => "Neu",
            Kind::Change => "Aktualisiert",
            Kind::Remove => "Entfernt",
        };
        write!(f, "{k:<13}{}", self.text)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Entry {
    pub version: String,
    /// Sekunden seit 1970
    pub time: u64,
    pub notes: String,
    pub changes: Vec<Change>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModInfo {
    pub name: String,
    pub version: String,
    pub category: String,
    pub side: Side,
    pub optional: bool,
    #[serde(default)]
    pub project: Option<String>,
}

/// psychose.json: Changelog und Kategorien für die Oberfläche, Regeln für Configs
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Meta {
    /// neueste Version zuerst
    pub changelog: Vec<Entry>,
    pub mods: Vec<ModInfo>,
    /// Configs, die auf dem Server auch geänderte Dateien ersetzen
    #[serde(default)]
    pub force: BTreeSet<String>,
    /// Minecraft- und NeoForge-Version, für den Changelog
    #[serde(default)]
    pub versions: BTreeMap<String, String>,
    /// Server für Fehlerberichte, falls das Pack selbst woanders liegt
    #[serde(default)]
    pub reports: String,
    #[serde(default)]
    pub game: crate::status::GameServer,
    /// Prüfsummen der mitgelieferten Dateien, für den Vergleich mit der nächsten Version
    #[serde(default)]
    pub files: BTreeMap<String, String>,
}

/// Eine Datei, die im Spielordner liegen soll
#[derive(Clone, Debug)]
pub struct Item {
    pub path: String,
    pub format: String,
    pub hash: String,
    pub source: Fetch,
    pub side: Side,
    /// Mod oder Ressourcenpaket aus einer *.pw.toml, sonst Config
    pub managed: Option<ModFile>,
    pub preserve: bool,
}

impl Item {
    /// Name für Meldungen
    pub fn name(&self) -> &str {
        self.managed.as_ref().map_or(&self.path, |m| &m.name)
    }
}

#[derive(Clone, Debug)]
pub enum Fetch {
    Url(String),
    /// Pfad am Speicherort des Packs
    Pack(String),
    /// Datei in einem geladenen Modpack-Release
    Zip { file: std::path::PathBuf, name: String },
}

pub struct Release {
    pub latest: Latest,
    pub versions: BTreeMap<String, String>,
    pub meta: Meta,
    pub items: Vec<Item>,
}

fn checked(what: &str, data: Vec<u8>, format: &str, hash: &str) -> Result<Vec<u8>> {
    if !digest(format, &data[..])?.eq_ignore_ascii_case(hash) {
        bail!("Prüfsumme stimmt nicht: {what}");
    }
    Ok(data)
}

fn parse<T: serde::de::DeserializeOwned>(what: &str, data: &[u8]) -> Result<T> {
    toml::from_str(std::str::from_utf8(data)?).with_context(|| format!("{what} ist kein gültiges packwiz-Format"))
}

/// Welten, Tasten und Serverliste gehören dem Spieler. Erwartet den Pfad in Kleinbuchstaben.
pub fn protected(low: &str) -> bool {
    matches!(low.split('/').next().unwrap_or(""), ".psychose" | "saves" | "world" | "screenshots" | "options.txt" | "optionsof.txt" | "optionsshaders.txt" | "servers.dat" | "journeymap" | "xaero")
}

pub fn check<'a>(items: impl Iterator<Item = &'a Item>) -> Result<()> {
    let mut seen = BTreeSet::new();
    for i in items {
        safe_rel(&i.path)?;
        let low = i.path.to_lowercase();
        if protected(&low) {
            bail!("Das Pack darf {} nicht verändern", i.path);
        }
        if let Some(why) = forbidden(&low) {
            bail!("Das Pack darf {} nicht mitliefern: {why}", i.path);
        }
        if !seen.insert(low) {
            bail!("{} ist doppelt im Pack", i.path);
        }
    }
    Ok(())
}

impl Release {
    pub fn load(latest: &Latest, get: impl Fn(&str, u64) -> Result<Vec<u8>> + Sync) -> Result<Release> {
        safe_rel(&latest.path)?;
        let at = |p: &str| format!("{}/{p}", latest.path);
        let sha = |p: &str, hash: &str| checked(p, get(&at(p), 32 << 20)?, "sha256", hash);
        let meta: Meta = serde_json::from_slice(&sha("psychose.json", &latest.meta_sha256)?).context("psychose.json ist beschädigt")?;
        let pack: Pack = parse("pack.toml", &sha("pack.toml", &latest.pack_sha256)?)?;
        if !pack.pack_format.is_empty() && !pack.pack_format.starts_with("packwiz:1.") {
            bail!("Unbekanntes Pack-Format {}", pack.pack_format);
        }
        safe_rel(&pack.index.file)?;
        // packwiz rechnet Pfade relativ zum Index
        let root = pack.index.file.rsplit_once('/').map_or(String::new(), |(d, _)| format!("{d}/"));
        let raw = checked("index.toml", get(&at(&pack.index.file), 32 << 20)?, &pack.index.hash_format, &pack.index.hash)?;
        let index: Index = parse("index.toml", &raw)?;

        let one = |f: &IndexFile| -> Result<Item> {
            safe_rel(&f.file)?;
            let format = f.hash_format.clone().unwrap_or_else(|| index.hash_format.clone());
            let remote = at(&format!("{root}{}", f.file));
            if !f.metafile {
                return Ok(Item { path: f.file.clone(), format, hash: f.hash.clone(), source: Fetch::Pack(remote), side: Side::Both, managed: None, preserve: f.preserve });
            }
            let m: ModFile = parse(&f.file, &checked(&f.file, get(&remote, 1 << 20)?, &format, &f.hash)?)?;
            if m.download.url.is_empty() {
                bail!("{} hat keinen Download-Link. Solche CurseForge-Mods muss der Admin anders einbinden.", m.name);
            }
            let path = match f.file.rsplit_once('/') {
                Some((d, _)) => format!("{d}/{}", m.filename),
                None => m.filename.clone(),
            };
            if m.filename.contains('/') {
                bail!("Unerlaubter Dateiname: {}", m.filename);
            }
            Ok(Item { path, format: m.download.hash_format.clone(), hash: m.download.hash.clone(), source: Fetch::Url(m.download.url.clone()), side: m.side, managed: Some(m), preserve: false })
        };
        let items = parallel(&index.files, one)?;
        check(items.iter())?;
        Ok(Release { latest: latest.clone(), versions: pack.versions, meta, items })
    }
}

/// Ein Modpack besteht aus vielen kleinen Dateien, da zählt vor allem die Wartezeit je Anfrage.
pub const LINES: usize = 12;

/// Verarbeitet eine Liste mit mehreren Downloads gleichzeitig, die Reihenfolge bleibt erhalten.
pub fn parallel<T: Sync, R: Send>(list: &[T], f: impl Fn(&T) -> Result<R> + Sync) -> Result<Vec<R>> {
    use std::sync::{Mutex, atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed}};
    let (next, failed, out) = (AtomicUsize::new(0), AtomicBool::new(false), Mutex::new(Vec::new()));
    std::thread::scope(|s| {
        for _ in 0..list.len().min(LINES) {
            s.spawn(|| {
                while !failed.load(Relaxed) {
                    let i = next.fetch_add(1, Relaxed);
                    let Some(x) = list.get(i) else { break };
                    let r = f(x);
                    failed.fetch_or(r.is_err(), Relaxed);
                    out.lock().unwrap().push((i, r));
                }
            });
        }
    });
    let mut v = out.into_inner().unwrap();
    v.sort_by_key(|x| (x.1.is_ok(), x.0)); // Fehler zuerst
    v.into_iter().map(|x| x.1).collect()
}

pub fn to_toml<T: Serialize>(v: &T) -> Result<(Vec<u8>, String)> {
    let b = toml::to_string(v)?.into_bytes();
    let h = sha256(&b);
    Ok((b, h))
}
