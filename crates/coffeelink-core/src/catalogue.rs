//! Ce que chaque modèle sait préparer, et où la machine range ses recettes.
//!
//! La **liste** des boissons dépend du modèle (`tables/machine-catalogs.json`) ; la **numérotation** des
//! propriétés est la même pour tous. Port de `src/lib/beverages.ts`, où l'origine de chaque nombre est
//! documentée.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::ecam::Generation;

/// Modèle supposé tant que la machine n'a pas dit le sien : l'emprunt est toujours signalé.
pub const MODELE_PAR_DEFAUT: &str = "17055";

#[derive(Debug, Deserialize)]
struct RecetteModele {
    id: u8,
    name: String,
    ingredients: Vec<u8>,
}

/// Une ligne de la table du constructeur.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Modele {
    pub product_code: String,
    pub r#type: String,
    pub n_profiles: u8,
    pub n_custom_recipes: u8,
    pub support: String,
    #[serde(skip_serializing)]
    recipes: Vec<RecetteModele>,
    #[serde(flatten)]
    pub autres: Map<String, Value>,
}

#[derive(Deserialize)]
struct Table<T> {
    #[serde(rename = "tableVersion")]
    version: Value,
    models: BTreeMap<String, T>,
}

static CATALOGUES: LazyLock<Table<Modele>> = LazyLock::new(|| {
    #[expect(clippy::expect_used, reason = "table compilée dans le programme, et relue par les tests")]
    serde_json::from_str(include_str!("tables/machine-catalogs.json")).expect("table des catalogues lisible")
});

static MODELES: LazyLock<Table<Value>> = LazyLock::new(|| {
    #[expect(clippy::expect_used, reason = "table compilée dans le programme, et relue par les tests")]
    serde_json::from_str(include_str!("tables/machine-models.json")).expect("table des modèles lisible")
});

/// La fiche d'un modèle connecté, qu'on sache ou non le piloter.
pub fn fiche(cle: &str) -> Option<&'static Value> {
    MODELES.models.get(cle)
}

/// La génération d'un modèle, par la règle de l'application officielle : son identifiant contient
/// « striker ». Un modèle inconnu passe pour classique, comme celui par défaut.
pub fn generation(cle: &str) -> Generation {
    let identifiant = fiche(cle).and_then(|f| f["appModelId"].as_str()).unwrap_or_default();
    if identifiant.to_ascii_lowercase().contains("striker") { Generation::Striker } else { Generation::Classic }
}

/// Version de la table des modèles, et leur nombre.
pub fn table_des_modeles() -> (&'static Value, usize) {
    (&MODELES.version, MODELES.models.len())
}

/// Titres des rayons, dans leur ordre d'affichage.
pub const CATEGORIES: [(&str, &str); 5] = [
    ("cafe", "Cafés"),
    ("lait", "Boissons lactées"),
    ("autre", "Eau chaude & thé"),
    ("froid", "Froid / to-go"),
    ("perso", "Personnalisées"),
];

/// Identifiant, libellé, nom dans les propriétés, catégorie.
const LIBELLES: [(u8, &str, &str, &str); 28] = [
    (1, "Espresso", "espresso", "cafe"),
    (2, "Café", "regular", "cafe"),
    (3, "Café long", "long_coffee", "cafe"),
    (4, "Espresso ×2", "2x_espresso", "cafe"),
    (5, "Doppio+", "doppio", "cafe"),
    (6, "Americano", "americano", "cafe"),
    (7, "Cappuccino", "cappuccino", "lait"),
    (8, "Latte macchiato", "latte_macchiato", "lait"),
    (9, "Caffelatte", "caffelatte", "lait"),
    (10, "Flat white", "flat_white", "lait"),
    (11, "Espresso macchiato", "espr_macchiato", "lait"),
    (12, "Lait chaud", "hot_milk", "lait"),
    (13, "Cappuccino doppio+", "capp_doppio", "lait"),
    (15, "Cappuccino inversé", "capp_reverse", "lait"),
    (16, "Eau chaude", "hot_water", "autre"),
    (22, "Thé", "tea", "autre"),
    (23, "Verseuse", "coffee_pot", "cafe"),
    (24, "Cortado", "cortado", "lait"),
    (25, "Long black", "long_black", "cafe"),
    (26, "Mug de voyage", "mug_to_go", "froid"),
    (27, "Brew over ice", "brew_over_ice", "froid"),
    (200, "Espresso Bean Adapt", GRAINS, "perso"),
    (230, "Recette perso 1", "cstm_recipe_01", "perso"),
    (231, "Recette perso 2", "cstm_recipe_02", "perso"),
    (232, "Recette perso 3", "cstm_recipe_03", "perso"),
    (233, "Recette perso 4", "cstm_recipe_04", "perso"),
    (234, "Recette perso 5", "cstm_recipe_05", "perso"),
    (235, "Recette perso 6", "cstm_recipe_06", "perso"),
];

/// Libellé et nom d'une boisson connue, même si aucun modèle en service ne la prépare.
pub fn libelle(id: u8) -> Option<(&'static str, &'static str)> {
    LIBELLES.iter().find(|(connue, ..)| *connue == id).map(|&(_, libelle, slug, _)| (libelle, slug))
}

/// La boisson préparée avec la configuration de grains active.
const GRAINS: &str = "bs_recipe_01";

/// Le rang d'une boisson dans la numérotation des propriétés est sa place ici, à partir de 1.
const CRENEAUX: [&str; 21] = [
    "espresso",
    "regular",
    "long_coffee",
    "2x_espresso",
    "doppio",
    "americano",
    "cappuccino",
    "latte_macchiato",
    "caffelatte",
    "flat_white",
    "espr_macchiato",
    "hot_milk",
    "capp_doppio",
    "capp_reverse",
    "hot_water",
    "tea",
    "coffee_pot",
    "cortado",
    "long_black",
    "mug_to_go",
    "brew_over_ice",
];

enum Place {
    Standard(usize),
    Grains,
    Perso(usize),
}

fn place(slug: &str) -> Option<Place> {
    if slug == GRAINS {
        return Some(Place::Grains);
    }
    if let Some(n) = slug.strip_prefix("cstm_recipe_0") {
        return n.parse().ok().map(Place::Perso);
    }
    CRENEAUX.iter().position(|s| *s == slug).map(|i| Place::Standard(i + 1))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Boisson {
    pub id: u8,
    /// Nom d'usine, en anglais.
    pub factory_name: &'static str,
    pub label: &'static str,
    pub slug: String,
    pub category: &'static str,
    /// Identifiants des paramètres qu'elle accepte.
    pub ingredients: &'static [u8],
    pub milk: bool,
    /// Aucune propriété connue ne la décrit : elle est listée, pas lisible.
    pub unaddressable: bool,
}

impl Boisson {
    /// Propriété de ses bornes (trame `0xB0`).
    pub fn propriete_bornes(&self) -> Option<String> {
        Some(match place(&self.slug)? {
            Place::Standard(n) => format!("d{n:03}_rec_{}", self.slug),
            Place::Grains => "d022_beansystem_1".into(),
            Place::Perso(n) => format!("d{:03}_rec_custom_{n}", 27 + n),
        })
    }

    /// Propriété de sa recette dans un profil (trame `0xA6`).
    pub fn propriete_valeurs(&self, profil: u8) -> Option<String> {
        let avant = usize::from(profil.max(1) - 1);
        let numero = match place(&self.slug)? {
            Place::Standard(n) => 38 + n + avant * 21,
            Place::Grains => 160 + avant * 6,
            Place::Perso(n) => 199 + n + avant * 6,
        };
        let rec = if matches!(place(&self.slug), Some(Place::Standard(_))) { "rec_" } else { "" };
        Some(format!("d{numero:03}_{}_{rec}{}", avant + 1, self.slug))
    }

    /// L'emplacement personnel (1 à 6) qu'elle occupe.
    pub fn emplacement(&self) -> Option<usize> {
        match place(&self.slug) {
            Some(Place::Perso(n)) => Some(n),
            _ => None,
        }
    }
}

pub struct Catalogue {
    /// Clé du modèle réellement utilisé.
    pub cle: &'static str,
    /// Le modèle demandé est inconnu ou sans recette : celui par défaut le remplace.
    pub repli: bool,
    pub modele: &'static Modele,
    pub boissons: Vec<Boisson>,
}

impl Catalogue {
    pub fn boisson(&self, id: u8) -> Option<&Boisson> {
        self.boissons.iter().find(|b| b.id == id)
    }
}

/// Le catalogue d'un modèle, désigné par les cinq derniers chiffres de son code produit.
pub fn catalogue(cle: Option<&str>) -> Catalogue {
    let table = &CATALOGUES.models;
    let demande = cle.and_then(|c| table.get_key_value(c)).filter(|(_, m)| !m.recipes.is_empty());
    let (cle, modele) = demande.unwrap_or_else(|| {
        #[expect(clippy::expect_used, reason = "présent dans la table compilée, et vérifié par les tests")]
        table.get_key_value(MODELE_PAR_DEFAUT).expect("modèle par défaut dans la table")
    });
    let boissons = modele.recipes.iter().map(|r| {
        let connue = LIBELLES.iter().find(|(id, ..)| *id == r.id);
        let (label, slug, category) =
            connue.map_or((r.name.as_str(), format!("id_{}", r.id), "perso"), |&(_, l, s, c)| (l, s.to_owned(), c));
        Boisson {
            id: r.id,
            factory_name: &r.name,
            label,
            unaddressable: place(&slug).is_none(),
            slug,
            category,
            ingredients: &r.ingredients,
            milk: r.ingredients.contains(&9),
        }
    });
    Catalogue { cle, repli: demande.is_none(), modele, boissons: boissons.collect() }
}

/// Un paramètre de recette, tel que l'API le décrit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Info {
    pub id: u8,
    pub name: String,
    pub label: String,
    pub unit: &'static str,
    /// Pour grouper l'affichage, jamais pour masquer : `user`, `advanced` ou `maint`.
    pub kind: &'static str,
}

const PARAMETRES: [(u8, &str, &str, &str, &str); 36] = [
    (0, "TEMP", "Température café", "niveau", "user"),
    (1, "COFFEE", "Café", "ml", "user"),
    (2, "TASTE", "Arôme", "niveau", "user"),
    (3, "GRANULOMETRY", "Mouture", "niveau", "user"),
    (4, "BLEND", "Mélange", "", "advanced"),
    (5, "INFUSION_SPEED", "Vitesse d'infusion", "", "user"),
    (6, "PREINFUSIONE", "Pré-infusion", "", "user"),
    (7, "CREMA", "Crema", "", "user"),
    (8, "DUExPER", "2 tasses", "", "user"),
    (9, "MILK", "Lait", "ml", "user"),
    (10, "MILK_TEMP", "Température lait", "niveau", "user"),
    (11, "MILK_FROTH", "Mousse de lait", "niveau", "user"),
    (12, "INVERSION", "Ordre lait/café", "", "user"),
    (13, "THE_TEMP", "Température thé", "niveau", "user"),
    (14, "THE_PROFILE", "Profil thé", "", "user"),
    (15, "HOT_WATER", "Eau chaude", "ml", "user"),
    (16, "MIX_VELOCITY", "Vitesse de mélange", "", "user"),
    (17, "MIX_DURATION", "Durée de mélange", "", "user"),
    (18, "DENSITY_MULTI_BEVERAGE", "Densité multi-boisson", "", "advanced"),
    (19, "TEMP_MULTI_BEVERAGE", "Température multi-boisson", "", "advanced"),
    (20, "DECALC_TYPE", "Type de détartrage", "", "maint"),
    (21, "TEMP_RISCIACQUO", "Température de rinçage", "", "maint"),
    (22, "WATER_RISCIACQUO", "Eau de rinçage", "", "maint"),
    (23, "CLEAN_TYPE", "Type de nettoyage", "", "maint"),
    (24, "PROGRAMABLE", "Programmable", "", "advanced"),
    (25, "VISIBLE", "Visible", "", "advanced"),
    (26, "VISIBLE_IN_PROGRAMMING", "Visible en programmation", "", "advanced"),
    (27, "INDEX_LENGTH", "Index de calibre", "", "advanced"),
    (28, "ACCESSORIO", "Accessoire", "", "user"),
    (30, "PROG_TIME", "Programmation horaire", "", "advanced"),
    (31, "ICED", "Glacé", "", "user"),
    (32, "MUG_SIZE", "Taille du mug", "", "user"),
    (33, "MUG_ADJUST", "Ajustement mug", "", "advanced"),
    (37, "NUM_ICE_CUBES", "Glaçons", "", "user"),
    (38, "INTENSITY", "Intensité", "niveau", "user"),
    (39, "RINSE", "Rinçage", "", "maint"),
];

pub fn info(id: u8) -> Info {
    match PARAMETRES.iter().find(|(p, ..)| *p == id) {
        Some(&(_, name, label, unit, kind)) => Info { id, name: name.into(), label: label.into(), unit, kind },
        None => Info { id, name: id.to_string(), label: format!("Paramètre {id}"), unit: "", kind: "advanced" },
    }
}
