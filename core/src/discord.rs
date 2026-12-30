//! Nachricht im Discord-Kanal der Gruppe, sobald eine neue Version veröffentlicht ist.
use crate::{http, pack::{Change, Kind}};
use anyhow::{Result, bail};
use serde_json::json;

/// Discord nimmt höchstens 2000 Zeichen an
const MAX: usize = 1900;

pub fn check(url: &str) -> Result<()> {
    http::check_url(url)?;
    let local = url.starts_with("http://");
    if !local && !["https://discord.com/api/webhooks/", "https://discordapp.com/api/webhooks/"].iter().any(|p| url.starts_with(p)) {
        bail!("Das ist kein Discord-Webhook. Er beginnt mit https://discord.com/api/webhooks/");
    }
    Ok(())
}

fn text(version: &str, notes: &str, changes: &[Change]) -> String {
    let mut t = format!("**Psychose {version} ist da**\n");
    if !notes.is_empty() {
        t += &format!("{}\n", notes.chars().take(900).collect::<String>());
    }
    let end = "\nDer Updater installiert sie von selbst.";
    for (n, c) in changes.iter().enumerate() {
        let word = match c.kind {
            Kind::Add => "Neu",
            Kind::Change => "Aktualisiert",
            Kind::Remove => "Entfernt",
        };
        let line = format!("- {word}: {}\n", c.text.replace(['*', '_', '`', '~', '|'], " "));
        if t.chars().count() + line.chars().count() + 60 > MAX {
            t += &format!("- und {} weitere\n", changes.len() - n);
            break;
        }
        t += &line;
    }
    t + end
}

pub fn announce(url: &str, version: &str, notes: &str, changes: &[Change]) -> Result<()> {
    check(url)?;
    // Der Text darf niemanden anpingen
    let body = json!({"content": text(version, notes, changes), "allowed_mentions": {"parse": []}});
    let sent = http::send(http::Method::Post, url, &[("content-type", "application/json")], body.to_string().as_bytes());
    match sent {
        Ok((200 | 204, _)) => Ok(()),
        Ok((401 | 404, _)) => bail!("Den Discord-Webhook gibt es nicht mehr"),
        Ok((code, _)) => bail!("Discord antwortet mit Fehler {code}"),
        // Die Adresse ist geheim und darf nicht in Verlauf oder Bericht landen
        Err(_) => bail!("Discord ist nicht erreichbar"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passt_in_eine_nachricht() {
        let many: Vec<Change> = (0..300).map(|n| Change { kind: Kind::Add, text: format!("Mod_{n} ä") }).collect();
        let t = text("4.2", &"ö".repeat(5000), &many);
        assert!(t.chars().count() < 2000 && t.contains("weitere") && t.contains("- Neu: Mod 0 ä"), "{t}");
        assert!(check("https://discord.com/api/webhooks/1/a").is_ok() && check("https://discord.com.x.de/api/webhooks/1").is_err());
    }
}
