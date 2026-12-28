//! Les compteurs que la machine publie sous un nom, et le sens de ceux qui n'ont qu'un numéro.
//!
//! Port de `src/lib/compteurs.ts` et des tables de `server.ts`, où l'origine de chaque nom est
//! documentée. La machine compte par famille de boissons : ne jamais présenter l'un de ces nombres
//! comme un nombre d'espressos.

use serde::Serialize;
use serde_json::{Map, Value};

/// D'où vient un nom : du programme de l'application, ou d'un relevé fait sur une autre machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Apk,
    Eletta,
}

/// Un total depuis toujours, ou l'état présent de l'entretien. Pour grouper l'affichage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Famille {
    Usage,
    Entretien,
}

/// Ce que compte une propriété.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sujet {
    /// Désigné par une clé, que l'interface traduit.
    Cle(&'static str),
    /// Une boisson du catalogue.
    Boisson(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Compteur {
    pub propriete: &'static str,
    pub sujet: Sujet,
    pub source: Source,
    pub famille: Famille,
    pub diviseur: Option<u32>,
    pub unite: Option<&'static str>,
}

const fn compteur(propriete: &'static str, sujet: Sujet, source: Source, famille: Famille) -> Compteur {
    Compteur { propriete, sujet, source, famille, diviseur: None, unite: None }
}

/// La machine compte l'eau par demi-millilitre.
const DEMI_MILLILITRES: u32 = 2000;

use Famille::{Entretien, Usage};
use Source::{Apk, Eletta};
use Sujet::{Boisson, Cle};

/// Ceux de l'application d'abord : une lecture interrompue aura ramené le plus utile.
pub const COMPTEURS: [Compteur; 40] = [
    compteur("d700_tot_bev_b", Cle("beverageBlack"), Apk, Usage),
    compteur("d701_tot_bev_b", Cle("beverageBlack"), Apk, Usage),
    compteur("d701_tot_bev_bw", Cle("beverageHotMilk"), Apk, Usage),
    compteur("d702_tot_bev_other", Cle("bevOther"), Apk, Usage),
    compteur("d703_tot_bev_w", Cle("bevWater"), Apk, Usage),
    compteur("d719_id22_tea", Boisson(22), Apk, Usage),
    compteur("d731_tot_mug_hot", Cle("mugHot"), Apk, Usage),
    compteur("d732_tot_mug_cold", Cle("mugCold"), Apk, Usage),
    compteur("d733_tot_bev_counters", Cle("bevCounters"), Apk, Usage),
    Compteur {
        diviseur: Some(DEMI_MILLILITRES),
        unite: Some("L"),
        ..compteur("d553_water_tot_qty", Cle("waterLitres"), Apk, Usage)
    },
    compteur("d552_cnt_calc_tot", Cle("descales"), Apk, Usage),
    compteur("d554_cnt_filter_tot", Cle("filters"), Apk, Usage),
    compteur("d557_milk_cln_cnt", Cle("milkCleans"), Apk, Usage),
    // Un volume, mais rien n'établit son unité : il reste brut.
    compteur("d550_water_calc_qty", Cle("waterSinceDescale"), Apk, Entretien),
    compteur("d704_tot_bev_espressi", Cle("espressi"), Eletta, Usage),
    compteur("d735_iced_bev", Cle("icedBev"), Eletta, Usage),
    compteur("d736_mug_bev", Cle("mugBev"), Eletta, Usage),
    compteur("d737_mug_iced_bev", Cle("mugIcedBev"), Eletta, Usage),
    compteur("d738_cold_brew_bev", Cle("coldBrewBev"), Eletta, Usage),
    compteur("d705_tot_id1_espr", Boisson(1), Eletta, Usage),
    compteur("d706_tot_id2_coffee", Boisson(2), Eletta, Usage),
    compteur("d707_tot_id3_long", Boisson(3), Eletta, Usage),
    compteur("d708_tot_id5_doppio_p", Boisson(5), Eletta, Usage),
    compteur("d709_id6_americano", Boisson(6), Eletta, Usage),
    compteur("d710_tot_id7_capp", Boisson(7), Eletta, Usage),
    compteur("d711_id8_lattmacc", Boisson(8), Eletta, Usage),
    compteur("d712_id9_cafflatt", Boisson(9), Eletta, Usage),
    compteur("d713_id10_flatwhite", Boisson(10), Eletta, Usage),
    compteur("d714_id11_esprmacc", Boisson(11), Eletta, Usage),
    compteur("d715_id12_hotmilk", Boisson(12), Eletta, Usage),
    compteur("d716_id13_cappdoppio_p", Boisson(13), Eletta, Usage),
    compteur("d717_id15_caprev", Boisson(15), Eletta, Usage),
    compteur("d718_id16_hotwater", Boisson(16), Eletta, Usage),
    compteur("d720_tot_id23_coffee_pot", Boisson(23), Eletta, Usage),
    compteur("d730_tot_id27_brew_over_ice", Boisson(27), Eletta, Usage),
    compteur("d551_cnt_coffee_fondi", Cle("grounds"), Eletta, Entretien),
    compteur("d555_water_filter_qty", Cle("waterSinceFilter"), Eletta, Entretien),
    compteur("d556_water_hardness", Cle("waterHardness"), Eletta, Entretien),
    compteur("d825_descale_status", Cle("descaleStatus"), Eletta, Entretien),
    Compteur { unite: Some("%"), ..compteur("d512_percentage_to_deca", Cle("percentToDescale"), Eletta, Entretien) },
];

/// Nom exact, jamais un motif.
pub fn nomme(propriete: &str) -> Option<&'static Compteur> {
    COMPTEURS.iter().find(|c| c.propriete == propriete)
}

/// Les noms à demander pour une portée : `app`, ceux de l'application ; `tous`, ceux des relevés en plus.
pub fn portee(nom: &str) -> Option<Vec<&'static str>> {
    let toutes = match nom {
        "app" => false,
        "tous" => true,
        _ => return None,
    };
    Some(COMPTEURS.iter().filter(|c| toutes || c.source == Apk).map(|c| c.propriete).collect())
}

/// Convertit une valeur brute, au dixième : à l'unité, l'eau d'une dizaine de tasses disparaîtrait.
#[expect(clippy::cast_precision_loss, reason = "un compteur tient largement dans 53 bits")]
pub fn convertir(brut: i64, diviseur: Option<u32>) -> f64 {
    let brut = brut as f64;
    diviseur.map_or(brut, |d| (brut / f64::from(d) * 10.0 + 0.5).floor() / 10.0)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lecture {
    pub valeur: i64,
    /// Certaines machines détaillent un total : le détail est gardé tel quel.
    pub detail: Option<Map<String, Value>>,
}

/// Au-delà, un nombre n'est plus exact en JSON.
const ENTIER_MAX: i64 = (1 << 53) - 1;

/// La valeur d'un compteur. `None` si ce n'est pas un nombre : zéro ressemblerait à une remise à zéro.
pub fn lire(valeur: &str) -> Option<Lecture> {
    let valeur = valeur.trim();
    if !valeur.starts_with('{') {
        return entier(valeur).map(|valeur| Lecture { valeur, detail: None });
    }
    let detail: Map<String, Value> = serde_json::from_str(valeur).ok()?;
    let nombres: Vec<i64> = detail
        .values()
        .filter_map(|v| match v {
            Value::Number(n) => entier(&n.to_string()).or_else(|| entier(n.to_string().strip_suffix(".0")?)),
            Value::String(texte) => entier(texte.trim()),
            _ => None,
        })
        .collect();
    if nombres.is_empty() {
        return None;
    }
    let total = nombres.into_iter().try_fold(0_i64, i64::checked_add)?;
    Some(Lecture { valeur: total, detail: Some(detail) })
}

fn entier(texte: &str) -> Option<i64> {
    let chiffres = texte.strip_prefix('-').unwrap_or(texte);
    if chiffres.is_empty() || !chiffres.bytes().all(|o| o.is_ascii_digit()) {
        return None;
    }
    texte.parse().ok().filter(|n| (-ENTIER_MAX..=ENTIER_MAX).contains(n))
}

/// Un compteur numéroté dont le sens est établi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sens {
    pub id: u16,
    pub cle: &'static str,
    pub diviseur: Option<u32>,
}

const fn sens(id: u16, cle: &'static str) -> Sens {
    Sens { id, cle, diviseur: None }
}

/// Les seuls compteurs de `0xA2` dont on connaît le sens. Les autres restent des numéros.
pub const CONNUS: [Sens; 10] = [
    sens(105, "descales"),
    Sens { diviseur: Some(DEMI_MILLILITRES), ..sens(106, "waterLitres") },
    sens(108, "filters"),
    sens(115, "milkCleans"),
    sens(3000, "beverageBlack"),
    sens(3001, "beverageHotMilk"),
    sens(3003, "beverageHotMilkExtra"),
    sens(3017, "beverageColdMilk"),
    sens(3021, "choco"),
    sens(3025, "tea"),
];

/// Clé et unité d'un mot de la synchronisation des grains, d'après son numéro de paramètre.
pub fn sens_du_mot(id: u16) -> Option<(&'static str, Option<&'static str>)> {
    match id {
        502 => Some(("flowMs", Some("ms"))),
        504 => Some(("beanIndex", None)),
        505 => Some(("espressosSinceWrite", None)),
        _ => None,
    }
}
