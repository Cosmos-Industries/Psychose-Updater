use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};
use psychose::{location::Location, pack::Side, publish::*, serve::Host, sign, update::Updater};
use std::{collections::BTreeMap, io::{IsTerminal, Write}, path::PathBuf, time::{SystemTime, UNIX_EPOCH}};

/// Psychose Updater
#[derive(Parser)]
#[command(version, arg_required_else_help = true)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Args)]
struct Source {
    /// Speicherort: github:besitzer/repo oder https://pack.example.de
    #[arg(long, env = "PSYCHOSE_FROM", default_value = option_env!("PSYCHOSE_DEFAULT_FROM").unwrap_or(""))]
    from: String,
    /// Öffentlicher Schlüssel eines Admins, mehrere mit Komma
    #[arg(long = "key", env = "PSYCHOSE_KEYS", value_delimiter = ',', default_value = option_env!("PSYCHOSE_DEFAULT_KEYS").unwrap_or(""))]
    keys: Vec<String>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Pack in einem Spielordner installieren oder aktualisieren
    Update {
        #[command(flatten)]
        source: Source,
        /// Spielordner der Instanz oder Ordner des Servers
        #[arg(long)]
        dir: PathBuf,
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
    Publish {
        /// Spielordner mit dem fertigen Modpack
        #[arg(long)]
        source: PathBuf,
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
        #[arg(long)]
        version: String,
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
    fn open(self) -> Result<(Location, Vec<String>)> {
        let keys: Vec<String> = self.keys.into_iter().filter(|k| !k.trim().is_empty()).collect();
        if self.from.is_empty() || keys.is_empty() {
            bail!("Speicherort (--from) und Admin-Schlüssel (--key) fehlen");
        }
        Ok((self.from.parse()?, keys))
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

fn run(cli: Cli) -> Result<()> {
    match cli.cmd {
        Cmd::Update { source, dir, side, with, without, repair } => {
            let (from, keys) = source.open()?;
            let cache = dirs::cache_dir().context("Kein Ordner für Zwischenspeicher")?.join("psychose-updater");
            let choices: BTreeMap<String, bool> = with.into_iter().map(|m| (m, true)).chain(without.into_iter().map(|m| (m, false))).collect();
            let tty = std::io::stderr().is_terminal();
            let u = Updater { dir, cache, side, keys };
            let r = u.update(&from, &choices, repair, &|n, all, bytes| {
                if tty && all > 0 {
                    eprint!("\r{n} von {all} Dateien, {} MB ", bytes >> 20);
                }
            })?;
            if tty {
                eprintln!();
            }
            if r.current || r.skipped {
                println!("Version {} ist installiert{}", r.version, if r.skipped { ", die neuere wurde zurückgerollt und bleibt aus" } else { " und aktuell" });
                return Ok(());
            }
            println!("Version {} ist installiert", r.version);
            for (title, list) in [("Neu", &r.added), ("Ersetzt", &r.replaced), ("Entfernt", &r.removed), ("Deine Änderung bleibt", &r.kept), ("Gesichert in .psychose/konflikte", &r.conflicts)] {
                for x in list {
                    println!("{title}: {x}");
                }
            }
            if let Some(v) = r.versions.get("neoforge") {
                println!("Braucht NeoForge {v}");
            }
        }
        Cmd::Rollback { dir } => {
            let u = Updater { dir, cache: PathBuf::new(), side: Side::Client, keys: vec![] };
            println!("Zurück auf Version {}", u.rollback()?);
        }
        Cmd::Changelog { source } => {
            let (from, keys) = source.open()?;
            for e in from.release(&from.latest(&keys)?)?.meta.changelog {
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
        Cmd::Publish { source, to, folder, rules, key, version, notes, dry_run, yes } => {
            let raw = std::fs::read_to_string(&rules).with_context(|| format!("{} lesen", rules.display()))?;
            let rules: Rules = toml::from_str(&raw).with_context(|| format!("{} ist ungültig", rules.display()))?;
            let key = sign::unlock(&key, &code("Admin-Code: ")?)?;
            let mut target = Target::new(&to, folder, std::env::var("PSYCHOSE_TOKEN").ok())?;
            target.connect()?;
            let time = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
            let p = plan(&Draft { source: &source, rules: &rules, public: &to, version: &version, notes: &notes, modrinth: MODRINTH, time }, &target, &key)?;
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
            target.upload(&p.files, &sign::seal(&p.latest, &key)?, &format!("Version {version}"))?;
            println!("Version {version} ist veröffentlicht");
        }
        Cmd::Serve { dir, listen, keys } => {
            let h = Host::bind(&listen, dir, std::env::var("PSYCHOSE_TOKEN").context("PSYCHOSE_TOKEN fehlt")?, keys)?;
            println!("Läuft auf http://{listen}");
            h.run();
        }
    }
    Ok(())
}
