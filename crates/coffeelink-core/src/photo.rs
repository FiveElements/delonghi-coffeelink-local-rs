//! La photo d'un paquet de café : ce qu'on accepte de ranger.

use base64::Engine as _;
use base64::alphabet::STANDARD;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};

/// Plafond en octets décodés. L'interface en produit une vingtaine de kio.
pub const TAILLE_MAX: usize = 512 * 1024;
const TYPES: [&str; 3] = ["image/webp", "image/jpeg", "image/png"];

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refus {
    #[error("image illisible : une data URL base64 est attendue")]
    Forme,
    #[error("type d'image refusé ({0}) — attendu {types}", types = TYPES.join(", "))]
    Type(String),
    #[error("image illisible : base64 invalide")]
    Base64,
    #[error("image vide")]
    Vide,
    #[error("image trop lourde ({kio} kio, maximum {max} kio)", kio = (.0 + 512) / 1024, max = TAILLE_MAX / 1024)]
    TropLourde(usize),
    #[error("ces octets ne sont pas du {0}")]
    Contenu(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Photo {
    pub mime: &'static str,
    pub octets: Vec<u8>,
}

/// Décode une data URL. Le type annoncé doit être celui que montrent les octets.
pub fn decoder(data_url: &str) -> Result<Photo, Refus> {
    let (annonce, base64) = data_url
        .trim()
        .split_at_checked(5)
        .filter(|(debut, _)| debut.eq_ignore_ascii_case("data:"))
        .and_then(|(_, suite)| suite.split_once(','))
        .ok_or(Refus::Forme)?;
    let annonce = annonce.to_ascii_lowercase();
    let mime = annonce.strip_suffix(";base64").filter(|m| est_un_type(m)).ok_or(Refus::Forme)?;
    let mime = TYPES.into_iter().find(|t| *t == mime).ok_or_else(|| Refus::Type(mime.into()))?;
    let octets = atob(base64).ok_or(Refus::Base64)?;
    if octets.is_empty() {
        return Err(Refus::Vide);
    }
    if octets.len() > TAILLE_MAX {
        return Err(Refus::TropLourde(octets.len()));
    }
    if type_par_octets(&octets) != Some(mime) {
        return Err(Refus::Contenu(mime));
    }
    Ok(Photo { mime, octets })
}

fn est_un_type(texte: &str) -> bool {
    texte.split_once('/').is_some_and(|(famille, sorte)| {
        !famille.is_empty()
            && famille.bytes().all(|o| o.is_ascii_lowercase())
            && !sorte.is_empty()
            && sorte.bytes().all(|o| o.is_ascii_lowercase() || o.is_ascii_digit() || b".+-".contains(&o))
    })
}

/// Comme la fonction du même nom des navigateurs.
fn atob(texte: &str) -> Option<Vec<u8>> {
    const MOTEUR: GeneralPurpose = GeneralPurpose::new(
        &STANDARD,
        GeneralPurposeConfig::new()
            .with_decode_padding_mode(DecodePaddingMode::RequireNone)
            .with_decode_allow_trailing_bits(true),
    );
    let compact: String = texte.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    let sans_fin = if compact.len().is_multiple_of(4) {
        let une = compact.strip_suffix('=').unwrap_or(&compact);
        une.strip_suffix('=').unwrap_or(une)
    } else {
        &compact
    };
    MOTEUR.decode(sans_fin).ok()
}

/// Le type d'après les octets magiques.
fn type_par_octets(octets: &[u8]) -> Option<&'static str> {
    match octets {
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, ..] => Some("image/png"),
        // Quatre octets de taille séparent les deux mots : `RIFF` seul désignerait aussi un WAV.
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ => None,
    }
}
