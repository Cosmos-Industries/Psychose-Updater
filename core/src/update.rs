//! Hält einen Spielordner aktuell. Fasst nur Dateien an, die der Updater selbst installiert hat.
use crate::{http, location::Location, pack::{Fetch, Item, Latest, Release, Side, parallel}, step::{Progress, Step}, util::*};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, BTreeSet}, fs, io::{Read, Write}, path::{Path, PathBuf}, sync::atomic::{AtomicU64, Ordering::Relaxed}};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub(crate) struct Tracked {
    pub format: String,
    pub hash: String,
    pub managed: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct State {
    pub version: String,
    pub sequence: u64,
    /// höchste je gesehene Nummer, schützt vor untergeschobenen alten Versionen
    highest: u64,
    /// nach einem Zurückrollen: diese Nummer nicht wieder automatisch installieren
    pub skipped: Option<u64>,
    /// Entscheidungen des Spielers zu optionalen Mods
    pub(crate) choices: BTreeMap<String, bool>,
    pub(crate) files: BTreeMap<String, Tracked>,
    /// Minecraft- und NeoForge-Version des Packs
    #[serde(default)]
    pub versions: BTreeMap<String, String>,
    /// Adresse des eigenen Servers, siehe `gameserver`
    #[serde(default)]
    pub reports: String,
    /// Adresse, die der Updater in die Serverliste eingetragen hat
    #[serde(default)]
    pub listed: String,
    /// Mods, die auch der Server braucht
    #[serde(default)]
    pub shared: BTreeMap<String, crate::gameserver::Shared>,
}

impl State {
    /// Fehlt eine installierte Mod? Gelöschte Configs legt Minecraft selbst neu an.
    pub fn missing(&self, dir: &Path) -> bool {
        self.files.iter().any(|(p, t)| t.managed && !dir.join(p).is_file())
    }
}

/// Mods mit einem dieser Dienste lädt NeoForge schon vor der Starthilfe
const SERVICES: [&str; 6] = [
    "cpw.mods.modlauncher.api.ITransformationService",
    "net.neoforged.neoforgespi.locating.IModFileCandidateLocator",
    "net.neoforged.neoforgespi.locating.IModFileReader",
    "net.neoforged.neoforgespi.locating.IDependencyLocator",
    "net.neoforged.neoforgespi.earlywindow.GraphicsBootstrapper",
    "net.neoforged.neoforgespi.earlywindow.ImmediateWindowProvider",
];

/// Eine einzelne Änderung im Spielordner
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Op {
    path: String,
    had_old: bool,
    /// Prüfsumme der neuen Datei, None heißt entfernen
    new: Option<(String, String)>,
}

impl Op {
    /// Liegt dort noch genau das, was der Updater hingelegt hat?
    fn is_new(&self, file: &Path) -> Result<bool> {
        Ok(match &self.new {
            Some((format, hash)) => digest_file(format, file)? == *hash,
            None => false,
        })
    }
}

/// Wird vor der ersten Änderung geschrieben. Damit lässt sich jeder Abbruch vollständig rückgängig machen.
#[derive(Serialize, Deserialize)]
struct Journal {
    ops: Vec<Op>,
    old: Option<State>,
}

pub struct Updater {
    pub dir: PathBuf,
    pub cache: PathBuf,
    pub side: Side,
    pub keys: Vec<String>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Report {
    /// neu in die Serverliste eingetragen
    pub server: Option<String>,
    pub version: String,
    pub current: bool,
    /// absichtlich ausgelassen, weil der Spieler diese Version zurückgerollt hat
    pub skipped: bool,
    pub added: Vec<String>,
    pub replaced: Vec<String>,
    pub removed: Vec<String>,
    /// vom Spieler geänderte Configs, die geblieben sind
    pub kept: Vec<String>,
    /// fremde Dateien, die Platz machen mussten, Kopie in .psychose/konflikte
    pub conflicts: Vec<String>,
    /// eigene Mods, die es auch im Pack gibt. Minecraft startet damit nicht.
    pub duplicates: Vec<String>,
    pub versions: BTreeMap<String, String>,
}

pub(crate) fn read_json<T: serde::de::DeserializeOwned>(p: &Path) -> Result<Option<T>> {
    match fs::read(p) {
        Ok(b) => Ok(Some(serde_json::from_slice(&b).with_context(|| format!("{} ist beschädigt", p.display()))?)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("{} lesen", p.display())),
    }
}

fn remove(p: &Path) -> Result<()> {
    match fs::remove_file(p) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e).with_context(|| format!("{} entfernen", p.display())),
        _ => Ok(()),
    }
}

fn rename(a: &Path, b: &Path) -> Result<()> {
    fs::create_dir_all(b.parent().context("Pfad ohne Ordner")?)?;
    fs::rename(a, b).with_context(|| format!("{} ersetzen. Läuft Minecraft noch?", b.display()))
}

impl Updater {
    pub(crate) fn own(&self, p: &str) -> PathBuf {
        self.dir.join(".psychose").join(p)
    }

    pub fn state(&self) -> Result<Option<State>> {
        read_json(&self.own("state.json"))
    }

    /// Version, zu der `rollback` zurückkehrt
    pub fn previous(&self) -> Option<String> {
        Some(read_json::<Journal>(&self.own("undo.json")).ok()??.old?.version)
    }

    /// Hat der Updater diese Datei installiert?
    pub fn owns(&self, path: &str) -> bool {
        self.state().ok().flatten().is_some_and(|s| s.files.contains_key(path))
    }

    /// Hat das startende Spiel schon etwas geladen, das dieses Update ersetzt hat?
    /// Das betrifft NeoForge selbst und Mods mit eigenen Diensten. Alle anderen liest NeoForge erst danach ein.
    pub fn needs_restart(&self, r: &Report, neoforge: &str) -> bool {
        let services = |p: &Path| {
            let names = || Some(zip::ZipArchive::new(fs::File::open(p).ok()?).ok()?.file_names().any(|n| SERVICES.iter().any(|s| n.strip_prefix("META-INF/services/") == Some(s))));
            names().unwrap_or(false)
        };
        let changed = |list: &[String], root: &Path| list.iter().filter(|p| p.ends_with(".jar")).any(|p| services(&root.join(p)));
        let new = !(r.current || r.skipped);
        new && (r.versions.get("neoforge").is_some_and(|v| v != neoforge)
            || changed(&r.added, &self.dir)
            || changed(&r.replaced, &self.dir)
            || changed(&r.replaced, &self.own("backup"))
            || changed(&r.removed, &self.own("backup")))
    }

    /// Auswahl der optionalen Mods
    pub fn choices(&self) -> Result<BTreeMap<String, bool>> {
        Ok(self.state()?.map(|s| s.choices).unwrap_or_default())
    }

    fn save(&self, s: &Option<State>) -> Result<()> {
        match s {
            Some(s) => write_atomic(&self.own("state.json"), &serde_json::to_vec_pretty(s)?),
            None => remove(&self.own("state.json")),
        }
    }

    /// Verhindert, dass zwei Updater gleichzeitig im selben Ordner arbeiten, und räumt nach einem Absturz auf.
    pub(crate) fn lock(&self) -> Result<fs::File> {
        if !self.dir.is_dir() {
            bail!("Der Ordner {} existiert nicht", self.dir.display());
        }
        fs::create_dir_all(self.own(""))?;
        let f = fs::OpenOptions::new().create(true).truncate(false).write(true).open(self.own("lock"))?;
        f.try_lock().map_err(|_| anyhow::anyhow!("Ein anderer Updater arbeitet gerade in diesem Ordner"))?;
        if game_running(&self.dir) {
            bail!("Minecraft läuft noch. Das Update wartet, bis das Spiel beendet ist.");
        }
        if let Some(j) = read_json::<Journal>(&self.own("journal.json"))? {
            self.undo(&j).context("Abgebrochenes Update rückgängig machen")?;
            remove(&self.own("journal.json"))?;
        }
        Ok(f)
    }

    /// Macht Änderungen rückgängig. Darf selbst abbrechen und erneut laufen.
    fn undo(&self, j: &Journal) -> Result<()> {
        for op in j.ops.iter().rev() {
            let (file, backup) = (self.dir.join(&op.path), self.own("backup").join(&op.path));
            if op.had_old && !backup.exists() {
                continue; // hier war noch nichts passiert
            }
            if file.is_file() && !op.is_new(&file)? {
                self.set_aside(&op.path)?;
            }
            if op.had_old { rename(&backup, &file)? } else { remove(&file)? }
        }
        self.save(&j.old)
    }

    /// Hebt eine Datei des Spielers auf, bevor sie ersetzt wird.
    pub(crate) fn set_aside(&self, path: &str) -> Result<()> {
        let to = self.own("konflikte").join(format!("{path}.{}", random_hex(4)?));
        fs::create_dir_all(to.parent().unwrap())?;
        fs::copy(self.dir.join(path), &to).with_context(|| format!("{path} sichern"))?;
        Ok(())
    }

    /// Fremde Mods im Ordner, deren Mod-ID auch im Pack vorkommt: (Pfad, Datei im Pack)
    fn duplicates(&self, files: &BTreeMap<String, Tracked>, load: &[&Item]) -> Result<Vec<(String, String)>> {
        let dir = self.dir.join("mods");
        let mut foreign = Vec::new();
        for e in fs::read_dir(&dir).into_iter().flatten() {
            let e = e?;
            let path = format!("mods/{}", e.file_name().to_string_lossy());
            let ours = files.keys().any(|k| k.to_lowercase() == path.to_lowercase()) || self.state()?.is_some_and(|s| s.files.contains_key(&path));
            if path.ends_with(".jar") && e.path().is_file() && !ours {
                foreign.push((path, mod_ids(&e.path())));
            }
        }
        if foreign.is_empty() {
            return Ok(vec![]);
        }
        let fresh: BTreeMap<&str, PathBuf> = load.iter().map(|i| (i.path.as_str(), self.cached(&i.format, &i.hash.to_ascii_lowercase()))).collect();
        let mut ids = BTreeMap::new();
        for p in files.keys().filter(|p| p.starts_with("mods/")) {
            for id in mod_ids(fresh.get(p.as_str()).unwrap_or(&self.dir.join(p))) {
                ids.insert(id, p.clone());
            }
        }
        Ok(foreign.into_iter().filter_map(|(p, own)| Some((p, own.iter().find_map(|i| ids.get(i))?.clone()))).collect())
    }

    fn cached(&self, format: &str, hash: &str) -> PathBuf {
        self.cache.join(format).join(hash)
    }

    fn fetch(&self, from: &Location, i: &Item, bytes: &AtomicU64) -> Result<()> {
        let hash = i.hash.to_ascii_lowercase();
        if !hash.chars().all(|c| c.is_ascii_hexdigit()) || hash.len() < 40 {
            bail!("Ungültige Prüfsumme für {}", i.path);
        }
        let to = self.cached(&i.format, &hash);
        if to.is_file() && digest_file(&i.format, &to)? == hash {
            return Ok(());
        }
        fs::create_dir_all(to.parent().unwrap())?;
        let tmp = to.with_extension(format!("{}.tmp", random_hex(6)?));
        let res = (|| {
            let url = match &i.source {
                Fetch::Url(u) => u.clone(),
                Fetch::Pack(p) => from.url(p),
                Fetch::Zip { file, name } => {
                    let mut f = fs::File::create(&tmp)?;
                    crate::releases::extract(file, name, &mut f)?;
                    f.sync_all()?;
                    drop(f);
                    if digest_file(&i.format, &tmp)? != hash {
                        bail!("Prüfsumme stimmt nicht: {}", i.path);
                    }
                    return Ok(fs::rename(&tmp, &to)?);
                }
            };
            struct Tee<'a, R>(R, fs::File, &'a AtomicU64);
            impl<R: Read> Read for Tee<'_, R> {
                fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
                    let n = self.0.read(b)?;
                    self.1.write_all(&b[..n])?;
                    self.2.fetch_add(n as u64, Relaxed);
                    Ok(n)
                }
            }
            let mut tee = Tee(http::open(&url)?, fs::File::create(&tmp)?, bytes);
            let got = digest(&i.format, &mut tee).with_context(|| format!("{} laden", i.path))?;
            tee.1.sync_all()?;
            drop(tee);
            if got != hash {
                bail!("Prüfsumme stimmt nicht: {}", i.path);
            }
            fs::rename(&tmp, &to)?;
            Ok(())
        })();
        if res.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        res
    }

    /// Holt die neueste Version und installiert sie. `repair` prüft jede Datei, auch wenn die Version schon passt.
    pub fn update(&self, from: &Location, choices: &BTreeMap<String, bool>, repair: bool, progress: Progress) -> Result<Report> {
        // Erst aufräumen, dann ins Netz: ein abgebrochenes Update wird auch offline rückgängig gemacht
        let _lock = self.lock()?;
        progress(Step::new("Suche nach Updates"));
        self.locked_update(from, &from.latest(&self.keys)?, None, choices, repair, progress)
    }

    /// Wie `update`, wenn der neueste Stand schon geladen ist, zum Beispiel für mehrere Launcher.
    pub fn update_to(&self, from: &Location, latest: &Latest, release: Option<&Release>, choices: &BTreeMap<String, bool>, repair: bool, progress: Progress) -> Result<Report> {
        let _lock = self.lock()?;
        self.locked_update(from, latest, release, choices, repair, progress)
    }

    fn locked_update(&self, from: &Location, latest: &Latest, release: Option<&Release>, choices: &BTreeMap<String, bool>, repair: bool, progress: Progress) -> Result<Report> {
        let old = self.state()?;
        let mut state = old.clone().unwrap_or_default();
        // Bei Releases darf der Admin ein kaputtes löschen, dann gilt wieder das davor
        if latest.sequence < state.highest && !matches!(from, Location::Releases { .. }) {
            bail!("Der Speicherort liefert eine ältere Version als bereits bekannt ({}). Es wurde nichts geändert.", latest.version);
        }
        let mut wanted = state.choices.clone();
        wanted.extend(choices.iter().map(|(k, v)| (k.to_lowercase(), *v)));
        let same = wanted == state.choices;
        if state.skipped.is_some_and(|s| latest.sequence <= s) && !repair && same {
            return Ok(Report { version: state.version, skipped: true, versions: state.versions, ..Default::default() });
        }
        if latest.sequence == state.sequence && !repair && same && state.files.keys().all(|p| self.dir.join(p).is_file()) {
            return Ok(Report { version: state.version, current: true, versions: state.versions, ..Default::default() });
        }
        progress(Step::new(format!("Lese Modliste von Version {}", latest.version)));
        let loaded;
        let release = match release {
            Some(r) => r,
            None => {
                loaded = from.release(latest, &self.cache)?;
                &loaded
            }
        };
        state.choices = wanted;
        self.apply(from, release, old, state, progress)
    }

    fn apply(&self, from: &Location, r: &Release, old: Option<State>, mut state: State, progress: Progress) -> Result<Report> {
        let Latest { version, sequence, .. } = r.latest.clone();
        let mut rep = Report { version: version.clone(), versions: r.versions.clone(), ..Default::default() };
        let intact = |p: &str, t: &Tracked| -> Result<bool> { Ok(digest_file(&t.format, &self.dir.join(p))? == t.hash) };
        let (mut files, mut ops, mut load, mut aside) = (BTreeMap::new(), Vec::new(), Vec::new(), Vec::new());

        progress(Step::new("Vergleiche mit deinen Dateien"));
        for i in r.items.iter().filter(|i| i.side.wants(self.side)) {
            if let Some(m) = &i.managed
                && let Some(o) = &m.option
                && o.optional
                && !state.choices.get(&m.name.to_lowercase()).copied().unwrap_or(o.default)
            {
                continue;
            }
            let (file, hash, managed) = (self.dir.join(&i.path), i.hash.to_ascii_lowercase(), i.managed.is_some());
            files.insert(i.path.clone(), Tracked { format: i.format.clone(), hash: hash.clone(), managed });
            let had_old = file.symlink_metadata().is_ok();
            if had_old {
                if !file.is_file() {
                    bail!("{} ist keine normale Datei", i.path);
                }
                if digest_file(&i.format, &file)? == hash {
                    continue;
                }
                let ours = match state.files.get(&i.path) {
                    Some(t) => intact(&i.path, t)?,
                    None => false,
                };
                // Beim Spieler gewinnt immer seine Änderung, Pflicht-Configs gelten nur auf dem Server
                let force = self.side == Side::Server && r.meta.force.contains(&i.path);
                if !managed && !force && (i.preserve || !ours) {
                    rep.kept.push(i.path.clone());
                    continue;
                }
                if !ours {
                    aside.push(i.path.clone());
                }
                rep.replaced.push(i.path.clone());
            } else {
                rep.added.push(i.path.clone());
            }
            load.push(i);
            ops.push(Op { path: i.path.clone(), had_old, new: Some((i.format.clone(), hash)) });
        }
        // Unterscheiden sich zwei Namen nur in Groß/Klein, ist das auf Windows dieselbe Datei
        let mut gone = Vec::new();
        for (p, t) in state.files.iter().filter(|(p, _)| !files.contains_key(*p)) {
            let same_file = cfg!(windows) && files.keys().any(|n: &String| n.to_lowercase() == p.to_lowercase());
            if same_file || !self.dir.join(p).is_file() {
                continue;
            }
            let ours = intact(p, t)?;
            if !ours && !t.managed {
                rep.kept.push(p.clone()); // geänderte Config gehört ab jetzt dem Spieler
                continue;
            }
            if !ours {
                aside.push(p.clone());
            }
            rep.removed.push(p.clone());
            gone.push(Op { path: p.clone(), had_old: true, new: None });
        }
        let (done, bytes, all) = (AtomicU64::new(0), AtomicU64::new(0), load.len() as u64);
        parallel(&load, |i| {
            let step = |text| progress(Step { text, done: done.load(Relaxed), total: all, bytes: bytes.load(Relaxed) });
            step(format!("Lade {}", i.name()));
            self.fetch(from, i, &bytes)?;
            done.fetch_add(1, Relaxed);
            step(format!("{} ist geladen und geprüft", i.name()));
            Ok(())
        })?;

        // Eigene Mods, die auch im Pack stecken. Bei der ersten Einrichtung sind das Reste des alten Packs.
        for (path, new) in self.duplicates(&files, &load)? {
            if old.is_none() {
                gone.push(Op { path: path.clone(), had_old: true, new: None });
                rep.removed.push(path.clone());
                aside.push(path);
            } else {
                rep.duplicates.push(format!("{path} (im Pack: {new})"));
            }
        }
        gone.append(&mut ops);
        let ops = gone;

        for p in &aside {
            progress(Step::new(format!("Sichere {p}")));
            self.set_aside(p)?;
        }
        rep.conflicts = aside;
        let names: BTreeMap<&str, &str> = load.iter().map(|i| (i.path.as_str(), i.name())).collect();
        let managed: BTreeSet<&str> = load.iter().filter(|i| i.managed.is_some()).map(|i| i.path.as_str()).collect();
        (state.version, state.sequence, state.files) = (version, sequence, files);
        (state.highest, state.skipped) = (sequence, None);
        state.versions = r.versions.clone();
        state.reports = r.meta.reports.clone();
        let g = &r.meta.game;
        if self.side == Side::Client && !g.is_empty() && state.listed != g.address {
            // Nur bei einer neuen Adresse: wer den Eintrag löscht, bekommt ihn nicht ständig wieder
            let name = if g.name.is_empty() { "Psychose" } else { &g.name };
            match crate::serverlist::add(&self.dir, &state.listed, name, &g.address) {
                Ok(new) => {
                    if new {
                        progress(Step::new(format!("Trage den Server {} in die Serverliste ein", g.address)));
                    }
                    rep.server = new.then(|| g.address.clone());
                    state.listed = g.address.clone();
                }
                Err(e) => progress(Step::new(format!("Server nicht eingetragen: {e:#}"))),
            }
        }
        state.shared = crate::gameserver::shared(r);

        if !ops.is_empty() {
            remove(&self.own("undo.json"))?;
            for d in ["backup", "staging"] {
                if self.own(d).exists() {
                    fs::remove_dir_all(self.own(d))?;
                }
            }
            let journal = Journal { ops, old };
            write_atomic(&self.own("journal.json"), &serde_json::to_vec(&journal)?)?;
            let run = || -> Result<()> {
                for (n, op) in journal.ops.iter().enumerate() {
                    let verb = match (&op.new, op.had_old) {
                        (None, _) => "Entferne",
                        (_, true) => "Ersetze",
                        _ => "Installiere",
                    };
                    let name = names.get(op.path.as_str()).copied().unwrap_or(&op.path);
                    progress(Step::of(format!("{verb} {name}"), n as u64 + 1, journal.ops.len() as u64));
                    let file = self.dir.join(&op.path);
                    if op.had_old {
                        rename(&file, &self.own("backup").join(&op.path))?;
                    }
                    if let Some((format, hash)) = &op.new {
                        let (src, tmp) = (self.cached(format, hash), self.own("staging").join(&op.path));
                        fs::create_dir_all(tmp.parent().unwrap())?;
                        // Mods teilen sich den Platz mit dem Zwischenspeicher, Configs werden kopiert, weil das Spiel sie ändert
                        if !managed.contains(op.path.as_str()) || fs::hard_link(&src, &tmp).is_err() {
                            fs::copy(&src, &tmp)?;
                        }
                        rename(&tmp, &file)?;
                    }
                }
                self.save(&Some(state.clone()))
            };
            if let Err(e) = run() {
                progress(Step::new("Etwas ging schief, stelle die alte Version wieder her"));
                self.undo(&journal).context("Alte Version wiederherstellen")?;
                remove(&self.own("journal.json"))?;
                return Err(e.context("Update abgebrochen, die alte Version ist unverändert"));
            }
            rename(&self.own("journal.json"), &self.own("undo.json"))?;
            let _ = fs::remove_dir_all(self.own("staging"));
        } else {
            self.save(&Some(state))?;
        }
        progress(Step::new("Fertig"));
        Ok(rep)
    }

    /// Zurück zur vorherigen Version. Die zurückgerollte wird danach übersprungen, bis eine neuere erscheint.
    /// Configs, die der Spieler seit dem Update geändert hat, bleiben.
    pub fn rollback(&self, progress: Progress) -> Result<String> {
        let _lock = self.lock()?;
        let now = self.state()?.context("Hier ist noch kein Pack installiert")?;
        let j: Journal = read_json(&self.own("undo.json"))?.context("Es gibt keine vorherige Version")?;
        let mut old = j.old.clone().context("Es gibt keine vorherige Version")?;
        (old.highest, old.skipped) = (now.highest, Some(now.sequence));
        let mut ops = Vec::new();
        for op in j.ops {
            let file = self.dir.join(&op.path);
            let mine = [&now, &old].iter().any(|s| s.files.get(&op.path).is_some_and(|t| t.managed));
            if mine || !file.is_file() || op.is_new(&file)? {
                ops.push(op);
            }
        }
        progress(Step::new(format!("Stelle Version {} wieder her", old.version)));
        let j = Journal { ops, old: Some(old.clone()) };
        // als laufende Änderung markieren, damit auch ein Absturz hier zu Ende geführt wird
        write_atomic(&self.own("journal.json"), &serde_json::to_vec(&j)?)?;
        remove(&self.own("undo.json"))?;
        self.undo(&j)?;
        remove(&self.own("journal.json"))?;
        progress(Step::new("Fertig"));
        Ok(old.version)
    }
}

/// Läuft in diesem Ordner gerade ein Java-Programm, also Minecraft oder der Server?
pub fn game_running(dir: &Path) -> bool {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let Ok(dir) = dir.canonicalize() else { return false };
    let mut s = System::new();
    let what = ProcessRefreshKind::nothing().without_tasks().with_cwd(UpdateKind::Always).with_cmd(UpdateKind::Always);
    s.refresh_processes_specifics(ProcessesToUpdate::All, true, what);
    let here = |p: &Path| p.canonicalize().is_ok_and(|p| p == dir);
    // Ruft das startende Spiel selbst den Updater auf, zählt es nicht: Es wartet auf uns und hat noch keine Mod geladen
    let parents: Vec<_> = std::iter::successors(sysinfo::get_current_pid().ok(), |p| s.process(*p)?.parent()).take(32).collect();
    s.processes().values().any(|p| {
        !parents.contains(&p.pid()) && p.thread_kind().is_none() && p.name().to_string_lossy().to_lowercase().starts_with("java") && (p.cwd().is_some_and(here) || p.cmd().iter().any(|a| here(Path::new(a))))
    })
}

/// Mod-IDs aus einer NeoForge-Mod. Leer, wenn sich die Datei nicht lesen lässt.
pub(crate) fn mod_ids(jar: &Path) -> Vec<String> {
    mod_field(jar, "modId")
}

/// Ein Textfeld aller Mods in der Datei, zum Beispiel displayName
pub(crate) fn mod_field(jar: &Path, field: &str) -> Vec<String> {
    let read = || -> Option<Vec<String>> {
        let mut z = zip::ZipArchive::new(fs::File::open(jar).ok()?).ok()?;
        let mut text = String::new();
        z.by_name("META-INF/neoforge.mods.toml").ok()?.take(1 << 20).read_to_string(&mut text).ok()?;
        let t: toml::Table = toml::from_str(&text).ok()?;
        Some(t.get("mods")?.as_array()?.iter().filter_map(|m| Some(m.get(field)?.as_str()?.to_string())).collect())
    };
    read().unwrap_or_default()
}
