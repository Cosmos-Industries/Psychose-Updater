use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};
use psychose::{appupdate, gameserver, problem, publish, history, launchers::*, location::Location, pack::Side, publish::*, releases, serve::Host, setup::*, sign, step::Step, transfer::What, update::{Report, Updater}, vorgabe};
use std::{collections::BTreeMap, io::{IsTerminal, Write}, path::{Path, PathBuf}, sync::Mutex, time::{Duration, SystemTime, UNIX_EPOCH}};

/// Psychose Updater
#[derive(Parser)]
#[command(version, arg_required_else_help = true)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Args)]
struct Source {
    /// Einladung vom Admin, enthält alles Nötige
    #[arg(long, env = "PSYCHOSE_EINLADUNG", default_value = "")]
    einladung: String,
    /// Speicherort: release:besitzer/repo, github:besitzer/repo oder https://pack.example.de
    #[arg(long, env = "PSYCHOSE_FROM", default_value = "")]
    from: String,
    /// Öffentlicher Schlüssel eines Admins, mehrere mit Komma
    #[arg(long = "key", env = "PSYCHOSE_KEYS", value_delimiter = ',', default_value = "")]
    keys: Vec<String>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Installierte Launcher anzeigen
    Launchers,
    /// Psychose in einem Launcher einrichten
    Setup {
        #[command(flatten)]
        source: Source,
        #[arg(long, value_enum)]
        launcher: Option<Kind>,
        /// Vorhandenen Spielordner übernehmen, Einstellungen und Tasten bleiben
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Datenordner des Launchers, falls er nicht gefunden wird
        #[arg(long)]
        data: Option<PathBuf>,
        /// So viele Minuten auf den Import im Launcher warten
        #[arg(long, default_value_t = 10)]
        wait: u64,
        /// Optionale Mod einschalten
        #[arg(long)]
        with: Vec<String>,
    },
    /// In einen anderen Launcher umziehen. Die alte Instanz bleibt liegen.
    Move {
        #[arg(long, value_enum)]
        from: Kind,
        #[arg(long, value_enum)]
        to: Kind,
        #[arg(long)]
        no_worlds: bool,
        #[arg(long)]
        no_settings: bool,
        #[arg(long)]
        no_mods: bool,
        #[arg(long)]
        no_screenshots: bool,
        /// Alte Instanz weiter aktualisieren
        #[arg(long)]
        keep: bool,
        #[arg(long, default_value_t = 10)]
        wait: u64,
    },
    /// Psychose in einem Launcher nicht mehr aktualisieren. Es wird nichts gelöscht.
    Drop {
        #[arg(long, value_enum)]
        launcher: Kind,
    },
    /// Wird vom Launcher vor dem Spielstart aufgerufen
    #[command(hide = true)]
    BeforeStart {
        #[arg(long, env = "INST_MC_DIR")]
        dir: PathBuf,
        /// Aufruf aus dem startenden Spiel, mit der laufenden NeoForge-Version
        #[arg(long)]
        in_game: Option<String>,
        /// Erst warten, bis dieses Programm beendet ist
        #[arg(long)]
        after: Option<u32>,
    },
    /// Alle eingerichteten Launcher aktualisieren, mit --dir nur einen Ordner
    Update {
        #[command(flatten)]
        source: Source,
        /// Spielordner der Instanz oder Ordner des Servers
        #[arg(long)]
        dir: Option<PathBuf>,
        #[arg(long, value_enum, default_value = "client")]
        side: Side,
        /// Optionale Mod einschalten
        #[arg(long)]
        with: Vec<String>,
        /// Optionale Mod ausschalten
        #[arg(long)]
        without: Vec<String>,
        /// Alle Dateien prüfen und beschädigte ersetzen
        #[arg(long)]
        repair: bool,
        /// Dieses Programm auf dem Server nicht selbst erneuern
        #[arg(long)]
        no_self_update: bool,
    },
    /// Zurück zur vorherigen Version
    Rollback {
        #[arg(long)]
        dir: PathBuf,
    },
    /// Changelog anzeigen
    Changelog {
        #[command(flatten)]
        source: Source,
    },
    /// Admin: Schlüssel erzeugen
    Keygen {
        #[arg(long, default_value = "admin.key.json")]
        file: PathBuf,
    },
    /// Admin: Instanz vergleichen und veröffentlichen
    #[command(group(clap::ArgGroup::new("eingabe").required(true).args(["source", "mrpack"])))]
    Publish {
        /// Spielordner mit dem fertigen Modpack
        #[arg(long)]
        source: Option<PathBuf>,
        /// Statt des Spielordners eine fertige .mrpack-Datei aus Prism oder Modrinth
        #[arg(long)]
        mrpack: Option<PathBuf>,
        /// Speicherort, von dem die Spieler laden
        #[arg(long)]
        to: Location,
        /// Statt hochzuladen in diesen Ordner schreiben (vorhandener Webserver, SFTP)
        #[arg(long)]
        folder: Option<PathBuf>,
        #[arg(long, default_value = "pack-regeln.toml")]
        rules: PathBuf,
        #[arg(long, default_value = "admin.key.json")]
        key: PathBuf,
        /// Bei --mrpack sonst die Version aus der Datei
        #[arg(long, required_unless_present = "mrpack")]
        version: Option<String>,
        /// Text für den Changelog
        #[arg(long, default_value = "")]
        notes: String,
        /// Nur zeigen, was passieren würde
        #[arg(long)]
        dry_run: bool,
        /// Ohne Rückfrage veröffentlichen
        #[arg(long)]
        yes: bool,
    },
    /// Admin: neueste App und Server-Programm aus GitHub auf den eigenen Speicherort kopieren
    Mirror {
        /// Speicherort, von dem die Spieler laden
        #[arg(long)]
        to: Location,
        /// Statt hochzuladen in diesen Ordner schreiben
        #[arg(long)]
        folder: Option<PathBuf>,
        /// Nur nötig, wenn dort mehrere Admins eingetragen sind
        #[arg(long, default_value = "pack-regeln.toml")]
        rules: PathBuf,
        #[arg(long, default_value = "admin.key.json")]
        key: PathBuf,
    },
    /// Eigener Webserver für das Pack
    Serve {
        #[arg(long)]
        dir: PathBuf,
        #[arg(long, default_value = "127.0.0.1:8787")]
        listen: String,
        #[arg(long = "key", env = "PSYCHOSE_KEYS", value_delimiter = ',', required = true)]
        keys: Vec<String>,
    },
}

impl Source {
    fn quelle(&self) -> Result<Quelle> {
        if !self.einladung.trim().is_empty() {
            return vorgabe::open(&vorgabe::text(), &self.einladung);
        }
        let keys: Vec<String> = self.keys.iter().filter(|k| !k.trim().is_empty()).cloned().collect();
        if self.from.is_empty() || keys.is_empty() {
            bail!("Die Einladung fehlt (--einladung)");
        }
        Ok(Quelle { from: self.from.clone(), keys, paused: false })
    }

    fn open(&self) -> Result<(Location, Vec<String>)> {
        let q = self.quelle()?;
        Ok((q.from.parse()?, q.keys))
    }

    /// Ohne Angaben gilt, was im Spielordner eingetragen ist.
    fn of(&self, dir: &Path) -> Result<(Location, Vec<String>)> {
        match Quelle::read(dir) {
            Ok(q) if self.from.is_empty() && self.einladung.trim().is_empty() => Ok((q.from.parse()?, q.keys)),
            _ => self.open(),
        }
    }
}

fn code(prompt: &str) -> Result<String> {
    match std::env::var("PSYCHOSE_CODE") {
        Ok(c) => Ok(c),
        Err(_) => rpassword::prompt_password(prompt).context("Code lesen"),
    }
}

fn main() {
    if let Err(e) = run(Cli::parse()) {
        eprintln!("Fehler: {e:#}");
        std::process::exit(1);
    }
}

/// Zeigt, was gerade passiert: im Terminal in einer Zeile, sonst (Log des Launchers) als Liste.
fn show(s: Step) {
    static LAST: Mutex<usize> = Mutex::new(0);
    let mut last = LAST.lock().unwrap();
    let text = s.to_string();
    if !std::io::stderr().is_terminal() {
        println!("{text}");
        return;
    }
    let text: String = text.chars().take(110).collect();
    let len = text.chars().count();
    eprint!("\r{text}{}", " ".repeat(last.saturating_sub(len)));
    *last = len;
    if s.total == 0 || s.done == s.total {
        eprintln!();
        *last = 0;
    }
}

/// Erneuert auf dem Server zuerst dieses Programm und macht dann mit der neuen Version weiter. Klappt das nicht, läuft die alte.
fn renew(own: Option<(Location, Vec<String>)>) -> Result<()> {
    const DONE: &str = "PSYCHOSE_ERNEUERT";
    if std::env::var_os(DONE).is_some() {
        return Ok(());
    }
    let exe = std::env::current_exe()?;
    match appupdate::server(&appupdate::project(), &exe, env!("CARGO_PKG_VERSION"), own.as_ref().map(|o| (&o.0, &o.1[..]))) {
        Ok(None) => return Ok(()),
        Ok(Some(v)) => println!("Programm auf Version {v} aktualisiert"),
        Err(e) => {
            eprintln!("Neue Version des Programms nicht installiert: {e:#}");
            return Ok(());
        }
    }
    let status = std::process::Command::new(&exe).args(std::env::args_os().skip(1)).env(DONE, "1").status().context("Neue Version starten")?;
    std::process::exit(status.code().unwrap_or(1));
}

fn report(r: &Report) {
    if r.current || r.skipped {
        println!("Version {} ist installiert{}", r.version, if r.skipped { ", die neuere wurde zurückgerollt und bleibt aus" } else { " und aktuell" });
        return;
    }
    println!("Version {} ist installiert", r.version);
    history::lines(r).iter().for_each(|l| println!("{l}"));
    if let Some(v) = r.versions.get("neoforge") {
        println!("Braucht NeoForge {v}");
    }
}

/// NeoForge-Version im Launcher nachziehen, wenn die Instanz bekannt ist
fn after(dirs: &Dirs, dir: &Path, r: &Report) -> Result<Option<String>> {
    let dir = dir.canonicalize()?;
    let reg = dirs.registry()?;
    let known = reg.installs.iter().find(|i| i.dir.canonicalize().is_ok_and(|d| d == dir));
    let name = known.map_or("Eigener Ordner", |i| i.launcher.name());
    history::add_report(dirs, name, r)?;
    let hint = known.map(|i| ensure_loader(i, &r.versions, NEOFORGE, dirs, &show)).transpose()?.flatten();
    if let Some(h) = &hint {
        println!("Hinweis: {h}");
        history::add(dirs, name, "Hinweis", vec![h.clone()], false)?;
    }
    Ok(hint)
}

/// Wartet höchstens fünf Minuten auf das Ende eines Programms.
fn wait_for(pid: u32) {
    let (pid, mut s) = (sysinfo::Pid::from_u32(pid), sysinfo::System::new());
    for _ in 0..600 {
        s.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[pid]), true);
        if s.process(pid).is_none() {
            return;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

fn choose(dirs: &Dirs, kind: Option<Kind>, data: Option<PathBuf>) -> Result<Launcher> {
    if let Some(d) = data {
        let k = kind.context("Zu --data gehört auch --launcher")?;
        return Launcher::at(k, &d, false).with_context(|| format!("In {} liegt kein {}", d.display(), k.name()));
    }
    let mut found = dirs.detect();
    found.retain(|l| kind.is_none_or(|k| k == l.kind));
    match found.len() {
        1 => Ok(found.remove(0)),
        0 => bail!("{} nicht gefunden. Mit --data den Ordner des Launchers oder mit --dir einen Spielordner angeben.", kind.map_or("Launcher", |k| k.name())),
        _ if kind.is_some() => Ok(found.remove(0)),
        _ => bail!("Mehrere Launcher gefunden: {}. Bitte mit --launcher auswählen.", found.iter().map(|l| l.kind.name()).collect::<Vec<_>>().join(", ")),
    }
}

fn finish(dirs: &Dirs, o: Outcome) -> Result<()> {
    match o {
        Outcome::Done(i, r) => {
            report(&r);
            history::add_report(dirs, i.launcher.name(), &r)?;
            println!("Eingerichtet im {}: {}", i.launcher.name(), i.dir.display());
        }
        Outcome::Import(f) => println!("Importiere diese Datei im Launcher und starte die Einrichtung danach noch einmal:\n{}", f.display()),
    }
    Ok(())
}

fn run(cli: Cli) -> Result<()> {
    let dirs = &Dirs::system()?;
    problem::catch_panics(dirs, "psychose");
    match cli.cmd {
        Cmd::Launchers => {
            let (found, reg) = (dirs.detect(), dirs.registry()?);
            if found.is_empty() {
                println!("Kein Launcher gefunden");
            }
            for l in found {
                let here = reg.installs.iter().any(|i| i.data == l.data);
                println!("{:<24}{}{}", l.kind.name(), l.data.display(), if here { "  (eingerichtet)" } else { "" });
            }
            for i in reg.installs.iter().filter(|i| i.data.as_os_str().is_empty()) {
                println!("{:<24}{}  (eingerichtet)", i.launcher.name(), i.dir.display());
            }
        }
        Cmd::Setup { source, launcher, dir, data, wait, with } => {
            let quelle = source.quelle()?;
            let s = Setup { dirs, quelle: Quelle { paused: false, ..quelle }, choices: with.into_iter().map(|m| (m, true)).collect(), progress: &show, neoforge: NEOFORGE, exe: install_self(dirs)? };
            let out = match dir {
                Some(d) => s.adopt(launcher.unwrap_or(Kind::Andere), &d)?,
                None => s.run(&choose(dirs, launcher, data)?, Duration::from_secs(wait * 60))?,
            };
            finish(dirs, out)?;
        }
        Cmd::Move { from, to, no_worlds, no_settings, no_mods, no_screenshots, keep, wait } => {
            let reg = dirs.registry()?;
            let old = reg.installs.iter().find(|i| i.launcher == from).with_context(|| format!("Im {} ist Psychose nicht eingerichtet", from.name()))?.clone();
            let quelle = Quelle::read(&old.dir)?;
            let a = updater(dirs, &old.dir, &quelle.keys);
            let s = Setup { dirs, quelle: Quelle { paused: false, ..quelle }, choices: a.choices()?, progress: &show, neoforge: NEOFORGE, exe: install_self(dirs)? };
            let new = match s.run(&choose(dirs, Some(to), None)?, Duration::from_secs(wait * 60))? {
                Outcome::Done(i, _) => i,
                out => {
                    finish(dirs, out)?;
                    println!("Danach den Umzug noch einmal starten.");
                    return Ok(());
                }
            };
            let what = What { worlds: !no_worlds, settings: !no_settings, mods: !no_mods, screenshots: !no_screenshots };
            let m = finish_move(dirs, &Move { from: old.dir.clone(), what, keep }, &new, &show)?;
            m.skipped.iter().for_each(|x| println!("Gibt es dort schon, nicht überschrieben: {x}"));
            history::add(dirs, to.name(), format!("Umgezogen von {}", from.name()), vec![format!("{} Dateien kopiert, die alte Instanz bleibt liegen", m.copied)], false)?;
            println!("Umgezogen nach {}. Die alte Instanz liegt noch in {}", to.name(), old.dir.display());
        }
        Cmd::Drop { launcher } => {
            let mut reg = dirs.registry()?;
            let i = reg.installs.iter().position(|i| i.launcher == launcher).with_context(|| format!("Im {} ist Psychose nicht eingerichtet", launcher.name()))?;
            let i = reg.installs.remove(i);
            if i.dir.is_dir() {
                rest(&i.dir, Quelle::read(&i.dir)?)?;
            }
            dirs.save(&reg)?;
            println!("{} bekommt keine Updates mehr. Die Dateien liegen weiter in {}", launcher.name(), i.dir.display());
        }
        Cmd::BeforeStart { dir, in_game, after: wait } => {
            if let Some(pid) = wait {
                wait_for(pid);
            }
            // Ein Fehler beim Update darf das Spielen mit der alten Version nicht verhindern
            let q = Quelle::read(&dir)?;
            if q.paused {
                return Ok(());
            }
            let u = updater(dirs, &dir, &q.keys);
            // Im startenden Spiel ist das alte Log schon weg, das erledigt dann die App
            if in_game.is_none()
                && let Some((log, text)) = problem::crash(&dir)
                && let Some(i) = dirs.registry()?.installs.into_iter().find(|i| i.dir == dir)
            {
                let p = problem::explain_crash(&i, &u, log, &text);
                println!("Beim letzten Mal: {}. {} {}", p.title, p.cause, p.help);
                problem::add(dirs, p)?;
            }
            // Merkt sich einen Versuch nach dem Beenden, damit Minecraft nicht endlos wieder zugeht
            let retry = dir.join(".psychose/nach-dem-beenden");
            let from: Location = q.from.parse()?;
            let res = Ok(&from).and_then(|l| u.update(l, &BTreeMap::new(), false, &show));
            // Hinweis, wenn wichtige Mods nicht zum Server passen. Das Spiel startet trotzdem.
            let note = || -> Result<Option<String>> {
                let Some(st) = u.state()? else { return Ok(None) };
                let latest = from.latest(&q.keys).ok();
                let m = gameserver::want(&from, &st.reports, &st.listed, st.sequence, latest.as_ref(), &dirs.cache()).and_then(|w| gameserver::mismatch(&st, &w));
                m.iter().for_each(|m| println!("Hinweis: {m}"));
                Ok(m)
            };
            match res {
                Ok(r) => {
                    let _ = std::fs::remove_file(&retry);
                    problem::solved(dirs, &dir);
                    let hint = after(dirs, &dir, &r)?;
                    if let Some(neo) = &in_game
                        && u.needs_restart(&r, neo)
                    {
                        // Die letzte Zeile zeigt die Starthilfe dem Spieler
                        println!("Version {} ist installiert. {}", r.version, hint.unwrap_or("Bitte starte Minecraft noch einmal.".into()));
                        std::process::exit(3);
                    }
                    if note()?.is_some() && in_game.is_some() {
                        std::process::exit(4);
                    }
                }
                Err(e) if in_game.is_some() && problem::in_use(&e) && !retry.exists() => {
                    println!("Technische Meldung: {e:#}");
                    std::fs::write(&retry, "")?;
                    println!("Minecraft hält schon eine Datei offen, die das Update ersetzt. Minecraft schließt sich jetzt und das Update läuft weiter. Starte in etwa einer Minute noch einmal.");
                    std::process::exit(5);
                }
                Err(e) if u.state()?.is_some() => {
                    let p = problem::explain(&e, || psychose::http::exists(publish::MODRINTH).is_ok());
                    println!("Technische Meldung: {e:#}");
                    println!("Kein Update möglich, es startet die installierte Version. {} {}", p.cause, p.help);
                    let known = dirs.registry()?.installs.into_iter().find(|i| i.dir == dir);
                    let harmless = p.harmless;
                    let new = problem::add(dirs, problem::Problem { dir, launcher: known.map_or("Eigener Ordner", |i| i.launcher.name()).into(), ..p })?;
                    note()?;
                    if in_game.is_some() && !harmless && new {
                        std::process::exit(4); // die Starthilfe zeigt die letzte Zeile, dann geht es weiter
                    }
                }
                Err(e) => return Err(e),
            }
        }
        Cmd::Update { source, dir, side, with, without, repair, no_self_update } => {
            if side == Side::Server && !no_self_update {
                // Fehlt die Quelle noch, kommt das Programm trotzdem aus GitHub, die Meldung folgt danach
                renew(dir.as_deref().map_or_else(|| source.open(), |d| source.of(d)).ok())?;
            }
            let choices: BTreeMap<String, bool> = with.into_iter().map(|m| (m, true)).chain(without.into_iter().map(|m| (m, false))).collect();
            let Some(dir) = dir else {
                let list = dirs.registry()?.installs;
                if list.is_empty() {
                    bail!("Noch nichts eingerichtet. Bitte erst „psychose setup“ ausführen oder --dir angeben.");
                }
                let mut failed = 0;
                for i in &list {
                    println!("{}", i.launcher.name());
                    let one = || -> Result<()> {
                        let q = Quelle::read(&i.dir)?;
                        let r = updater(dirs, &i.dir, &q.keys).update(&q.from.parse()?, &choices, repair, &show)?;
                        report(&r);
                        after(dirs, &i.dir, &r).map(drop)
                    };
                    if let Err(e) = one() {
                        failed += 1;
                        eprintln!("Fehler: {e:#}");
                    }
                }
                if failed > 0 {
                    bail!("{failed} von {} Launchern nicht aktualisiert, dort bleibt die alte Version", list.len());
                }
                return Ok(());
            };
            let (from, keys) = source.of(&dir)?;
            let u = Updater { dir, cache: dirs.cache(), side, keys };
            report(&u.update(&from, &choices, repair, &show)?);
            if let Side::Server = side
                && let Some(st) = u.state()?
            {
                let base = gameserver::base(&from, &st.reports);
                let run = gameserver::Running { version: st.version, sequence: st.sequence, mods: st.shared };
                // Der Minecraft-Server startet auch dann, wenn hier etwas nicht klappt
                if let Err(e) = gameserver::mailbox(&u.dir, &u.keys, &run) {
                    eprintln!("Feedback kommt auf dem Server nicht an: {e:#}");
                }
                // Nur mit eigenem Webserver (psychose serve). Ein GitHub-Token gehört nicht auf den eigenen Server.
                if let Some(base) = base
                    && let Some(t) = std::env::var("PSYCHOSE_TOKEN").ok().filter(|t| !t.starts_with("gh") && !t.starts_with("github_"))
                    && let Err(e) = gameserver::announce(&base, &t, &run)
                {
                    eprintln!("Version nicht gemeldet: {e:#}");
                }
            }
        }
        Cmd::Rollback { dir } => {
            let u = Updater { dir, cache: PathBuf::new(), side: Side::Client, keys: vec![] };
            println!("Zurück auf Version {}", u.rollback(&show)?);
        }
        Cmd::Changelog { source } => {
            let (from, keys) = source.open()?;
            for e in from.release(&from.latest(&keys)?, &dirs.cache())?.meta.changelog {
                println!("Version {}", e.version);
                if !e.notes.is_empty() {
                    println!("{}", e.notes);
                }
                e.changes.iter().for_each(|c| println!("  {c}"));
                println!();
            }
        }
        Cmd::Keygen { file } => {
            let c = code("Neuer Admin-Code (mindestens 8 Zeichen): ")?;
            if std::env::var("PSYCHOSE_CODE").is_err() && c != rpassword::prompt_password("Noch einmal: ")? {
                bail!("Die Codes sind verschieden");
            }
            println!("Öffentlicher Schlüssel für die Spieler-App:\n{}", sign::generate(&file, &c)?);
            println!("{} bleibt geheim. Lege eine Sicherung an.", file.display());
        }
        Cmd::Publish { source, mrpack, to, folder, rules, key, version, notes, dry_run, yes } => {
            // Für eine .mrpack-Datei sind die Regeln nur wegen weiterer Admins interessant
            let rules: Option<Rules> = if mrpack.is_none() || rules.exists() {
                let raw = std::fs::read_to_string(&rules).with_context(|| format!("{} lesen", rules.display()))?;
                Some(toml::from_str(&raw).with_context(|| format!("{} ist ungültig", rules.display()))?)
            } else {
                None
            };
            let key = sign::unlock(&key, &code("Admin-Code: ")?)?;
            let mut target = Target::new(&to, folder, std::env::var("PSYCHOSE_TOKEN").ok())?;
            target.connect()?;
            let time = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
            let p = if let Some(file) = &mrpack {
                let version = match version {
                    Some(v) => v,
                    None => releases::version_id(file)?,
                };
                let rules = rules.unwrap_or_default();
                plan_pack(&PackDraft { file, admins: &rules.admins, reports: &rules.reports, public: &to, version: version.trim(), notes: &notes, modrinth: MODRINTH, time, progress: &show }, &target, &key)?
            } else {
                let (source, rules, version) = (source.context("--source fehlt")?, rules.context("Regeln fehlen")?, version.context("--version fehlt")?);
                plan(&Draft { source: &source, rules: &rules, public: &to, version: &version, notes: &notes, modrinth: MODRINTH, time, progress: &show }, &target, &key)?
            };
            let version = p.latest.version.clone();
            p.changes.iter().for_each(|c| println!("{c}"));
            p.warnings.iter().for_each(|w| println!("Achtung: {w}"));
            let mb = p.files.iter().map(|f| f.1.len()).sum::<usize>() as f64 / 1048576.0;
            println!("{} Dateien, {mb:.1} MB. Alles davon ist öffentlich lesbar.", p.files.len());
            if dry_run {
                return Ok(());
            }
            if !yes {
                print!("Version {version} veröffentlichen? [j/N] ");
                std::io::stdout().flush()?;
                let mut a = String::new();
                std::io::stdin().read_line(&mut a)?;
                if !matches!(a.trim().to_lowercase().as_str(), "j" | "ja") {
                    bail!("Abgebrochen, es wurde nichts veröffentlicht");
                }
            }
            target.upload(&p.files, ("latest.json", &sign::seal(&p.latest, &key)?), &format!("Version {version}"), &show)?;
            println!("Version {version} ist veröffentlicht");
        }
        Cmd::Mirror { to, folder, rules, key } => {
            // Vielleicht hat ein anderer Admin die Version unterschrieben, die schon dort liegt
            let admins = match std::fs::read_to_string(&rules) {
                Ok(raw) => toml::from_str::<Rules>(&raw).with_context(|| format!("{} ist ungültig", rules.display()))?.admins,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![],
                Err(e) => return Err(e).with_context(|| format!("{} lesen", rules.display())),
            };
            let key = sign::unlock(&key, &code("Admin-Code: ")?)?;
            let mut target = Target::new(&to, folder, std::env::var("PSYCHOSE_TOKEN").ok())?;
            target.connect()?;
            let time = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
            let (app, server) = appupdate::mirror(&appupdate::project(), &target, &admins, &key, time, &show)?;
            for (name, v) in [("App", app), ("Server-Programm", server)] {
                match v {
                    Some(v) => println!("{name} {v} kopiert"),
                    None => println!("{name}: nichts Neueres zum Kopieren"),
                }
            }
        }
        Cmd::Serve { dir, listen, keys } => {
            let h = Host::bind(&listen, dir, std::env::var("PSYCHOSE_TOKEN").context("PSYCHOSE_TOKEN fehlt")?, keys)?;
            println!("Läuft auf http://{listen}");
            h.run();
        }
    }
    Ok(())
}
