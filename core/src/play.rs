//! Öffnet einen Launcher. Prism und MultiMC starten Psychose direkt.
use crate::launchers::{Install, Kind};
use anyhow::{Context, Result};
use std::{path::{Path, PathBuf}, process::{Command, Stdio}};

/// Wörter, an denen der Eintrag im Startmenü erkannt wird
fn names(k: Kind) -> &'static [&'static str] {
    match k {
        Kind::Prism => &["prismlauncher", "prism launcher"],
        Kind::Modrinth => &["modrinth"],
        Kind::Curseforge => &["curseforge"],
        Kind::Norisk => &["norisk"],
        Kind::Dawn => &["gg.dawn.launcher", "dawn", "feather launcher"],
        Kind::Minecraft => &["minecraft-launcher", "minecraft launcher", "com.mojang.minecraft"],
        Kind::Multimc => &["multimc"],
        Kind::Atlauncher => &["atlauncher"],
        Kind::Gdlauncher => &["gdlauncher"],
        Kind::Andere => &[],
    }
}

fn find(dir: &Path, ext: &str, k: Kind, depth: u32) -> Option<PathBuf> {
    let list: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).collect();
    let hit = list.iter().find(|p| {
        let stem = p.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
        p.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext)) && !stem.contains("uninstall") && names(k).iter().any(|n| if n.len() < 6 { stem == *n } else { stem.contains(n) })
    });
    hit.cloned().or_else(|| if depth == 0 { None } else { list.iter().filter(|p| p.is_dir()).find_map(|p| find(p, ext, k, depth - 1)) })
}

fn on_path(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?).map(|p| p.join(name)).find(|p| p.is_file())
}

/// Name der Instanz für den direkten Start
fn instance(i: &Install) -> Option<String> {
    Some(i.dir.parent()?.file_name()?.to_str()?.to_string())
}

fn command(k: Kind, i: Option<&Install>) -> Option<Command> {
    let direct = i.filter(|i| matches!(i.launcher, Kind::Prism | Kind::Multimc)).and_then(instance);
    let args = |mut c: Command| {
        if let Some(n) = &direct {
            c.args(["--launch", n]);
        }
        c
    };
    if cfg!(windows) {
        let local = dirs::data_local_dir()?;
        if k == Kind::Prism
            && let Some(p) = [local.join("Programs/PrismLauncher/prismlauncher.exe")].into_iter().find(|p| p.is_file())
        {
            return Some(args(Command::new(p)));
        }
        let menus = [dirs::data_dir()?.join("Microsoft/Windows/Start Menu/Programs"), PathBuf::from(std::env::var_os("ProgramData")?).join("Microsoft/Windows/Start Menu/Programs")];
        let mut c = Command::new("explorer.exe");
        if let Some(l) = menus.iter().find_map(|m| find(m, "lnk", k, 2)) {
            c.arg(l);
        } else if k == Kind::Minecraft && local.join("Packages/Microsoft.4297127D64EC6_8wekyb3d8bbwe").is_dir() {
            c.arg("shell:AppsFolder\\Microsoft.4297127D64EC6_8wekyb3d8bbwe!Minecraft");
        } else {
            return None;
        }
        return Some(c);
    }
    let bin = match k {
        Kind::Prism => "prismlauncher",
        Kind::Multimc => "multimc",
        Kind::Minecraft => "minecraft-launcher",
        Kind::Atlauncher => "atlauncher",
        _ => "",
    };
    let flat = i.and_then(|i| {
        let mut p = i.data.iter().skip_while(|c| *c != ".var").skip(2);
        Some(p.next()?.to_str()?.to_string())
    });
    if let Some(id) = flat {
        let mut c = Command::new("flatpak");
        c.args(["run", &id]);
        return Some(args(c));
    }
    if let Some(p) = (!bin.is_empty()).then(|| on_path(bin)).flatten() {
        return Some(args(Command::new(p)));
    }
    let share = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share:/var/lib/flatpak/exports/share".into());
    let dirs = dirs::data_dir().into_iter().chain(share.split(':').map(PathBuf::from));
    let entry = dirs.map(|d| d.join("applications")).find_map(|d| find(&d, "desktop", k, 1))?;
    let mut c = Command::new("gtk-launch");
    c.arg(entry.file_stem()?);
    Some(c)
}

pub fn open(k: Kind, i: Option<&Install>) -> Result<()> {
    let mut c = command(k, i).with_context(|| format!("{} wurde nicht gefunden. Bitte öffne ihn selbst.", k.name()))?;
    if cfg!(target_os = "linux") && std::env::var_os("APPDIR").is_some() {
        // Als AppImage gestartet: eigene Bibliotheken nicht an den Launcher vererben
        for v in ["LD_LIBRARY_PATH", "GTK_PATH", "GIO_MODULE_DIR", "GDK_PIXBUF_MODULE_FILE", "GTK_EXE_PREFIX", "GTK_DATA_PREFIX", "GSETTINGS_SCHEMA_DIR", "GTK_IM_MODULE_FILE", "PYTHONHOME"] {
            c.env_remove(v);
        }
    }
    let mut child = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().with_context(|| format!("{} starten", k.name()))?;
    std::thread::spawn(move || child.wait()); // sonst bleibt auf Linux ein toter Prozess zurück
    Ok(())
}
