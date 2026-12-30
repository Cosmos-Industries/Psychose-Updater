//! Findet installierte Launcher und merkt sich, wo Psychose eingerichtet ist.
use crate::{update::read_json, util::write_atomic};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Prism,
    Modrinth,
    Curseforge,
    Norisk,
    Dawn,
    Minecraft,
    Multimc,
    Atlauncher,
    Gdlauncher,
    /// beliebiger Ordner, von Hand gewählt
    Andere,
}

/// Wie Psychose in den Launcher kommt
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum How {
    /// Instanz wird direkt angelegt, Updates laufen vor jedem Spielstart
    Instance,
    /// NeoForge wird installiert und ein Profil angelegt
    Profile,
    /// Spieler importiert einmal eine kleine Datei, danach übernimmt der Updater
    Mrpack,
    Zip,
    Folder,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Prism => "Prism Launcher",
            Kind::Modrinth => "Modrinth App",
            Kind::Curseforge => "CurseForge",
            Kind::Norisk => "NoRisk Client",
            Kind::Dawn => "Dawn (früher Feather)",
            Kind::Minecraft => "Minecraft Launcher",
            Kind::Multimc => "MultiMC",
            Kind::Atlauncher => "ATLauncher",
            Kind::Gdlauncher => "GDLauncher",
            Kind::Andere => "Eigener Ordner",
        }
    }

    /// Launcher ohne eingetragenen Startbefehl, in denen der Spieler ihn selbst eintragen kann
    pub fn own_hook(self) -> bool {
        matches!(self, Kind::Modrinth | Kind::Norisk | Kind::Atlauncher | Kind::Gdlauncher)
    }

    pub fn how(self) -> How {
        match self {
            Kind::Prism | Kind::Multimc => How::Instance,
            Kind::Minecraft => How::Profile,
            Kind::Curseforge => How::Zip,
            Kind::Andere => How::Folder,
            _ => How::Mrpack,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Launcher {
    pub kind: Kind,
    /// Datenordner des Launchers
    pub data: PathBuf,
    /// Ordner, in denen seine Instanzen liegen. Leer, wenn der Ort nicht bekannt ist.
    pub roots: Vec<PathBuf>,
    /// läuft abgeschottet und sieht nur seinen eigenen Ordner
    pub flatpak: bool,
}

/// Grundordner des Systems, in Tests ersetzbar
#[derive(Clone, Debug)]
pub struct Dirs {
    pub home: PathBuf,
    /// %APPDATA% oder ~/.local/share
    pub data: PathBuf,
    /// eigener Ordner des Updaters
    pub app: PathBuf,
    pub documents: PathBuf,
}

impl Dirs {
    pub fn system() -> Result<Dirs> {
        let home = dirs::home_dir().context("Benutzerordner nicht gefunden")?;
        Ok(Dirs {
            data: dirs::data_dir().context("Datenordner nicht gefunden")?,
            app: dirs::data_local_dir().context("Datenordner nicht gefunden")?.join("psychose-updater"),
            documents: dirs::document_dir().unwrap_or_else(|| home.join("Documents")),
            home,
        })
    }

    pub fn cache(&self) -> PathBuf {
        self.app.join("cache")
    }

    /// Alle gefundenen Launcher, die wichtigsten zuerst
    pub fn detect(&self) -> Vec<Launcher> {
        use Kind::*;
        let win = cfg!(windows);
        let flat = |id: &str| self.home.join(".var/app").join(id).join("data");
        let mut c: Vec<(Kind, PathBuf, bool)> = vec![
            (Prism, self.data.join("PrismLauncher"), false),
            (Prism, flat("org.prismlauncher.PrismLauncher").join("PrismLauncher"), true),
            (Modrinth, self.data.join("ModrinthApp"), false),
            (Modrinth, self.data.join("com.modrinth.theseus"), false),
            (Modrinth, flat("com.modrinth.ModrinthApp").join("ModrinthApp"), true),
            (Curseforge, self.home.join("curseforge/minecraft"), false),
            (Curseforge, self.documents.join("curseforge/minecraft"), false),
            (Norisk, self.data.join(if win { "norisk/NoRiskClientV3/data" } else { "noriskclientv3" }), false),
            (Dawn, self.home.join(".var/app/gg.dawn.Launcher"), true),
            // Die übrigen Ordnernamen von Dawn und Feather sind nicht dokumentiert
            (Dawn, self.data.join(".feather"), false),
            (Dawn, self.data.join("Dawn"), false),
            (Minecraft, if win { self.data.join(".minecraft") } else { self.home.join(".minecraft") }, false),
            (Minecraft, flat("com.mojang.Minecraft").join(".minecraft"), true),
            (Multimc, self.data.join("multimc"), false),
            (Atlauncher, self.data.join(if win { "ATLauncher" } else { "atlauncher" }), false),
            (Atlauncher, flat("com.atlauncher.ATLauncher"), true),
            (Gdlauncher, self.data.join("gdlauncher_carbon/data"), false),
        ];
        if win {
            c.retain(|x| !x.2);
        }
        c.into_iter().filter_map(|(k, p, f)| Launcher::at(k, &p, f)).collect()
    }

    fn file(&self) -> PathBuf {
        self.app.join("eingerichtet.json")
    }

    pub fn registry(&self) -> Result<Registry> {
        Ok(read_json(&self.file())?.unwrap_or_default())
    }

    pub fn save(&self, r: &Registry) -> Result<()> {
        write_atomic(&self.file(), &serde_json::to_vec_pretty(r)?)
    }
}

impl Launcher {
    /// Prüft, ob dort wirklich dieser Launcher liegt.
    pub fn at(kind: Kind, data: &Path, flatpak: bool) -> Option<Launcher> {
        let has = |p: &str| data.join(p).exists();
        let ok = match kind {
            Kind::Prism => has("prismlauncher.cfg"),
            Kind::Multimc => has("multimc.cfg"),
            Kind::Modrinth => has("app.db"),
            Kind::Norisk => has("profiles") || has("profiles.json"),
            Kind::Curseforge | Kind::Dawn => data.is_dir(),
            Kind::Minecraft => PROFILES.iter().any(|p| has(p)),
            Kind::Atlauncher => has("configs"),
            Kind::Gdlauncher => has("instances"),
            Kind::Andere => false,
        };
        let sub = match kind {
            Kind::Prism | Kind::Multimc => {
                let cfg = std::fs::read_to_string(data.join(if kind == Kind::Prism { "prismlauncher.cfg" } else { "multimc.cfg" })).unwrap_or_default();
                ini(&cfg, "InstanceDir").unwrap_or_else(|| "instances".into())
            }
            Kind::Modrinth | Kind::Norisk => "profiles".into(),
            Kind::Curseforge => "Instances".into(),
            _ => "instances".into(),
        };
        let roots = match kind {
            Kind::Minecraft => vec![],
            Kind::Dawn => vec![data.into()],
            _ => vec![data.join(sub)],
        };
        ok.then(|| Launcher { kind, data: data.into(), roots, flatpak })
    }
}

/// Profil-Dateien des Minecraft Launchers, die zweite gehört zur Version aus dem Microsoft Store
pub const PROFILES: [&str; 2] = ["launcher_profiles.json", "launcher_profiles_microsoft_store.json"];

/// Liest einen Wert aus den Einstellungen von Prism oder MultiMC.
fn ini(text: &str, key: &str) -> Option<String> {
    let v = text.lines().find_map(|l| l.split_once('=').filter(|(k, _)| k.trim() == key))?.1.trim();
    let v = v.strip_prefix('"').and_then(|v| v.strip_suffix('"')).unwrap_or(v).replace("\\\\", "\\").replace("\\\"", "\"");
    (!v.is_empty()).then_some(v)
}

/// Eine eingerichtete Psychose-Instanz
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Install {
    pub launcher: Kind,
    /// Spielordner mit mods, config und saves
    pub dir: PathBuf,
    /// Datenordner des Launchers
    pub data: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pending {
    pub launcher: Kind,
    pub id: String,
    /// Umzug, der nach dem Import von selbst weitergeht
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub then: Option<Move>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Move {
    /// alter Spielordner
    pub from: PathBuf,
    pub what: crate::transfer::What,
    /// alte Instanz weiter aktualisieren
    pub keep: bool,
}

/// Der erste Eintrag ist der Standard für „Spielen“.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Registry {
    pub installs: Vec<Install>,
    #[serde(default)]
    pub pending: Vec<Pending>,
}

#[cfg(test)]
mod tests {
    #[test]
    fn einstellungen_lesen() {
        let t = "[General]\nInstanceDirBookmark=x\nInstanceDir=\"D:\\\\Spiele, neu\\\\i\"\nLeer=\n";
        assert_eq!(super::ini(t, "InstanceDir").unwrap(), "D:\\Spiele, neu\\i");
        assert!(super::ini(t, "Leer").is_none() && super::ini(t, "Fehlt").is_none());
    }
}
