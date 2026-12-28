//! Session chiffrée du mode LAN Ayla, dans ses deux rôles.
//!
//! Port de `src/lib/lansession.ts`. Ce qui n'est pas négociable :
//!
//! - la clé LAN est utilisée comme les octets ASCII de sa chaîne base64, **jamais décodée** ;
//! - le flux AES-256-CBC est **persistant** : chaque message dépend de tous les précédents ;
//! - le remplissage est fait de zéros, avec au moins un octet ;
//! - la signature porte sur le clair, et se vérifie **après** le déchiffrement : ne pas consommer
//!   un message refusé décalerait tous les suivants.

use std::collections::VecDeque;

use aes::Aes256;
use aes::cipher::{Array, BlockModeDecrypt, BlockModeEncrypt, KeyIvInit};
use hmac::{Hmac, KeyInit, Mac};
use serde::Deserialize;
use sha2::Sha256;

const BLOC: usize = 16;
/// Numéros de séquence reçus gardés en mémoire, au plus, pour refuser les rejeux.
const SEQ_MEMOIRE: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Le serveur, auquel la machine se connecte.
    Client,
    /// La machine.
    Device,
}

/// Les valeurs de l'échange de clés. Les instants restent en **texte**, tels qu'écrits sur le fil :
/// ils entrent octet pour octet dans la dérivation.
pub struct Echange<'a> {
    pub cle_lan: &'a [u8],
    pub random1: &'a str,
    pub random2: &'a str,
    pub time1: &'a str,
    pub time2: &'a str,
}

/// Corps d'un message chiffré.
#[derive(Debug, Deserialize)]
pub struct Enveloppe {
    pub enc: String,
    #[serde(default)]
    pub sign: Option<String>,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Refus {
    #[error("charge chiffrée illisible, refusée sans toucher au flux")]
    Base64,
    #[error("charge chiffrée de {0} octets : pas un multiple de 16, refusée sans toucher au flux")]
    Taille(usize),
    #[error("signature absente")]
    SignatureAbsente,
    #[error("signature HMAC invalide")]
    SignatureInvalide,
    #[error("seq_no {0} déjà reçu dans cette session : rejeu refusé")]
    Rejeu(i64),
}

pub struct SessionLan {
    seq: u64,
    signe_sortant: [u8; 32],
    signe_entrant: [u8; 32],
    chiffreur: cbc::Encryptor<Aes256>,
    dechiffreur: cbc::Decryptor<Aes256>,
    vus: VecDeque<i64>,
}

fn mac(cle: &[u8], morceaux: &[&[u8]]) -> Hmac<Sha256> {
    let mut m = <Hmac<Sha256> as KeyInit>::new_from_slice(cle).expect("HMAC accepte toute longueur de clé");
    for morceau in morceaux {
        m.update(morceau);
    }
    m
}

/// `HMAC(K, HMAC(K, graine) ‖ graine)`
fn deriver(cle: &[u8], graine: &[u8]) -> [u8; 32] {
    let interne = mac(cle, &[graine]).finalize().into_bytes();
    mac(cle, &[&interne, graine]).finalize().into_bytes().into()
}

struct Cles {
    signature: [u8; 32],
    chiffrement: [u8; 32],
    iv: [u8; BLOC],
}

impl Cles {
    fn deriver(cle: &[u8], morceaux: [&str; 4]) -> Self {
        let derivee = |etiquette: u8| {
            let mut graine = morceaux.concat().into_bytes();
            graine.push(etiquette);
            deriver(cle, &graine)
        };
        let mut iv = [0; BLOC];
        iv.copy_from_slice(&derivee(0x32)[..BLOC]);
        Self { signature: derivee(0x30), chiffrement: derivee(0x31), iv }
    }
}

impl SessionLan {
    pub fn new(e: &Echange<'_>, role: Role) -> Self {
        let app = Cles::deriver(e.cle_lan, [e.random1, e.random2, e.time1, e.time2]);
        let dev = Cles::deriver(e.cle_lan, [e.random2, e.random1, e.time2, e.time1]);
        let (sortant, entrant) = match role {
            Role::Client => (app, dev),
            Role::Device => (dev, app),
        };
        Self {
            seq: 0,
            signe_sortant: sortant.signature,
            signe_entrant: entrant.signature,
            chiffreur: cbc::Encryptor::new(&sortant.chiffrement.into(), &sortant.iv.into()),
            dechiffreur: cbc::Decryptor::new(&entrant.chiffrement.into(), &entrant.iv.into()),
            vus: VecDeque::new(),
        }
    }

    /// Chiffre un JSON déjà sérialisé et rend le corps `{enc, sign}` à envoyer.
    pub fn encapsuler(&mut self, json: &str) -> String {
        let mut clair = format!(r#"{{"seq_no":{},"data":{json}}}"#, self.seq).into_bytes();
        self.seq += 1;
        let signature = mac(&self.signe_sortant, &[&clair]).finalize().into_bytes();
        clair.resize((clair.len() + 1).next_multiple_of(BLOC), 0);
        for morceau in clair.as_chunks_mut::<BLOC>().0 {
            let mut bloc = Array::from([0; BLOC]);
            bloc.copy_from_slice(morceau);
            self.chiffreur.encrypt_block(&mut bloc);
            morceau.copy_from_slice(&bloc);
        }
        format!(r#"{{"enc":"{}","sign":"{}"}}"#, crate::encoder_base64(&clair), crate::encoder_base64(&signature))
    }

    /// Déchiffre, authentifie, et rend le JSON intérieur `{seq_no, data}`.
    pub fn decapsuler(&mut self, enveloppe: &Enveloppe) -> Result<String, Refus> {
        let mut octets = crate::decoder_base64(&enveloppe.enc).map_err(|_| Refus::Base64)?;
        if octets.is_empty() || octets.len() % BLOC != 0 {
            return Err(Refus::Taille(octets.len()));
        }
        for morceau in octets.as_chunks_mut::<BLOC>().0 {
            let mut bloc = Array::from([0; BLOC]);
            bloc.copy_from_slice(morceau);
            self.dechiffreur.decrypt_block(&mut bloc);
            morceau.copy_from_slice(&bloc);
        }
        let fin = octets.iter().rposition(|&o| o != 0).map_or(0, |i| i + 1);
        let clair = &octets[..fin];

        let sign = enveloppe.sign.as_deref().filter(|s| !s.is_empty()).ok_or(Refus::SignatureAbsente)?;
        let recue = crate::decoder_base64(sign).map_err(|_| Refus::SignatureInvalide)?;
        // `verify_slice` compare en temps constant.
        mac(&self.signe_entrant, &[clair]).verify_slice(&recue).map_err(|_| Refus::SignatureInvalide)?;

        let texte = String::from_utf8_lossy(clair).into_owned();
        // Un ensemble de numéros vus, pas « strictement croissant » : rien ne prouve que la machine
        // numérote ainsi, et l'exiger pourrait refuser de vrais messages.
        if let Some(n) = lire_seq(&texte) {
            if self.vus.contains(&n) {
                return Err(Refus::Rejeu(n));
            }
            self.vus.push_back(n);
            if self.vus.len() > SEQ_MEMOIRE {
                self.vus.pop_front();
            }
        }
        Ok(texte)
    }
}

fn lire_seq(texte: &str) -> Option<i64> {
    serde_json::from_str::<serde_json::Value>(texte).ok()?.get("seq_no")?.as_i64()
}
