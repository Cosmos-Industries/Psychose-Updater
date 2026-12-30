//! Hält einen Spielordner aktuell. Fasst nur Dateien an, die der Updater selbst installiert hat.
use crate::{http, location::Location, pack::{Fetch, Item, Latest, Release, Side, parallel}, util::*};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, BTreeSet}, fs, io::{Read, Write}, path::{Path, PathBuf}, sync::atomic::{AtomicU64, Ordering::Relaxed}};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct Tracked {
    format: String,
    hash: String,
    managed: bool,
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
    choices: BTreeMap<String, bool>,
    files: BTreeMap<String, Tracked>,
}

/// Eine einzelne Änderung im Spielordner
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Op {
    path: String,
    had_old: bool,
    /// Prüfsumme der neuen Datei, None heißt entfernen
    new: Option<(String, String)>,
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
    pub versions: BTreeMap<String, String>,
}

/// geladene und gesamte Zahl der Dateien, geladene Bytes
pub type Progress<'a> = &'a (dyn Fn(u64, u64, u64) + Sync);

fn read_json<T: serde::de::DeserializeOwned>(p: &Path) -> Result<Option<T>> {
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
    fn own(&self, p: &str) -> PathBuf {
        self.dir.join(".psychose").join(p)
    }

    pub fn state(&self) -> Result<Option<State>> {
        read_json(&self.own("state.json"))
    }

    fn save(&self, s: &Option<State>) -> Result<()> {
        match s {
            Some(s) => write_atomic(&self.own("state.json"), &serde_json::to_vec_pretty(s)?),
            None => remove(&self.own("state.json")),
        }
    }

    /// Verhindert, dass zwei Updater gleichzeitig im selben Ordner arbeiten, und räumt nach einem Absturz auf.
    fn lock(&self) -> Result<fs::File> {
        if !self.dir.is_dir() {
            bail!("Der Ordner {} existiert nicht", self.dir.display());
        }
        fs::create_dir_all(self.own(""))?;
        let f = fs::OpenOptions::new().create(true).truncate(false).write(true).open(self.own("lock"))?;
        f.try_lock().map_err(|_| anyhow::anyhow!("Ein anderer Updater arbeitet gerade in diesem Ordner"))?;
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
            if let Some((format, hash)) = &op.new
                && file.is_file()
                && digest_file(format, &file)? != *hash
            {
                self.set_aside(&op.path)?;
            }
            if op.had_old { rename(&backup, &file)? } else { remove(&file)? }
        }
        self.save(&j.old)
    }

    /// Hebt eine Datei des Spielers auf, bevor sie ersetzt wird.
    fn set_aside(&self, path: &str) -> Result<()> {
        let to = self.own("konflikte").join(format!("{path}.{}", random_hex(4)?));
        fs::create_dir_all(to.parent().unwrap())?;
        fs::copy(self.dir.join(path), &to).with_context(|| format!("{path} sichern"))?;
        Ok(())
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
        let url = match &i.source {
            Fetch::Url(u) => u.clone(),
            Fetch::Pack(p) => from.url(p),
        };
        fs::create_dir_all(to.parent().unwrap())?;
        let tmp = to.with_extension(format!("{}.tmp", random_hex(6)?));
        let res = (|| {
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
        let _lock = self.lock()?;
        let latest = from.latest(&self.keys)?;
        let old = self.state()?;
        let mut state = old.clone().unwrap_or_default();
        if latest.sequence < state.highest {
            bail!("Der Speicherort liefert eine ältere Version als bereits bekannt ({}). Es wurde nichts geändert.", latest.version);
        }
        let mut wanted = state.choices.clone();
        wanted.extend(choices.iter().map(|(k, v)| (k.to_lowercase(), *v)));
        let same = wanted == state.choices;
        if state.skipped.is_some_and(|s| latest.sequence <= s) && !repair && same {
            return Ok(Report { version: state.version, skipped: true, ..Default::default() });
        }
        if latest.sequence == state.sequence && !repair && same && state.files.keys().all(|p| self.dir.join(p).is_file()) {
            return Ok(Report { version: state.version, current: true, ..Default::default() });
        }
        let release = from.release(&latest)?;
        state.choices = wanted;
        self.apply(from, &release, old, state, progress)
    }

    fn apply(&self, from: &Location, r: &Release, old: Option<State>, mut state: State, progress: Progress) -> Result<Report> {
        let Latest { version, sequence, .. } = r.latest.clone();
        let mut rep = Report { version: version.clone(), versions: r.versions.clone(), ..Default::default() };
        let intact = |p: &str, t: &Tracked| -> Result<bool> { Ok(digest_file(&t.format, &self.dir.join(p))? == t.hash) };
        let (mut files, mut ops, mut load, mut aside) = (BTreeMap::new(), Vec::new(), Vec::new(), Vec::new());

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
                if !managed && !r.meta.force.contains(&i.path) && (i.preserve || !ours) {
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
        gone.append(&mut ops);
        let ops = gone;

        let (done, bytes) = (AtomicU64::new(0), AtomicU64::new(0));
        progress(0, load.len() as u64, 0);
        parallel(&load, |i| {
            self.fetch(from, i, &bytes)?;
            progress(done.fetch_add(1, Relaxed) + 1, load.len() as u64, bytes.load(Relaxed));
            Ok(())
        })?;

        for p in &aside {
            self.set_aside(p)?;
        }
        rep.conflicts = aside;
        let managed: BTreeSet<&str> = load.iter().filter(|i| i.managed.is_some()).map(|i| i.path.as_str()).collect();
        (state.version, state.sequence, state.files) = (version, sequence, files);
        (state.highest, state.skipped) = (sequence, None);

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
                for op in &journal.ops {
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
                self.undo(&journal).context("Alte Version wiederherstellen")?;
                remove(&self.own("journal.json"))?;
                return Err(e.context("Update abgebrochen, die alte Version ist unverändert"));
            }
            rename(&self.own("journal.json"), &self.own("undo.json"))?;
            let _ = fs::remove_dir_all(self.own("staging"));
        } else {
            self.save(&Some(state))?;
        }
        Ok(rep)
    }

    /// Zurück zur vorherigen Version. Die zurückgerollte wird danach übersprungen, bis eine neuere erscheint.
    pub fn rollback(&self) -> Result<String> {
        let _lock = self.lock()?;
        let now = self.state()?.context("Hier ist noch kein Pack installiert")?;
        let j: Journal = read_json(&self.own("undo.json"))?.context("Es gibt keine vorherige Version")?;
        let mut old = j.old.clone().context("Es gibt keine vorherige Version")?;
        (old.highest, old.skipped) = (now.highest, Some(now.sequence));
        let j = Journal { ops: j.ops, old: Some(old.clone()) };
        // als laufende Änderung markieren, damit auch ein Absturz hier zu Ende geführt wird
        write_atomic(&self.own("journal.json"), &serde_json::to_vec(&j)?)?;
        remove(&self.own("undo.json"))?;
        self.undo(&j)?;
        remove(&self.own("journal.json"))?;
        Ok(old.version)
    }
}
