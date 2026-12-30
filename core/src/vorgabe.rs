//! Config-Datei mit der Adresse des Modpacks. Sie steckt im Programm oder liegt daneben und ist verschlüsselt.
//! Der Schlüssel ist der Einladungscode: ohne ihn verrät das Programm nicht, wo das Modpack liegt.
use crate::{engine::parse_invite, setup::Quelle};
use anyhow::{Context, Result, anyhow, bail};
use base64::{Engine, prelude::BASE64_STANDARD as B64};
use chacha20poly1305::{ChaCha20Poly1305, KeyInit, aead::Aead};
use sha2::Digest;

pub const FILE: &str = "psychose-config.txt";
const HEAD: &str = "# Psychose Updater: Adresse des Modpacks, verschlüsselt mit dem Einladungscode\n";
/// ohne leicht verwechselbare Zeichen, 32 Stück
const LETTERS: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

/// Die Datei neben dem Programm geht vor, sonst gilt die eingebaute. Leer heißt: keine Vorgabe.
pub fn text() -> String {
    let exe = std::env::var_os("APPIMAGE").map(Into::into).or_else(|| std::env::current_exe().ok());
    let near = exe.and_then(|e| std::fs::read_to_string(e.with_file_name(FILE)).ok());
    near.unwrap_or_else(|| include_str!("../vorgabe.txt").into())
}

fn data(text: &str) -> Option<&str> {
    text.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#'))
}

pub fn present(text: &str) -> bool {
    data(text).is_some()
}

fn cipher(code: &str) -> ChaCha20Poly1305 {
    // Der Code ist zufällig und hat 100 Bit, ein langsames Verfahren bringt da nichts
    let key: [u8; 32] = sha2::Sha256::digest([b"psychose einladung ", code.as_bytes()].concat()).into();
    ChaCha20Poly1305::new(&key.into())
}

/// Liefert den Inhalt der Config-Datei und den Einladungscode.
pub fn create(invite: &str) -> Result<(String, String)> {
    parse_invite(invite)?;
    let mut r = [0; 32];
    getrandom::fill(&mut r).map_err(|e| anyhow!("Zufallszahlen: {e}"))?;
    let code: String = r[..20].iter().map(|b| LETTERS[usize::from(b % 32)] as char).collect();
    let nonce: [u8; 12] = r[20..].try_into()?;
    let mut out = nonce.to_vec();
    out.extend(cipher(&code).encrypt(&nonce.into(), invite.as_bytes()).map_err(|_| anyhow!("Config-Datei verschlüsseln"))?);
    let parts: Vec<&str> = code.as_bytes().chunks(5).filter_map(|c| std::str::from_utf8(c).ok()).collect();
    Ok((format!("{HEAD}{}\n", B64.encode(out)), parts.join("-")))
}

/// Versteht den Einladungscode und die lange Einladung `adresse#schlüssel`.
pub fn open(text: &str, invite: &str) -> Result<Quelle> {
    if invite.contains('#') {
        return parse_invite(invite);
    }
    let code: String = invite.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_uppercase()).collect();
    if code.len() != 20 {
        bail!("Das ist keine vollständige Einladung. Bitte alles kopieren, was der Admin geschickt hat.");
    }
    let raw = B64.decode(data(text).context("Diese App kennt das Modpack noch nicht. Bitte den Admin um die lange Einladung oder eine neue App.")?).context("Die Config-Datei ist beschädigt")?;
    let (n, c) = raw.split_at_checked(12).context("Die Config-Datei ist beschädigt")?;
    let n: [u8; 12] = n.try_into()?;
    let plain = cipher(&code).decrypt(&n.into(), c).map_err(|_| anyhow!("Der Einladungscode stimmt nicht oder gehört zu einer anderen App-Version"))?;
    parse_invite(&String::from_utf8(plain)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nur_mit_code() {
        let long = "release:o/r#11qYAYKxCrfVS/7TyWQHOg7hcvPapiMlrwIaaPcHURo=";
        let (file, code) = create(long).unwrap();
        assert!(!file.contains("o/r") && present(&file) && !present(include_str!("../vorgabe.txt").lines().next().unwrap()));
        assert_eq!(open(&file, &format!(" {} ", code.to_lowercase().replace('-', " "))).unwrap().from, "release:o/r");
        assert_eq!(open("", long).unwrap().from, "release:o/r");
        let other = create(long).unwrap().1;
        for (f, c) in [(&*file, &*other), ("", &*code), (&file, "ABC"), (&file, "")] {
            assert!(open(f, c).is_err());
        }
    }
}
