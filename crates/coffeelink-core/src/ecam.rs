//! Trames ECAM : CRC, contrôle d'intégrité et assemblage.
//!
//! Le seul constructeur d'ici est la demande du monitor (`0x75`), sans effet de bord. Les autres
//! trames sont dans le module de leur sujet.

use std::fmt::Write as _;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum TrameInvalide {
    #[error("base64 illisible")]
    Base64,
    #[error("trame tronquée ({recus} octets reçus, {annonces} annoncés)")]
    Tronquee { recus: usize, annonces: usize },
    #[error("trame corrompue (CRC lu {lu:04x}, calculé {calcule:04x})")]
    Corrompue { lu: u16, calcule: u16 },
    #[error("trame trop courte ({0} octets)")]
    TropCourte(usize),
}

/// Famille de la machine : elle décide du nom de la propriété qui reçoit nos demandes.
///
/// Se tromper ne produit aucune erreur : la machine ignore une propriété qu'elle ne connaît pas.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Generation {
    #[default]
    Classic,
    Striker,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("génération inconnue : attendu `classic` ou `striker`")]
pub struct GenerationInconnue;

impl std::str::FromStr for Generation {
    type Err = GenerationInconnue;

    fn from_str(texte: &str) -> Result<Self, Self::Err> {
        match texte.trim().to_ascii_lowercase().as_str() {
            "classic" => Ok(Self::Classic),
            "striker" => Ok(Self::Striker),
            _ => Err(GenerationInconnue),
        }
    }
}

impl Generation {
    pub const fn propriete_demande(self) -> &'static str {
        match self {
            Self::Classic => "data_request",
            Self::Striker => "app_data_request",
        }
    }
}

/// Vrai pour la propriété d'état des deux générations : `d302_monitor` et `d302_monitor_machine`.
pub fn est_monitor(propriete: &str) -> bool {
    propriete.starts_with("d302_monitor")
}

/// CRC-CCITT, init `0x1D0F`, sur la trame privée de ses deux derniers octets.
pub fn crc(trame: &[u8]) -> u16 {
    let donnees = &trame[..trame.len().saturating_sub(2)];
    donnees.iter().fold(0x1d0f_u16, |c, &octet| {
        let a = c.rotate_left(8) ^ u16::from(octet);
        let x = a ^ ((a & 0xff) >> 4);
        let y = x ^ (x << 12);
        y ^ ((y & 0xff) << 5)
    })
}

/// Rend la trame réduite à sa longueur annoncée, une fois son CRC vérifié.
///
/// Sans ce contrôle, une trame abîmée donne des valeurs plausibles et fausses.
pub fn trame_entiere(octets: &[u8]) -> Result<&[u8], TrameInvalide> {
    let annonces = octets.get(1).map_or(1, |&len| usize::from(len) + 1);
    if octets.len() < 4 || annonces < 4 || octets.len() < annonces {
        return Err(TrameInvalide::Tronquee { recus: octets.len(), annonces });
    }
    let trame = &octets[..annonces];
    let lu = u16::from_be_bytes([trame[annonces - 2], trame[annonces - 1]]);
    let calcule = crc(trame);
    if lu != calcule {
        return Err(TrameInvalide::Corrompue { lu, calcule });
    }
    Ok(trame)
}

/// Pose le CRC dans les deux derniers octets.
pub(crate) fn sceller<const N: usize>(mut trame: [u8; N]) -> [u8; N] {
    let [haut, bas] = crc(&trame).to_be_bytes();
    trame[N - 2] = haut;
    trame[N - 1] = bas;
    trame
}

/// Commande de la demande d'état.
pub const MONITOR: u8 = 0x75;

/// L'octet de commande d'une réponse, sans la valider. `None` si ce n'est pas une trame.
pub fn commande(valeur: &str) -> Option<u8> {
    crate::decoder_base64(valeur).ok()?.get(2).copied()
}

/// Tous les octets d'une réponse, sans rien interpréter. `None` si ce n'est pas du base64.
pub fn brut(valeur: &str) -> Option<String> {
    crate::decoder_base64(valeur).ok().map(|octets| hexa(&octets))
}

/// Demande du monitor (`0x75`). La machine y répond par sa propriété d'état, pas par `data_response`.
pub fn demande_monitor() -> [u8; 6] {
    demande_mode(MONITOR)
}

/// Les trois formes de la demande d'état : seule la troisième sert, les deux autres sont pour le diagnostic.
pub const MODES_MONITOR: [u8; 3] = [0x60, 0x70, MONITOR];

/// Une demande d'état sous l'une de ces formes. Sans effet de bord connu.
pub fn demande_mode(commande: u8) -> [u8; 6] {
    sceller([0x0d, 0x05, commande, 0x0f, 0, 0])
}

/// Valeur d'un datapoint : la trame suivie de l'instant en secondes sur quatre octets, en base64.
pub fn valeur_datapoint(trame: &[u8], secondes: u32) -> String {
    let mut octets = trame.to_vec();
    octets.extend(secondes.to_be_bytes());
    crate::encoder_base64(&octets)
}

/// Les octets d'une réponse, jusqu'à la fin qu'elle annonce. `None` si ce n'est pas une trame.
///
/// Sans contrôle d'intégrité : c'est de quoi la montrer, jamais de quoi la croire.
pub fn octets_bruts(valeur: &str) -> Option<Vec<u8>> {
    let mut octets = crate::decoder_base64(valeur).ok()?;
    let (Some(0xd0 | 0x0d), Some(&annonce)) = (octets.first(), octets.get(1)) else { return None };
    octets.truncate(usize::from(annonce) + 1);
    (octets.len() >= 3).then_some(octets)
}

pub fn hexa(octets: &[u8]) -> String {
    let mut texte = String::with_capacity(octets.len() * 3);
    for (i, octet) in octets.iter().enumerate() {
        let espace = if i == 0 { "" } else { " " };
        let _ = write!(texte, "{espace}{octet:02x}");
    }
    texte
}
