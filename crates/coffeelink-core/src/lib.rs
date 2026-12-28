//! Protocole des machines De'Longhi ECAM en mode LAN Ayla.

pub mod boisson;
pub mod catalogue;
pub mod compteurs;
pub mod ecam;
pub mod grains;
pub mod monitor;
pub mod parametres;
pub mod photo;
pub mod profils;
pub mod recettes;
pub mod reglages;
pub mod session;
pub mod sommes;
pub mod taches;
pub mod transfert;

use base64::Engine as _;
use base64::alphabet::STANDARD;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};

const BASE64: GeneralPurpose = GeneralPurpose::new(
    &STANDARD,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

/// Décode du base64 venu de la machine. Les sauts de ligne sont tolérés, comme par `Buffer.from`.
fn decoder_base64(texte: &str) -> Result<Vec<u8>, base64::DecodeError> {
    let compact: String = texte.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    BASE64.decode(compact)
}

fn encoder_base64(octets: &[u8]) -> String {
    BASE64.encode(octets)
}
