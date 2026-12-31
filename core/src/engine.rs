//! Steuerung der App: ein Befehl mit JSON rein, JSON raus. Läuft ohne Fenster und ist deshalb vollständig testbar.
use crate::{appupdate, gameserver::{Want, mismatch, want}, admin::Admin, history, http, launchers::*, link, location::Location, pack::{Entry, Latest, Release, Side}, play, pruefen, problem::{self, Fix, Problem, Source}, report, setup::*, status::{self, GameServer}, step::Step, transfer::What, update::{Report, game_running, mod_field, read_json}, util::*, vorgabe};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::{BTreeMap, BTreeSet}, fs, path::{Path, PathBuf}, sync::{Mutex, MutexGuard, TryLockError}, time::Duration};

/// Abstand der automatischen Prüfungen in Sekunden
const EVERY: u64 = 30 * 60;
/// nach einem Fehler oder solange Minecraft läuft
const SOON: u64 = 60;

/// Nachricht an die Oberfläche
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Event {
    /// ein Schritt der laufenden Aufgabe
    Step { text: String, done: u64, total: u64 },
    /// Zustand neu abfragen
    Changed,
    /// Systembenachrichtigung
    Notice { title: String, text: String },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub from: String,
    pub keys: Vec<String>,
    /// im Hintergrund weiterlaufen und mit dem Computer starten
    pub background: bool,
    pub notify: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { from: String::new(), keys: vec![], background: true, notify: true }
    }
}

/// Was die Oberfläche über das Pack wissen muss, auch ohne Internet
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PackInfo {
    pub from: String,
    pub version: String,
    pub sequence: u64,
    pub versions: BTreeMap<String, String>,
    pub changelog: Vec<Entry>,
    pub mods: Vec<PackMod>,
    #[serde(default)]
    pub reports: String,
    #[serde(default)]
    pub game: GameServer,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PackMod {
    pub name: String,
    pub version: String,
    pub category: String,
    pub side: Side,
    pub optional: bool,
    pub default: bool,
    pub path: String,
    /// Die Datei ist genau so bei Modrinth veröffentlicht
    #[serde(default)]
    pub known: bool,
}

impl PackInfo {
    fn new(from: &str, r: &Release) -> PackInfo {
        let mods = r.meta.mods.iter().filter_map(|m| {
            let i = r.items.iter().find(|i| i.managed.as_ref().is_some_and(|x| x.name == m.name && (m.optional == x.option.is_some())))?;
            let default = i.managed.as_ref()?.option.as_ref().is_none_or(|o| o.default);
            Some(PackMod { name: m.name.clone(), version: m.version.clone(), category: m.category.clone(), side: m.side, optional: m.optional, default, path: i.path.clone(), known: m.project.is_some() })
        });
        PackInfo { from: from.into(), version: r.latest.version.clone(), sequence: r.latest.sequence, versions: r.versions.clone(), changelog: r.meta.changelog.clone(), mods: mods.collect(), reports: r.meta.reports.clone(), game: r.meta.game.clone() }
    }
}

#[derive(Clone, Debug, Serialize)]
struct Job {
    title: String,
    step: String,
    done: u64,
    total: u64,
    /// bisherige Schritte dieser Aufgabe
    steps: Vec<String>,
}

#[derive(Default)]
struct Live {
    job: Option<Job>,
    checked: u64,
    next: u64,
    offline: Option<String>,
    /// Minecraft läuft, diese Version wartet
    waiting: Option<String>,
    /// letzter Fehler je Spielordner
    problems: BTreeMap<PathBuf, String>,
    hints: BTreeMap<PathBuf, String>,
    /// passende Version je Spielordner und der zuletzt gemeldete Hinweis
    wants: BTreeMap<PathBuf, (Want, Option<String>)>,
    app: Option<AppReady>,
    app_error: Option<String>,
}

/// Neue Version der App. Ohne Datei muss der Spieler sie selbst laden.
#[derive(Clone, Debug, Serialize)]
pub struct AppReady {
    pub version: String,
    pub file: Option<PathBuf>,
    pub url: String,
    /// nur auf Knopfdruck, weil das System nach dem Passwort fragt
    pub ask: bool,
    /// ein Versuch hat schon nicht geklappt, dann nur noch auf Wunsch
    pub failed: bool,
    #[serde(skip)]
    pub expect: appupdate::AppFile,
}

/// Neuester Stand je Speicherort
type Sources = BTreeMap<String, Result<(Location, Latest, Option<Release>)>>;

pub struct Engine {
    pub dirs: Dirs,
    /// Befehlszeilenprogramm neben der App, wird für Prism fest abgelegt
    pub cli: PathBuf,
    /// Version der App und ihr Paket ("windows", "linux"), falls sie sich selbst erneuern kann
    pub version: String,
    pub package: Option<String>,
    pub neoforge: String,
    pub modrinth: String,
    /// Liste der Releases, aus denen sich die App erneuert
    pub project: String,
    /// Config-Datei mit der verschlüsselten Adresse des Modpacks, siehe `vorgabe`
    pub vorgabe: String,
    pub emit: Box<dyn Fn(Event) + Send + Sync>,
    live: Mutex<Live>,
    work: Mutex<()>,
    pub(crate) admin: Mutex<Admin>,
}

fn args<T: serde::de::DeserializeOwned>(v: Value) -> Result<T> {
    serde_json::from_value(v).context("Ungültige Eingabe")
}

#[derive(Deserialize)]
struct Feedback {
    topic: String,
    kind: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    note: String,
    #[serde(default)]
    log: bool,
    text: Option<String>,
}

#[derive(Deserialize)]
struct ReportArgs {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    note: String,
    /// fertiger Text zum Senden, ohne ihn kommt nur die Vorschau
    text: Option<String>,
}

/// `adresse#schlüssel`, alles, was ein Spieler zum Einrichten braucht
pub fn parse_invite(text: &str) -> Result<Quelle> {
    let (from, keys) = text.trim().split_once('#').context("Das ist keine vollständige Einladung. Bitte die ganze Zeile kopieren.")?;
    from.parse::<Location>()?;
    let keys: Vec<String> = keys.split(',').map(|k| k.trim().to_string()).filter(|k| !k.is_empty()).collect();
    if keys.is_empty() || !keys.iter().all(|k| crate::sign::valid_public(k)) {
        bail!("Der Schlüssel in der Einladung ist unvollständig. Bitte die ganze Zeile kopieren.");
    }
    Ok(Quelle { from: from.trim().trim_end_matches('/').into(), keys, paused: false })
}

fn id_of(k: Kind, place: &Path) -> String {
    let k = serde_json::to_value(k).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default();
    format!("{k}-{}", &sha256(place.to_string_lossy().as_bytes())[..8])
}

fn install_id(i: &Install) -> String {
    id_of(i.launcher, if i.data.as_os_str().is_empty() { &i.dir } else { &i.data })
}

impl Engine {
    pub fn new(dirs: Dirs, cli: PathBuf, vorgabe: String, emit: Box<dyn Fn(Event) + Send + Sync>) -> Engine {
        Engine { dirs, cli, version: env!("CARGO_PKG_VERSION").into(), package: None, neoforge: NEOFORGE.into(), modrinth: crate::publish::MODRINTH.into(), project: appupdate::project(), vorgabe, emit, live: Default::default(), work: Default::default(), admin: Default::default() }
    }

    fn live(&self) -> MutexGuard<'_, Live> {
        self.live.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn changed(&self) {
        (self.emit)(Event::Changed);
    }

    pub fn settings(&self) -> Settings {
        read_json(&self.dirs.app.join("einstellungen.json")).ok().flatten().unwrap_or_default()
    }

    fn save_settings(&self, s: &Settings) -> Result<()> {
        write_atomic(&self.dirs.app.join("einstellungen.json"), &serde_json::to_vec_pretty(s)?)
    }

    /// Woher neue Instanzen ihr Pack bekommen
    pub fn quelle(&self) -> Option<Quelle> {
        let s = self.settings();
        (!s.from.is_empty()).then_some(Quelle { from: s.from, keys: s.keys, paused: false })
    }

    pub(crate) fn pack(&self) -> Option<PackInfo> {
        read_json(&self.dirs.app.join("pack.json")).ok().flatten()
    }

    /// Führt eine Aufgabe aus und zeigt jeden Schritt an. Es läuft immer nur eine.
    pub(crate) fn job<T>(&self, title: &str, f: impl FnOnce(&(dyn Fn(Step) + Sync)) -> Result<T>) -> Result<T> {
        let _one = match self.work.try_lock() {
            Ok(g) => g,
            Err(TryLockError::Poisoned(p)) => p.into_inner(), // nach einem Absturz weiterarbeiten
            Err(_) => bail!("Es läuft gerade noch etwas anderes. Bitte kurz warten."),
        };
        /// Räumt die Anzeige auch dann auf, wenn die Aufgabe abstürzt
        struct Clear<'a>(&'a Engine);
        impl Drop for Clear<'_> {
            fn drop(&mut self) {
                self.0.live().job = None;
                self.0.changed();
            }
        }
        let _clear = Clear(self);
        self.live().job = Some(Job { title: title.into(), step: title.into(), done: 0, total: 0, steps: vec![] });
        self.changed();
        f(&|s: Step| {
            let text = s.to_string();
            if let Some(j) = &mut self.live().job {
                (j.step, j.done, j.total) = (text.clone(), s.done, s.total);
                if j.steps.len() < 2000 {
                    j.steps.push(text.clone());
                }
            }
            (self.emit)(Event::Step { text, done: s.done, total: s.total });
        })
    }

    fn log(&self, launcher: &str, title: &str, lines: Vec<String>, error: bool) {
        let _ = history::add(&self.dirs, launcher, title, lines, error);
    }

    fn notify(&self, title: impl Into<String>, text: impl Into<String>) {
        if self.settings().notify {
            (self.emit)(Event::Notice { title: title.into(), text: text.into() });
        }
    }

    /// Befehle der Oberfläche
    pub fn call(&self, name: &str, v: Value) -> Result<Value> {
        #[derive(Deserialize)]
        struct Id {
            id: String,
        }
        let res = match name {
            "state" => return self.state(),
            "history" => return Ok(serde_json::to_value(history::read(&self.dirs, 300))?),
            "mods" => return self.mods(),
            "source" => self.set_source(v["invite"].as_str().unwrap_or("")),
            "setup" => {
                #[derive(Deserialize)]
                struct A {
                    ids: Vec<String>,
                }
                self.setup(&args::<A>(v)?.ids)
            }
            "adopt" => {
                #[derive(Deserialize)]
                struct A {
                    dir: PathBuf,
                }
                self.adopt(&args::<A>(v)?.dir)
            }
            "check" => {
                self.refresh();
                Ok(Value::Null)
            }
            "repair" => self.all("Dateien werden geprüft", true, &BTreeMap::new()),
            "rollback" => self.rollback(),
            "server" => self.game_server(),
            "option" => {
                #[derive(Deserialize)]
                struct A {
                    name: String,
                    on: bool,
                }
                let a: A = args(v)?;
                self.all(&format!("{} wird {}", a.name, if a.on { "eingeschaltet" } else { "ausgeschaltet" }), false, &BTreeMap::from([(a.name.clone(), a.on)]))
            }
            "move" => self.relocate(args(v)?),
            "default" => self.edit_registry(|r| {
                let id = args::<Id>(v)?.id;
                let n = r.installs.iter().position(|i| install_id(i) == id).context("Launcher nicht gefunden")?;
                let i = r.installs.remove(n);
                r.installs.insert(0, i);
                Ok(())
            }),
            "drop" => self.drop_install(&args::<Id>(v)?.id),
            "cancel_import" => {
                let id = args::<Id>(v)?.id;
                self.edit_registry(|r| {
                    r.pending.retain(|p| p.id != id);
                    Ok(())
                })
            }
            "play" => self.play(v["id"].as_str()),
            "open_launcher" => {
                let k: Kind = args(v["kind"].clone())?;
                play::open(k, None).map(|()| Value::Null)
            }
            "settings" => {
                #[derive(Deserialize)]
                struct A {
                    background: Option<bool>,
                    notify: Option<bool>,
                }
                let (a, mut s): (A, _) = (args(v)?, self.settings());
                s.background = a.background.unwrap_or(s.background);
                s.notify = a.notify.unwrap_or(s.notify);
                self.save_settings(&s).map(|()| Value::Null)
            }
            "own_toggle" => self.own_toggle(v["path"].as_str().unwrap_or(""), v["on"] == true),
            "own_add" => {
                #[derive(Deserialize)]
                struct A {
                    files: Vec<PathBuf>,
                }
                let to = self.first()?.dir;
                self.add_mods(&args::<A>(v)?.files, &to)
            }
            "problem_fix" => self.problem_fix(&args::<Id>(v)?.id),
            "problem_dismiss" => {
                let id = args::<Id>(v)?.id;
                problem::edit(&self.dirs, |l| l.retain(|p| p.id != id));
                Ok(Value::Null)
            }
            "report" => return self.report(args(v)?),
            "feedback" => return self.feedback(args(v)?),
            "ui_error" => {
                // Fehler in der Oberfläche landen wie Abstürze in der Liste
                let text: String = v["text"].as_str().unwrap_or("").chars().take(4000).collect();
                let p = Problem { source: Source::App, title: "Fehler in der Anzeige".into(), cause: "Das ist ein Fehler im Updater, nicht bei dir.".into(), help: "Updates laufen weiter. Schick bitte einen Bericht.".into(), detail: text, time: history::now(), ..Default::default() };
                problem::add(&self.dirs, p).map(|_| Value::Null)
            }
            n if n.starts_with("admin_") => self.admin_call(&n[6..], v),
            _ => bail!("Unbekannter Befehl {name}"),
        };
        self.changed();
        res
    }

    fn edit_registry(&self, f: impl FnOnce(&mut Registry) -> Result<()>) -> Result<Value> {
        let mut r = self.dirs.registry()?;
        f(&mut r)?;
        self.dirs.save(&r)?;
        Ok(Value::Null)
    }

    fn first(&self) -> Result<Install> {
        self.dirs.registry()?.installs.into_iter().next().context("Psychose ist noch in keinem Launcher eingerichtet")
    }

    fn state(&self) -> Result<Value> {
        let (reg, quelle, pack) = (self.dirs.registry()?, self.quelle(), self.pack());
        let live = self.live();
        let mut list = Vec::new();
        let how = |k: Kind| match k.how() {
            How::Instance => "instance",
            How::Profile => "profile",
            How::Folder => "folder",
            _ => "import",
        };
        for (n, i) in reg.installs.iter().enumerate() {
            let u = updater(&self.dirs, &i.dir, &[]);
            let st = u.state().ok().flatten();
            list.push(json!({"id": install_id(i), "kind": i.launcher, "name": i.launcher.name(), "how": how(i.launcher), "used": true, "default": n == 0,
                "dir": i.dir, "found": i.dir.is_dir(), "version": st.as_ref().map(|s| s.version.clone()), "sequence": st.as_ref().map(|s| s.sequence),
                "skipped": st.as_ref().is_some_and(|s| s.skipped.is_some()), "previous": u.previous(),
                "mismatch": live.wants.get(&i.dir).and_then(|w| mismatch(st.as_ref()?, &w.0)),
                "problem": live.problems.get(&i.dir), "hint": live.hints.get(&i.dir)}));
        }
        for l in self.dirs.detect() {
            if !reg.installs.iter().any(|i| i.launcher == l.kind && i.data == l.data) {
                list.push(json!({"id": id_of(l.kind, &l.data), "kind": l.kind, "name": l.kind.name(), "how": how(l.kind), "used": false, "default": false, "found": true, "dir": l.data}));
            }
        }
        let pending: Vec<Value> = reg.pending.iter().filter(|p| import_path(&self.dirs, p.launcher).is_file())
            .map(|p| json!({"id": p.id, "kind": p.launcher, "name": p.launcher.name(), "file": import_path(&self.dirs, p.launcher), "moving": p.then.is_some()})).collect();
        let pack = pack.map(|p| json!({"version": p.version, "sequence": p.sequence, "versions": p.versions, "changelog": p.changelog, "mods": p.mods.len()}));
        let s = self.settings();
        Ok(json!({
            "app": self.version, "app_update": live.app, "source": quelle.map(|q| q.from), "launchers": list, "pending": pending, "pack": pack,
            "settings": {"background": s.background, "notify": s.notify}, "job": live.job, "checked": live.checked, "next": live.next,
            "problems": problem::list(&self.dirs), "offline": live.offline, "waiting": live.waiting, "admin": self.has_admin(), "data": self.dirs.app,
        }))
    }

    /// Verbindet ohne Rückfrage beim Server, die nächste Prüfung folgt sofort.
    pub(crate) fn connect(&self, q: &Quelle) -> Result<()> {
        self.save_settings(&Settings { from: q.from.clone(), keys: q.keys.clone(), ..self.settings() })?;
        self.live().next = 0;
        Ok(())
    }

    fn set_source(&self, invite: &str) -> Result<Value> {
        let q = vorgabe::open(&self.vorgabe, invite)?;
        let latest = q.from.parse::<Location>()?.latest(&q.keys)?;
        for i in self.dirs.registry()?.installs {
            if i.dir.is_dir() {
                Quelle { paused: Quelle::read(&i.dir).is_ok_and(|x| x.paused), ..q.clone() }.write(&i.dir)?;
            }
        }
        self.save_settings(&Settings { from: q.from.clone(), keys: q.keys.clone(), ..self.settings() })?;
        self.log("", "Modpack verbunden", vec![format!("Adresse: {}", q.from), format!("Neueste Version: {}", latest.version)], false);
        self.load(&q)?;
        Ok(Value::Null)
    }

    /// Holt den neuesten Stand und merkt sich Changelog und Modliste für die Anzeige.
    fn load(&self, q: &Quelle) -> Result<(Location, Latest, Option<Release>)> {
        let from: Location = q.from.parse()?;
        let latest = from.latest(&q.keys)?;
        let known = self.pack().is_some_and(|p| p.from == q.from && p.sequence == latest.sequence);
        let release = if known { None } else { Some(from.release(&latest, &self.dirs.cache())?) };
        if let Some(r) = &release {
            write_atomic(&self.dirs.app.join("pack.json"), &serde_json::to_vec(&PackInfo::new(&q.from, r))?)?;
        }
        Ok((from, latest, release))
    }

    /// Wird alle paar Sekunden aufgerufen und entscheidet selbst, ob etwas zu tun ist.
    pub fn tick(&self) {
        if self.live().job.is_some() {
            return;
        }
        self.imports();
        self.crashes();
        if history::now() >= self.live().next {
            self.refresh();
        }
    }

    /// Hat der Spieler eine Import-Datei importiert? Dann füllen und einen begonnenen Umzug beenden.
    fn imports(&self) {
        let Ok(reg) = self.dirs.registry() else { return };
        if reg.pending.is_empty() {
            return;
        }
        let found = self.dirs.detect();
        for p in reg.pending {
            let Some((l, dir)) = found.iter().filter(|l| l.kind == p.launcher).find_map(|l| Some((l, imported(l, &p.id)?))) else { continue };
            let wait = {
                let l = self.live();
                l.problems.contains_key(&dir) && history::now() < l.next
            };
            if wait {
                continue; // nach einem Fehler nicht im Sekundentakt wiederholen
            }
            let name = l.kind.name();
            let res = self.job(&format!("Psychose wird in {name} eingerichtet"), |say| {
                let out = self.with_setup(BTreeMap::new(), say, |s| s.complete(l, dir.clone()))?;
                let Outcome::Done(i, r) = out else { bail!("Import fehlt") };
                self.done_setup(&i, &r, say)?;
                if let Some(m) = &p.then {
                    self.finish(m, &i, say)?;
                }
                Ok(())
            });
            match res {
                Ok(()) => {
                    self.solved(&dir);
                    self.notify("Psychose ist fertig eingerichtet", format!("Du kannst jetzt in {name} spielen."));
                }
                Err(e) => {
                    self.problem(&dir, name, &e);
                    self.live().next = history::now() + SOON;
                }
            }
        }
    }

    /// Geht das Internet, auch wenn der Speicherort nicht antwortet?
    fn explain(&self, e: &anyhow::Error) -> Problem {
        problem::explain(e, || http::exists(&self.modrinth).is_ok())
    }

    fn problem(&self, dir: &Path, launcher: &str, e: &anyhow::Error) {
        self.live().problems.insert(dir.into(), format!("{e:#}"));
        let p = Problem { launcher: launcher.into(), dir: dir.into(), ..self.explain(e) };
        self.found(p);
        self.changed();
    }

    /// Neues Problem merken, in den Verlauf schreiben und melden
    fn found(&self, p: Problem) {
        let (title, lines) = (p.title.clone(), [&p.cause, &p.help, &p.detail].into_iter().filter(|l| !l.is_empty()).cloned().collect());
        let (launcher, text, quiet) = (p.launcher.clone(), format!("{} {}", p.cause, p.help), p.harmless && p.source == Source::Update);
        if problem::add(&self.dirs, p).unwrap_or(true) {
            self.log(&launcher, &title, lines, true);
            if !quiet {
                self.notify(title, text);
            }
        }
    }

    fn solved(&self, dir: &Path) {
        self.live().problems.remove(dir);
        problem::solved(&self.dirs, dir);
    }

    /// Ist Minecraft abgestürzt? Dann Ursache suchen und dabei gleich alle Dateien des Packs prüfen.
    fn crashes(&self) {
        for i in self.dirs.registry().map(|r| r.installs).unwrap_or_default() {
            let Some((log, text)) = problem::crash(&i.dir) else { continue };
            let res = self.job("Ursache des Absturzes wird gesucht", |say| {
                say(Step::new(format!("Lese {}", log.file_name().unwrap_or_default().to_string_lossy())));
                let q = Quelle::read(&i.dir)?;
                let u = updater(&self.dirs, &i.dir, &q.keys);
                let mut p = problem::explain_crash(&i, &u, log.clone(), &text);
                // Beschädigte oder fehlende Dateien des Packs sind schnell ausgeschlossen
                if !q.paused
                    && let Ok(r) = q.from.parse().and_then(|l| u.update(&l, &BTreeMap::new(), true, say))
                {
                    let n = r.added.len() + r.replaced.len();
                    if n > 0 {
                        history::add_report(&self.dirs, i.launcher.name(), &r)?;
                        p.help = format!("{n} beschädigte oder fehlende Dateien des Packs wurden ersetzt. Starte noch einmal. {}", p.help);
                    }
                }
                Ok(p)
            });
            match res {
                Ok(p) => self.found(p),
                Err(e) => self.log(i.launcher.name(), "Absturz ließ sich nicht untersuchen", vec![format!("{e:#}")], true),
            }
        }
    }

    fn problem_fix(&self, id: &str) -> Result<Value> {
        let p = problem::list(&self.dirs).into_iter().find(|p| p.id == id).context("Das hat sich schon erledigt")?;
        match p.fix {
            Some(Fix::Repair) => self.all("Dateien werden geprüft", true, &BTreeMap::new())?,
            Some(Fix::Rollback) => self.rollback()?,
            Some(Fix::Disable { path }) => {
                let i = self.dirs.registry()?.installs.into_iter().find(|i| i.dir == p.dir).context("Launcher nicht gefunden")?;
                self.toggle_in(&i, &path, false)?
            }
            None => bail!("Dafür gibt es keine automatische Lösung"),
        };
        problem::edit(&self.dirs, |l| l.retain(|p| p.id != id));
        Ok(Value::Null)
    }

    /// Bericht zeigen oder senden. Gesendet wird genau der Text, den der Spieler gesehen hat.
    fn report(&self, a: ReportArgs) -> Result<Value> {
        let p = problem::list(&self.dirs).into_iter().find(|p| p.id == a.id).context("Das hat sich schon erledigt")?;
        pruefen::input(&a.name, pruefen::NAME, "Dein Name")?;
        pruefen::input(&a.note, pruefen::NOTE, "Deine Nachricht")?;
        let Some(text) = a.text else {
            return Ok(json!({"text": report::build(&self.dirs, &p, &a.name, &a.note)}));
        };
        let sent = self.deliver(&p.id, &text)?;
        if sent["sent"] == true {
            problem::edit(&self.dirs, |l| l.iter_mut().filter(|p| p.id == a.id).for_each(|p| p.sent = true));
            self.log(&p.launcher, "Fehlerbericht an den Admin gesendet", vec![p.title], false);
            self.changed();
        }
        Ok(sent)
    }

    /// Wunsch, Lob oder Problem. Erst Vorschau, dann senden, wie beim Fehlerbericht.
    fn feedback(&self, a: Feedback) -> Result<Value> {
        let Some(text) = a.text else {
            let i = self.first().ok();
            return Ok(json!({"text": report::feedback(&self.dirs, &a.topic, &a.kind, i.as_ref(), &a.name, &a.note, a.log)?}));
        };
        if text.trim().is_empty() {
            bail!("Bitte schreibe erst etwas");
        }
        let sent = self.deliver(&random_hex(6)?, &text)?;
        if sent["sent"] == true {
            self.log("", "Feedback an den Admin gesendet", text.lines().take(1).map(String::from).collect(), false);
            self.changed();
        }
        Ok(sent)
    }

    fn deliver(&self, id: &str, text: &str) -> Result<Value> {
        let text = &pruefen::plain(text, usize::MAX, true);
        if text.len() > report::MAX {
            bail!("Die Nachricht ist zu groß");
        }
        let base = self.pack().map(|p| p.reports).filter(|r| !r.is_empty()).or_else(|| match self.quelle()?.from.parse() {
            Ok(Location::Web { base, .. }) => Some(base),
            _ => None,
        });
        let mut sent = base.map(|b| report::send(&b, text));
        if !matches!(sent, Some(Ok(true)))
            && let Some(game) = self.pack().map(|p| p.game.address).filter(|a| !a.is_empty())
            && let Some(q) = self.quelle()
        {
            sent = Some(link::report(&game, &q.keys, text));
        }
        if let Some(Ok(true)) = sent {
            return Ok(json!({"sent": true}));
        }
        // Kein Server oder nicht erreichbar: als Datei zum selbst Verschicken
        let file = self.dirs.app.join("berichte").join(format!("Psychose-Bericht-{id}.txt"));
        write_atomic(&file, text.as_bytes())?;
        let why = match sent {
            Some(Err(e)) => format!("{e:#}"),
            _ => "Für dieses Modpack nimmt kein Server Berichte an.".into(),
        };
        Ok(json!({"sent": false, "file": file, "why": why}))
    }

    /// Prüft Modpack und App auf Updates. Fehler landen in Anzeige und Verlauf.
    pub fn refresh(&self) {
        self.refresh_pack();
        self.refresh_app();
    }

    fn tried(&self) -> PathBuf {
        self.dirs.app.join("app/versucht")
    }

    fn refresh_app(&self) {
        let Some(q) = self.quelle().filter(|_| self.live().offline.is_none()) else { return };
        let find = || -> Result<Option<AppReady>> {
            let from: Location = q.from.parse()?;
            let system = self.package.as_deref().unwrap_or(if cfg!(windows) { "windows" } else { "linux" });
            let Some(r) = appupdate::newest(&self.project, &from, &q.keys, system)?.filter(|r| appupdate::newer(&r.app, &self.version)) else { return Ok(None) };
            let Some(f) = r.files.get(system) else { return Ok(None) };
            let failed = fs::read_to_string(self.tried()).is_ok_and(|t| t == r.app);
            let ready = AppReady { version: r.app, file: None, url: appupdate::address(&from, f), ask: self.package.as_deref() == Some("deb"), failed, expect: f.clone() };
            if self.package.is_none() {
                return Ok(Some(ready));
            }
            if let Some(old) = self.live().app.clone().filter(|a| a.expect == *f && a.file.as_ref().is_some_and(|p| p.is_file())) {
                return Ok(Some(old));
            }
            let file = self.job(&format!("App {} wird geladen", ready.version), |say| appupdate::fetch(&self.dirs, &from, f, say))?;
            self.log("", &format!("App {} geladen", ready.version), vec![if ready.ask { "Zum Installieren auf „Jetzt installieren“ klicken" } else { "Wird installiert, sobald das Fenster zu ist" }.into()], false);
            Ok(Some(AppReady { file: Some(file), ..ready }))
        };
        match find() {
            Ok(a) => {
                let mut l = self.live();
                (l.app, l.app_error) = (a, None);
            }
            Err(e) => {
                let t = format!("{e:#}");
                if self.live().app_error.replace(t.clone()) != Some(t.clone()) {
                    self.log("", "Neue Version der App ließ sich nicht laden", vec![t], true);
                }
            }
        }
        self.changed();
    }

    /// Ist eine neue Version der App da, die ohne Nachfrage installiert werden darf?
    pub fn app_waiting(&self) -> bool {
        let l = self.live();
        l.job.is_none() && l.app.as_ref().is_some_and(|a| a.file.is_some() && !a.failed && !a.ask)
    }

    /// Gibt die neue Version zum Installieren heraus und merkt sich den Versuch, damit es keine Endlosschleife gibt.
    pub fn take_app(&self) -> Result<(PathBuf, String)> {
        if self.live().job.is_some() {
            bail!("Es läuft gerade noch etwas anderes. Bitte kurz warten.");
        }
        let a = self.live().app.take().context("Es gibt keine neue Version der App")?;
        let file = a.file.context("Diese Installation kann sich nicht selbst erneuern")?;
        if !appupdate::check(&file, &a.expect) {
            bail!("Die neue Version der App ist beschädigt und wird noch einmal geladen");
        }
        write_atomic(&self.tried(), a.version.as_bytes())?;
        Ok((file, a.expect.sha256))
    }

    fn refresh_pack(&self) {
        let now = history::now();
        self.live().next = now + EVERY;
        let main = self.quelle();
        let installs: Vec<(Install, Quelle)> = self.dirs.registry().map(|r| r.installs).unwrap_or_default().into_iter()
            .filter_map(|i| Quelle::read(&i.dir).ok().filter(|q| !q.paused).map(|q| (i, q))).collect();
        let mut sources: Sources = BTreeMap::new();
        for q in main.iter().chain(installs.iter().map(|(_, q)| q)) {
            if !sources.contains_key(&q.from) {
                sources.insert(q.from.clone(), self.load(q));
            }
        }
        let offline = sources.values().find_map(|r| r.as_ref().err()).map(|e| self.explain(e)).map(|p| format!("{} {}", p.cause, p.help));
        {
            let mut l = self.live();
            if offline.is_none() {
                l.checked = now;
            } else {
                l.next = now + SOON;
            }
            (l.offline, l.waiting) = (offline, None);
        }
        // Zuerst feststellen, wer etwas braucht. Nur dann erscheint eine Aufgabe in der Anzeige.
        let mut need = Vec::new();
        for (i, q) in &installs {
            let Some(Ok((from, latest, release))) = sources.get(&q.from) else { continue };
            let u = updater(&self.dirs, &i.dir, &q.keys);
            let st = u.state().ok().flatten();
            let new = st.as_ref().is_none_or(|s| latest.sequence > s.sequence && s.skipped.is_none_or(|x| latest.sequence > x));
            let again = {
                let l = self.live();
                l.hints.contains_key(&i.dir) || l.problems.contains_key(&i.dir)
            };
            let broken = again || st.as_ref().is_some_and(|s| s.missing(&i.dir));
            if !new && !broken {
                continue;
            }
            if game_running(&i.dir) {
                let mut l = self.live();
                l.waiting = Some(latest.version.clone());
                l.next = now + SOON / 4;
                continue;
            }
            need.push((i, u, from, latest, release, new));
        }
        if need.is_empty() {
            self.match_server(&installs, &sources);
            return self.changed();
        }
        let title = match need.iter().find(|n| n.5) {
            Some(n) => format!("Version {} wird installiert", n.3.version),
            None => "Dateien werden geprüft".into(),
        };
        let mut done: Vec<(&Install, Report)> = Vec::new();
        let res = self.job(&title, |say| {
            for (i, u, from, latest, release, _) in &need {
                let several = |s: Step| say(if need.len() > 1 { Step { text: format!("{}: {}", i.launcher.name(), s.text), ..s } } else { s });
                let one = u.update_to(from, latest, release.as_ref(), &BTreeMap::new(), false, &several).and_then(|r| {
                    history::add_report(&self.dirs, i.launcher.name(), &r)?;
                    self.loader(i, &r, &several)?;
                    Ok(r)
                });
                match one {
                    Ok(r) => {
                        self.solved(&i.dir);
                        done.push((i, r));
                    }
                    Err(e) => {
                        self.live().next = now + SOON;
                        self.problem(&i.dir, i.launcher.name(), &e);
                    }
                }
            }
            Ok(())
        });
        if res.is_err() {
            self.live().next = now + SOON / 4; // eine andere Aufgabe war schneller
            return;
        }
        if let Some((i, r)) = done.iter().find(|(_, r)| !r.current && !r.skipped) {
            let place = if done.len() > 1 { format!("in {} Launchern", done.len()) } else { format!("im {}", i.launcher.name()) };
            let n = self.pack().and_then(|p| p.changelog.first().map(|c| c.changes.len())).unwrap_or(0);
            let text = if n == 1 { "Eine Änderung".into() } else { format!("{n} Änderungen") };
            self.notify(format!("Psychose ist auf Version {}", r.version), format!("Aktualisiert {place}. {text}."));
        }
        self.match_server(&installs, &sources);
        self.changed();
    }

    /// Passt jede Installation zum Minecraft-Server? Ein neuer Unterschied wird einmal gemeldet.
    fn match_server(&self, installs: &[(Install, Quelle)], sources: &Sources) {
        let mut wants = BTreeMap::new();
        let mut news = None;
        for (i, q) in installs {
            let (Ok(from), Ok(Some(st))) = (q.from.parse(), updater(&self.dirs, &i.dir, &[]).state()) else { continue };
            let latest = sources.get(&q.from).and_then(|r| r.as_ref().ok()).map(|r| &r.1);
            let Some(w) = want(&from, &st.reports, &st.listed, st.sequence, latest, &self.dirs.cache()) else { continue };
            let text = mismatch(&st, &w);
            let before = self.live().wants.get(&i.dir).and_then(|w| w.1.clone());
            if text.is_some() && text != before {
                news = text.clone();
            }
            wants.insert(i.dir.clone(), (w, text));
        }
        self.live().wants = wants;
        if let Some(t) = news {
            self.notify("Deine Mods passen nicht zum Server", t);
        }
    }

    /// NeoForge passend halten. Muss der Spieler etwas tun, bleibt der Hinweis sichtbar.
    fn loader(&self, i: &Install, r: &Report, say: &(dyn Fn(Step) + Sync)) -> Result<()> {
        let hint = ensure_loader(i, &r.versions, &self.neoforge, &self.dirs, say)?;
        let dup = r.duplicates.first().map(|d| format!("Eine eigene Mod gibt es auch im Pack: {d}. Bitte schalte deine aus, sonst startet Minecraft nicht."));
        let Some(h) = hint.or(dup) else {
            self.live().hints.remove(&i.dir);
            return Ok(());
        };
        if self.live().hints.insert(i.dir.clone(), h.clone()).as_ref() != Some(&h) {
            self.log(i.launcher.name(), "Hinweis", vec![h.clone()], false);
            self.notify("Psychose braucht kurz dich", h);
        }
        Ok(())
    }

    fn with_setup<T>(&self, choices: BTreeMap<String, bool>, say: &(dyn Fn(Step) + Sync), f: impl FnOnce(&Setup) -> Result<T>) -> Result<T> {
        let quelle = self.quelle().context("Es ist noch kein Modpack verbunden")?;
        let exe = install_exe(&self.dirs, &self.cli).context("Updater ablegen")?;
        f(&Setup { dirs: &self.dirs, quelle, choices, progress: say, neoforge: &self.neoforge, exe })
    }

    fn done_setup(&self, i: &Install, r: &Report, say: &(dyn Fn(Step) + Sync)) -> Result<()> {
        let mut lines = vec![format!("Spielordner: {}", i.dir.display())];
        if i.launcher.how() == How::Profile {
            lines.push("NeoForge installiert und Profil „Psychose“ angelegt".into());
        }
        if let Some(s) = &r.server {
            lines.push(format!("In die Serverliste eingetragen: {s}"));
        }
        lines.push(format!("Starthilfe eingetragen, sie sucht vor jedem Spielstart nach Updates: {HELPER_FILE}"));
        lines.extend(history::lines(r));
        self.log(i.launcher.name(), &format!("Eingerichtet mit Version {}", r.version), lines, false);
        self.loader(i, r, say)
    }

    fn setup(&self, ids: &[String]) -> Result<Value> {
        let found = self.dirs.detect();
        let list: Vec<&Launcher> = ids.iter().map(|id| found.iter().find(|l| id_of(l.kind, &l.data) == *id).context("Launcher nicht gefunden")).collect::<Result<_>>()?;
        if list.is_empty() {
            bail!("Bitte mindestens einen Launcher auswählen");
        }
        let choices = self.first().and_then(|i| updater(&self.dirs, &i.dir, &[]).choices()).unwrap_or_default();
        let (mut import, mut failed) = (Vec::new(), Vec::new());
        self.job("Psychose wird eingerichtet", |say| {
            for l in &list {
                let res = self.with_setup(choices.clone(), say, |s| s.run(l, Duration::ZERO)).and_then(|o| match o {
                    Outcome::Done(i, r) => self.done_setup(&i, &r, say),
                    Outcome::Import(f) => {
                        self.log(l.kind.name(), "Import-Datei erstellt", vec![f.display().to_string()], false);
                        import.push(json!({"kind": l.kind, "name": l.kind.name(), "file": f}));
                        Ok(())
                    }
                });
                if let Err(e) = res {
                    let p = Problem { title: format!("Einrichtung im {} hat nicht geklappt", l.kind.name()), launcher: l.kind.name().into(), dir: l.data.clone(), ..self.explain(&e) };
                    failed.push(format!("{}: {} {}", l.kind.name(), p.cause, p.help));
                    self.found(p);
                } else {
                    self.solved(&l.data);
                }
            }
            Ok(())
        })?;
        if !failed.is_empty() {
            bail!("{}", failed.join("\n"));
        }
        Ok(json!({"import": import}))
    }

    fn adopt(&self, dir: &Path) -> Result<Value> {
        let looks = |d: &Path| ["mods", "config", "options.txt", "saves"].iter().any(|p| d.join(p).exists());
        let dir = [dir.to_path_buf(), dir.join("minecraft"), dir.join(".minecraft")].into_iter().find(|d| looks(d))
            .context("Das sieht nicht wie ein Spielordner aus. Er enthält sonst Ordner wie mods, config oder saves.")?;
        self.job("Ordner wird übernommen", |say| {
            let Outcome::Done(i, r) = self.with_setup(BTreeMap::new(), say, |s| s.adopt(Kind::Andere, &dir))? else { bail!("Übernehmen fehlgeschlagen") };
            self.done_setup(&i, &r, say)?;
            Ok(Value::Null)
        })
    }

    /// Aktualisiert alle Launcher, zum Beispiel nach einer Auswahl oder zum Reparieren.
    fn all(&self, title: &str, repair: bool, choices: &BTreeMap<String, bool>) -> Result<Value> {
        let installs = self.dirs.registry()?.installs;
        if installs.is_empty() {
            bail!("Psychose ist noch in keinem Launcher eingerichtet");
        }
        let fixed = self.job(title, |say| {
            let mut fixed = 0;
            for i in &installs {
                let q = Quelle::read(&i.dir)?;
                let r = updater(&self.dirs, &i.dir, &q.keys).update(&q.from.parse()?, choices, repair, say).with_context(|| i.launcher.name())?;
                let lines = history::lines(&r);
                let real = r.added.len() + r.replaced.len() + r.removed.len();
                fixed += real;
                if real > 0 {
                    self.log(i.launcher.name(), title, lines, false);
                }
                self.solved(&i.dir);
                self.loader(i, &r, say)?;
            }
            Ok(fixed)
        })?;
        Ok(json!({"changed": fixed}))
    }

    fn rollback(&self) -> Result<Value> {
        let installs = self.dirs.registry()?.installs;
        let version = self.job("Vorherige Version wird wiederhergestellt", |say| {
            let mut v = None;
            for i in &installs {
                let u = updater(&self.dirs, &i.dir, &[]);
                if u.previous().is_none() {
                    continue;
                }
                let now = u.rollback(say).with_context(|| i.launcher.name())?;
                self.log(i.launcher.name(), &format!("Zurück auf Version {now}"), vec!["Diese Version bleibt, bis eine neuere erscheint. Deine geänderten Configs sind geblieben.".into()], false);
                if let Some(s) = u.state()? {
                    self.loader(i, &Report { versions: s.versions, ..Default::default() }, say)?;
                }
                v = Some(now);
            }
            v.context("Es gibt keine vorherige Version")
        })?;
        Ok(json!({"version": version}))
    }

    fn relocate(&self, v: Value) -> Result<Value> {
        #[derive(Deserialize)]
        struct A {
            from: String,
            to: String,
            what: What,
            keep: bool,
        }
        let a: A = args(v)?;
        let reg = self.dirs.registry()?;
        let old = reg.installs.iter().find(|i| install_id(i) == a.from).context("Launcher nicht gefunden")?;
        let m = Move { from: old.dir.clone(), what: a.what, keep: a.keep };
        let choices = updater(&self.dirs, &old.dir, &[]).choices()?;
        let known = reg.installs.iter().find(|i| install_id(i) == a.to).cloned();
        let target = self.dirs.detect().into_iter().find(|l| id_of(l.kind, &l.data) == a.to);
        self.job("Umzug", |say| {
            let new = match (known, target) {
                (Some(i), _) => i,
                (_, Some(l)) => match self.with_setup(choices, say, |s| s.run(&l, Duration::ZERO))? {
                    Outcome::Done(i, r) => {
                        self.done_setup(&i, &r, say)?;
                        i
                    }
                    Outcome::Import(f) => {
                        let mut reg = self.dirs.registry()?;
                        reg.pending.iter_mut().filter(|p| p.launcher == l.kind).for_each(|p| p.then = Some(m.clone()));
                        self.dirs.save(&reg)?;
                        self.log(l.kind.name(), "Umzug wartet auf den Import", vec![f.display().to_string()], false);
                        return Ok(json!({"import": [{"kind": l.kind, "name": l.kind.name(), "file": f}]}));
                    }
                },
                _ => bail!("Launcher nicht gefunden"),
            };
            let skipped = self.finish(&m, &new, say)?;
            Ok(json!({"skipped": skipped}))
        })
    }

    fn finish(&self, m: &Move, new: &Install, say: &(dyn Fn(Step) + Sync)) -> Result<Vec<String>> {
        let moved = finish_move(&self.dirs, m, new, say)?;
        let mut lines = vec![format!("{} Dateien kopiert und geprüft", moved.copied), format!("Alte Instanz {}: {}", if m.keep { "wird weiter aktualisiert" } else { "bleibt als Sicherung" }, m.from.display())];
        lines.extend(moved.skipped.iter().map(|s| format!("Gibt es dort schon, nicht überschrieben: {s}")));
        self.log(new.launcher.name(), "Umzug abgeschlossen", lines, false);
        Ok(moved.skipped)
    }

    fn drop_install(&self, id: &str) -> Result<Value> {
        let mut reg = self.dirs.registry()?;
        let n = reg.installs.iter().position(|i| install_id(i) == id).context("Launcher nicht gefunden")?;
        let i = reg.installs.remove(n);
        if let Ok(q) = Quelle::read(&i.dir) {
            rest(&i.dir, q)?;
        }
        self.dirs.save(&reg)?;
        self.log(i.launcher.name(), "Wird nicht mehr aktualisiert", vec![format!("Die Dateien liegen weiter in {}", i.dir.display())], false);
        Ok(Value::Null)
    }

    /// Vor dem Start aktualisieren. Klappt das nicht, startet die installierte Version.
    fn play(&self, id: Option<&str>) -> Result<Value> {
        let list = self.dirs.registry()?.installs;
        let i = list.iter().find(|i| Some(install_id(i).as_str()) == id).or(list.first()).context("Psychose ist noch in keinem Launcher eingerichtet")?;
        if i.launcher == Kind::Andere {
            bail!("Dieser Ordner gehört zu keinem bekannten Launcher. Bitte starte das Spiel dort selbst.");
        }
        if !game_running(&i.dir) {
            self.refresh_pack();
        }
        play::open(i.launcher, Some(i))?;
        Ok(json!({"direct": i.launcher.how() == How::Instance, "name": i.launcher.name()}))
    }

    /// Status des Minecraft-Servers, `null` ohne eingetragenen Server
    fn game_server(&self) -> Result<Value> {
        let Some(g) = self.pack().map(|p| p.game).filter(|g| !g.is_empty()) else { return Ok(Value::Null) };
        let status = status::ask(&g.address, Duration::from_secs(4));
        Ok(json!({"name": g.name, "address": g.address, "restarts": g.restarts, "zone": g.zone, "status": status.as_ref().ok(), "why": status.as_ref().err().map(|e| format!("{e:#}"))}))
    }

    /// Alle Mods: aus dem Pack und eigene des Spielers
    fn mods(&self) -> Result<Value> {
        let dir = self.first().ok().map(|i| i.dir);
        let u = dir.as_ref().map(|d| updater(&self.dirs, d, &[]));
        let choices = u.as_ref().and_then(|u| u.choices().ok()).unwrap_or_default();
        let size = |p: &str| dir.as_ref().and_then(|d| fs::metadata(d.join(p)).ok()).map(|m| m.len());
        let mut out: Vec<Value> = Vec::new();
        let pack = self.pack().unwrap_or_default();
        for m in &pack.mods {
            let on = !m.optional || choices.get(&m.name.to_lowercase()).copied().unwrap_or(m.default);
            out.push(json!({"name": m.name, "version": m.version, "category": m.category, "side": m.side, "optional": m.optional, "own": false, "known": m.known, "on": on, "size": size(&m.path), "path": m.path}));
        }
        if let (Some(d), Some(u)) = (&dir, &u) {
            for e in fs::read_dir(d.join("mods")).into_iter().flatten().flatten() {
                let path = format!("mods/{}", e.file_name().to_string_lossy());
                let on = path.ends_with(".jar");
                if !(on || path.ends_with(".jar.disabled")) || u.owns(&path) || path == HELPER_FILE || !e.path().is_file() {
                    continue;
                }
                let one = |f: &str| mod_field(&e.path(), f).into_iter().next().filter(|v| !v.contains("${"));
                let stem = path[5..].trim_end_matches(".disabled").trim_end_matches(".jar").to_string();
                out.push(json!({"name": one("displayName").unwrap_or(stem), "version": one("version"), "category": "Eigene", "side": "client", "optional": false, "own": true, "on": on, "size": size(&path), "path": path}));
            }
        }
        Ok(json!(out))
    }

    fn own_toggle(&self, path: &str, on: bool) -> Result<Value> {
        self.toggle_in(&self.first()?, path, on)
    }

    fn toggle_in(&self, i: &Install, path: &str, on: bool) -> Result<Value> {
        safe_rel(path)?;
        let ok = path.strip_prefix("mods/").is_some_and(|n| !n.contains('/'));
        if !ok || path == HELPER_FILE || updater(&self.dirs, &i.dir, &[]).owns(path) {
            bail!("Diese Mod gehört zum Pack");
        }
        if game_running(&i.dir) {
            bail!("Minecraft läuft noch. Bitte beende es zuerst.");
        }
        let base = path.trim_end_matches(".disabled");
        let (a, b) = if on { (format!("{base}.disabled"), base.to_string()) } else { (base.to_string(), format!("{base}.disabled")) };
        if i.dir.join(&b).exists() {
            bail!("{b} gibt es schon");
        }
        fs::rename(i.dir.join(&a), i.dir.join(&b)).with_context(|| format!("{a} umbenennen"))?;
        self.log(i.launcher.name(), if on { "Eigene Mod eingeschaltet" } else { "Eigene Mod ausgeschaltet" }, vec![b], false);
        Ok(Value::Null)
    }

    pub(crate) fn add_mods(&self, files: &[PathBuf], dir: &Path) -> Result<Value> {
        let (mut added, mut hashes) = (Vec::new(), Vec::new());
        for f in files {
            let name = f.file_name().and_then(|n| n.to_str()).context("Ungültiger Dateiname")?;
            if !name.to_lowercase().ends_with(".jar") || !f.is_file() {
                bail!("{name} ist keine JAR-Datei");
            }
            pruefen::jar(fs::File::open(f)?, name)?;
            let to = dir.join("mods").join(name);
            if to.exists() {
                bail!("{name} gibt es dort schon");
            }
            let data = fs::read(f)?;
            hashes.push(digest("sha512", &data[..])?);
            write_atomic(&to, &data)?;
            added.push(name.to_string());
        }
        self.log("", "Eigene Mod hinzugefügt", added.iter().map(|a| format!("{a} nach {}", dir.join("mods").display())).collect(), false);
        // An Modrinth geht nur die Prüfsumme, nie die Datei
        let warning = match crate::publish::lookup(&self.modrinth, &hashes) {
            Ok(known) => {
                let new: Vec<&str> = added.iter().zip(&hashes).filter(|(_, h)| !known.contains_key(*h)).map(|(a, _)| a.as_str()).collect();
                (!new.is_empty()).then(|| format!("Nicht bei Modrinth veröffentlicht: {}. Mods sind Programme. Behalte sie nur, wenn du der Quelle vertraust.", new.join(", ")))
            }
            Err(_) => Some("Modrinth ist nicht erreichbar, die Herkunft wurde nicht geprüft.".into()),
        };
        Ok(json!({"added": added, "warning": warning}))
    }

    /// Fertige Einladung für Spieler
    pub(crate) fn invite(from: &str, keys: &BTreeSet<String>) -> String {
        format!("{from}#{}", keys.iter().cloned().collect::<Vec<_>>().join(","))
    }

    /// Alles Nötige beim Programmstart
    pub fn start(&self) {
        if fs::read_to_string(self.tried()).is_ok_and(|t| !appupdate::newer(&t, &self.version)) {
            let _ = fs::remove_file(self.tried());
            self.log("", &format!("App auf Version {} aktualisiert", self.version), vec![], false);
        }
        if self.dirs.registry().is_ok_and(|r| !r.installs.is_empty())
            && let Err(e) = install_exe(&self.dirs, &self.cli)
        {
            self.log("", "Updater ließ sich nicht erneuern", vec![format!("{e:#}")], true);
        }
    }
}
