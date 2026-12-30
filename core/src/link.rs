//! Spricht mit dem Briefkasten auf dem Minecraft-Server (helfer/server), und zwar über den Minecraft-Port.
//! Die Verbindung beginnt wie eine normale Statusabfrage, denn ein Tunnel lässt oft nur Minecraft durch.
//! Dieser Weg hat kein https. Deshalb sind Berichte für den Admin verschlüsselt und Abfragen des Admins unterschrieben.
use crate::{history::now, status::{connect, frame, handshake, read_varint}};
use anyhow::{Context, Result, anyhow, bail};
use base64::{Engine, prelude::BASE64_STANDARD as B64};
use chacha20poly1305::{ChaCha20Poly1305, KeyInit, aead::Aead};
use curve25519_dalek::MontgomeryPoint;
use ed25519_dalek::{Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::Digest;
use std::{io::{Read, Write}, time::Duration};

const PACKET: u8 = 0x50;
/// Mehr nimmt der Briefkasten nicht an
const MAX: usize = 1 << 20;
const MAX_ANSWER: usize = 4 << 20;

#[derive(Clone, Copy)]
enum Op {
    Version = 1,
    Report,
    List,
    Get,
    Delete,
}

/// `None`: Dort läuft kein Briefkasten.
fn call(address: &str, wait: Duration, op: Op, data: &[u8]) -> Result<Option<(u8, Vec<u8>)>> {
    let mut packet = vec![PACKET];
    packet.extend(b"PSY1");
    packet.push(op as u8);
    packet.extend(data);
    if packet.len() > MAX {
        bail!("Die Nachricht ist zu groß");
    }
    let mut s = connect(address, wait)?;
    let mut out = handshake(address)?;
    out.extend(frame(&packet));
    // Ein Server ohne Briefkasten trennt die Verbindung einfach
    if s.write_all(&out).is_err() {
        return Ok(None);
    }
    let len = match read_varint(&mut s) {
        Ok(n) => n,
        Err(e) if e.downcast_ref::<std::io::Error>().is_some_and(|e| matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut)) => bail!("Der Minecraft-Server antwortet nicht"),
        Err(_) => return Ok(None),
    };
    if !(2..=MAX_ANSWER).contains(&len) {
        return Ok(None);
    }
    let mut body = vec![0; len];
    s.read_exact(&mut body).context("Der Minecraft-Server hat die Verbindung getrennt")?;
    Ok((body[0] == PACKET).then(|| (body[1], body.split_off(2))))
}

/// Was auf dem Server läuft, so wie er es beim Aktualisieren aufgeschrieben hat
pub fn version(address: &str) -> Result<Vec<u8>> {
    match call(address, Duration::from_secs(3), Op::Version, &[])? {
        Some((0, b)) => Ok(b),
        _ => bail!("Der Minecraft-Server nennt keine Version"),
    }
}

/// `false`: Dort nimmt niemand Berichte an.
pub fn report(address: &str, keys: &[String], text: &str) -> Result<bool> {
    match call(address, Duration::from_secs(20), Op::Report, &seal(keys, text)?)? {
        Some((0, _)) => Ok(true),
        Some((2, _)) => bail!("Der Server hat gerade schon viele Berichte bekommen. Bitte später noch einmal."),
        Some((c, _)) => bail!("Der Server nimmt den Bericht nicht an (Fehler {c})"),
        None => Ok(false),
    }
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct Head {
    pub title: String,
    pub from: String,
    pub cause: String,
}

#[derive(Debug, Serialize)]
pub struct Entry {
    pub id: String,
    pub time: u64,
    #[serde(flatten)]
    pub head: Head,
}

fn admin(address: &str, key: &SigningKey, op: Op, id: &str) -> Result<Option<Vec<u8>>> {
    let time = now().to_be_bytes();
    let mut signed = b"psychose-berichte".to_vec();
    signed.push(op as u8);
    signed.extend(time);
    signed.extend(id.as_bytes());
    let mut data = key.verifying_key().to_bytes().to_vec();
    data.extend(time);
    data.extend(key.sign(&signed).to_bytes());
    data.extend(id.as_bytes());
    match call(address, Duration::from_secs(20), op, &data)? {
        None => Ok(None),
        Some((0, b)) => Ok(Some(b)),
        Some((1, _)) => bail!("Den Bericht gibt es nicht mehr"),
        Some((4, _)) => bail!("Der Server kennt deinen Admin-Schlüssel nicht. Trage beim Update-Befehl des Servers deinen Schlüssel ein."),
        Some((5, _)) => bail!("Die Uhr dieses Computers oder des Servers geht falsch"),
        Some((c, _)) => bail!("Der Server antwortet mit Fehler {c}"),
    }
}

/// Neueste zuerst. `None`: kein Briefkasten.
pub fn list(address: &str, key: &SigningKey) -> Result<Option<Vec<Entry>>> {
    let Some(b) = admin(address, key, Op::List, "")? else { return Ok(None) };
    let (mut r, mut out) = (&b[..], Vec::new());
    while !r.is_empty() {
        let (id, rest) = r.split_at_checked(16).context("Unvollständige Liste")?;
        let (time, rest) = rest.split_at_checked(8).context("Unvollständige Liste")?;
        let (head, rest) = split(rest)?;
        r = rest;
        let id = std::str::from_utf8(id)?.to_string();
        // Jeder kann Unlesbares einwerfen. Es bleibt sichtbar, damit der Admin es löschen kann.
        let head = unseal(key, head).and_then(|h| Ok(serde_json::from_slice(&h.0)?)).unwrap_or(Head { title: "Nicht lesbar".into(), from: String::new(), cause: "Mit einem anderen Schlüssel verschlüsselt oder beschädigt".into() });
        out.push(Entry { id, time: u64::from_be_bytes(time.try_into()?), head });
    }
    out.sort_by_key(|e| std::cmp::Reverse(e.time));
    Ok(Some(out))
}

pub fn get(address: &str, key: &SigningKey, id: &str) -> Result<String> {
    let b = admin(address, key, Op::Get, id)?.context("Auf dem Server läuft kein Briefkasten")?;
    let (head, body) = split(&b)?;
    let (_, k) = unseal(key, head)?;
    Ok(String::from_utf8_lossy(&open(&k, 1, body)?).into_owned())
}

pub fn delete(address: &str, key: &SigningKey, id: &str) -> Result<()> {
    admin(address, key, Op::Delete, id)?.context("Auf dem Server läuft kein Briefkasten").map(drop)
}

// Aufbau: Länge des Kopfs (2 Bytes), Kopf, Text.
// Kopf: Anzahl der Admins, je Admin öffentlicher Schlüssel, Einmalschlüssel und der verpackte Schlüssel des Berichts, dann die Angaben für die Liste.
const SLOT: usize = 32 + 32 + 48;

fn split(b: &[u8]) -> Result<(&[u8], &[u8])> {
    let (n, rest) = b.split_at_checked(2).context("Beschädigter Bericht")?;
    rest.split_at_checked(usize::from(u16::from_be_bytes([n[0], n[1]]))).context("Beschädigter Bericht")
}

fn lock(key: &[u8; 32], n: u8, text: &[u8]) -> Result<Vec<u8>> {
    // Jeder Schlüssel gilt nur für einen Bericht, deshalb reichen feste Nummern
    ChaCha20Poly1305::new(key.into()).encrypt(&[n; 12].into(), text).map_err(|_| anyhow!("Bericht verschlüsseln"))
}

fn open(key: &[u8; 32], n: u8, text: &[u8]) -> Result<Vec<u8>> {
    ChaCha20Poly1305::new(key.into()).decrypt(&[n; 12].into(), text).map_err(|_| anyhow!("Der Bericht ist beschädigt"))
}

fn random() -> Result<[u8; 32]> {
    let mut b = [0; 32];
    getrandom::fill(&mut b).map_err(|e| anyhow!("Zufallszahlen: {e}"))?;
    Ok(b)
}

fn agree(shared: MontgomeryPoint, once: &[u8], to: &[u8]) -> Result<[u8; 32]> {
    if shared.0 == [0; 32] {
        bail!("Ungültiger Schlüssel");
    }
    let mut h = sha2::Sha256::new();
    for x in [b"psychose bericht", &shared.0[..], once, to] {
        h.update(x);
    }
    Ok(h.finalize().into())
}

fn seal(keys: &[String], text: &str) -> Result<Vec<u8>> {
    let key = random()?;
    let mut head = vec![u8::try_from(keys.len()).ok().filter(|n| (1..=20).contains(n)).context("Kein Admin-Schlüssel bekannt")?];
    for k in keys {
        let to: [u8; 32] = B64.decode(k.trim())?.try_into().map_err(|_| anyhow!("Admin-Schlüssel ist ungültig"))?;
        let secret = random()?;
        let once = MontgomeryPoint::mul_base_clamped(secret);
        let shared = VerifyingKey::from_bytes(&to)?.to_montgomery().mul_clamped(secret);
        head.extend(to);
        head.extend(once.0);
        head.extend(lock(&agree(shared, &once.0, &to)?, 0, &key)?);
    }
    let field = |k: &str| text.lines().take(12).find_map(|l| l.strip_prefix(k)).unwrap_or("").chars().take(200).collect();
    let info = Head { title: text.lines().next().unwrap_or("").chars().take(200).collect(), from: field("Von: "), cause: field("Ursache: ") };
    head.extend(lock(&key, 0, &serde_json::to_vec(&info)?)?);
    let mut out = u16::try_from(head.len())?.to_be_bytes().to_vec();
    out.extend(head);
    out.extend(lock(&key, 1, text.as_bytes())?);
    Ok(out)
}

/// Liefert die Angaben für die Liste und den Schlüssel des Berichts.
fn unseal(key: &SigningKey, head: &[u8]) -> Result<(Vec<u8>, [u8; 32])> {
    let own = key.verifying_key().to_bytes();
    let (n, rest) = head.split_first().context("Beschädigter Bericht")?;
    let (slots, info) = rest.split_at_checked(usize::from(*n) * SLOT).context("Beschädigter Bericht")?;
    let slot = slots.as_chunks::<SLOT>().0.iter().find(|s| s[..32] == own).context("Der Bericht ist für einen anderen Admin")?;
    let once: [u8; 32] = slot[32..64].try_into()?;
    let shared = MontgomeryPoint(once).mul_clamped(key.to_scalar_bytes());
    let k: [u8; 32] = open(&agree(shared, &once, &own)?, 0, &slot[64..])?.try_into().map_err(|_| anyhow!("Beschädigter Bericht"))?;
    Ok((open(&k, 0, info)?, k))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nur_admins_koennen_lesen() {
        let k = |n| SigningKey::from_bytes(&[n; 32]);
        let keys = [crate::sign::public(&k(1)), crate::sign::public(&k(2))];
        let text = "Server, Wunsch: Schafe\n\nVon: Mia\nNachricht: geheim";
        let b = seal(&keys, text).unwrap();
        assert!(!b.windows(6).any(|w| w == b"geheim" || w == b"Schafe"));
        for n in [1, 2] {
            let (head, body) = split(&b).unwrap();
            let (info, key) = unseal(&k(n), head).unwrap();
            assert_eq!(serde_json::from_slice::<Head>(&info).unwrap(), Head { title: "Server, Wunsch: Schafe".into(), from: "Mia".into(), cause: "".into() });
            assert_eq!(open(&key, 1, body).unwrap(), text.as_bytes());
        }
        assert!(unseal(&k(3), split(&b).unwrap().0).is_err());
        let mut bad = b.clone();
        *bad.last_mut().unwrap() ^= 1;
        let (head, body) = split(&bad).unwrap();
        assert!(open(&unseal(&k(1), head).unwrap().1, 1, body).is_err());
        assert!(seal(&[], text).is_err());
    }
}
