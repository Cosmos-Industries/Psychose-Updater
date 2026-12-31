//! Unterschriften (Ed25519). Der Admin-Schlüssel liegt nur mit dem Code verschlüsselt auf der Platte.
use crate::{pack::Latest, util::safe_rel};
use anyhow::{Context, Result, anyhow, bail};
use base64::{Engine, prelude::BASE64_STANDARD as B64};
use chacha20poly1305::{ChaCha20Poly1305, KeyInit, aead::Aead};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::Digest;
use std::path::Path;

#[derive(Serialize, Deserialize)]
struct Envelope {
    payload: String,
    key: String,
    signature: String,
}

#[derive(Serialize, Deserialize)]
struct KeyFile {
    public: String,
    salt: String,
    nonce: String,
    secret: String,
}

fn arr<const N: usize>(s: &str) -> Result<[u8; N]> {
    B64.decode(s.trim())?.try_into().map_err(|_| anyhow!("Schlüssel hat die falsche Länge"))
}

fn cipher(code: &str, salt: &[u8]) -> Result<ChaCha20Poly1305> {
    let params = argon2::Params::new(64 * 1024, 3, 1, Some(32)).map_err(|e| anyhow!("{e}"))?;
    let mut k = [0u8; 32];
    argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params)
        .hash_password_into(code.as_bytes(), salt, &mut k)
        .map_err(|e| anyhow!("{e}"))?;
    ChaCha20Poly1305::new_from_slice(&k).map_err(|e| anyhow!("{e}"))
}

fn random<const N: usize>() -> Result<[u8; N]> {
    let mut b = [0; N];
    getrandom::fill(&mut b).map_err(|e| anyhow!("Zufallszahlen: {e}"))?;
    Ok(b)
}

pub fn public(k: &SigningKey) -> String {
    B64.encode(k.verifying_key().to_bytes())
}

pub fn valid_public(k: &str) -> bool {
    arr(k).is_ok_and(|b| VerifyingKey::from_bytes(&b).is_ok())
}

/// Erzeugt einen Schlüssel und liefert den öffentlichen Teil für die Spieler-App.
pub fn generate(file: &Path, code: &str) -> Result<String> {
    if code.chars().count() < 8 {
        bail!("Der Code braucht mindestens 8 Zeichen");
    }
    let (seed, salt, nonce) = (random::<32>()?, random::<16>()?, random::<12>()?);
    let k = SigningKey::from_bytes(&seed);
    let secret = cipher(code, &salt)?.encrypt(&nonce.into(), &seed[..]).map_err(|_| anyhow!("Verschlüsseln fehlgeschlagen"))?;
    let data = KeyFile { public: public(&k), salt: B64.encode(salt), nonce: B64.encode(nonce), secret: B64.encode(secret) };
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true); // nie einen vorhandenen Schlüssel überschreiben
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let f = o.open(file).with_context(|| format!("{} anlegen", file.display()))?;
    serde_json::to_writer_pretty(f, &data)?;
    Ok(data.public)
}

pub fn unlock(file: &Path, code: &str) -> Result<SigningKey> {
    let raw = std::fs::read(file).with_context(|| format!("Admin-Schlüssel {} lesen", file.display()))?;
    let f: KeyFile = serde_json::from_slice(&raw).context("Admin-Schlüssel ist beschädigt")?;
    let seed = cipher(code, &B64.decode(&f.salt)?)?
        .decrypt(&arr::<12>(&f.nonce)?.into(), &B64.decode(&f.secret)?[..])
        .map_err(|_| anyhow!("Der Code stimmt nicht"))?;
    Ok(SigningKey::from_bytes(&seed.try_into().map_err(|_| anyhow!("Admin-Schlüssel ist beschädigt"))?))
}

/// Verschlüsselt einen Zugang mit dem entsperrten Admin-Schlüssel.
pub fn hide(k: &SigningKey, text: &str) -> Result<String> {
    let nonce = random::<12>()?;
    let mut out = nonce.to_vec();
    out.extend(own_cipher(k).encrypt(&nonce.into(), text.as_bytes()).map_err(|_| anyhow::anyhow!("Zugang verschlüsseln"))?);
    Ok(B64.encode(out))
}

pub fn reveal(k: &SigningKey, text: &str) -> Result<String> {
    let raw = B64.decode(text.trim())?;
    let (n, c) = raw.split_at_checked(12).context("Gespeicherter Zugang ist beschädigt")?;
    let n: [u8; 12] = n.try_into()?;
    Ok(String::from_utf8(own_cipher(k).decrypt(&n.into(), c).map_err(|_| anyhow::anyhow!("Der gespeicherte Zugang gehört zu einem anderen Schlüssel"))?)?)
}

fn own_cipher(k: &SigningKey) -> ChaCha20Poly1305 {
    let mut h = sha2::Sha256::new();
    h.update(b"psychose zugang");
    h.update(k.to_bytes());
    let key: [u8; 32] = h.finalize().into();
    ChaCha20Poly1305::new(&key.into())
}

pub fn seal(l: &impl Serialize, k: &SigningKey) -> Result<Vec<u8>> {
    let payload = serde_json::to_string(l)?;
    let signature = B64.encode(k.sign(payload.as_bytes()).to_bytes());
    Ok(serde_json::to_vec_pretty(&Envelope { payload, key: public(k), signature })?)
}

/// Prüft die Unterschrift gegen die bekannten Admin-Schlüssel und liefert erst danach den Inhalt.
pub fn verify(raw: &[u8], keys: &[String]) -> Result<String> {
    let e: Envelope = serde_json::from_slice(raw).context("Die unterschriebene Datei ist beschädigt")?;
    let key = keys.iter().find(|k| k.trim() == e.key).context("Das Pack ist nicht von einem bekannten Admin unterschrieben")?;
    VerifyingKey::from_bytes(&arr(key)?)?
        .verify_strict(e.payload.as_bytes(), &Signature::from_bytes(&arr(&e.signature)?))
        .map_err(|_| anyhow!("Die Unterschrift des Packs ist ungültig"))?;
    Ok(e.payload)
}

pub fn open(raw: &[u8], keys: &[String]) -> Result<Latest> {
    let l: Latest = serde_json::from_str(&verify(raw, keys)?)?;
    match l.format {
        1 => {}
        // eine .mrpack-Datei, ihre Prüfsumme ist Pflicht
        2 => {
            safe_rel(&l.path)?;
            if !l.path.ends_with(".mrpack") || l.pack_sha256.len() != 64 || !l.pack_sha256.chars().all(|c| c.is_ascii_hexdigit()) {
                bail!("latest.json ist ungültig");
            }
        }
        _ => bail!("Das Pack braucht eine neuere Version des Updaters"),
    }
    Ok(l)
}
