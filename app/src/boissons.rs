//! Ce que la base sait des boissons d'une machine, à la forme que l'API rend.
//!
//! Rien ici n'interroge la machine : une donnée jamais lue vaut `null`, elle ne s'invente pas.

use std::collections::BTreeMap;

use coffeelink_core::boisson::{Action, Refus, Reglage, composable, verifier};
use coffeelink_core::catalogue::{Boisson, CATEGORIES, Catalogue, catalogue, fiche, table_des_modeles};
use coffeelink_core::recettes::{self, Borne, NOMS_PROFILS, NOMS_RECETTES, SERIE};
use coffeelink_store::{Base, Objet, Profil, Recette, Result};
use serde_json::{Map, Value, json};

/// La boisson préparée avec la configuration de grains active.
const BEAN_ADAPT: u8 = 200;
/// La propriété qui dit quelle configuration de grains est sélectionnée.
const GRAIN_CHOISI: &str = "d260_beansystem_sync_par";

pub struct Lu {
    props: BTreeMap<String, Value>,
    /// Identifiant → valeur et date.
    compteurs: BTreeMap<i64, (i64, i64)>,
    grains: Vec<Profil>,
    importe: Option<i64>,
    modele: Option<Objet>,
    profil_actif: Option<Objet>,
    pub catalogue: Catalogue,
}

struct Nom {
    nom: Option<String>,
    icone: Value,
    propriete: String,
}

impl Lu {
    pub fn charger(base: &Base, machine: &str) -> Result<Self> {
        let donnees = base.machine(machine);
        let props = donnees.proprietes()?.into_iter().map(|p| {
            let mut data = p.data;
            data.insert("at".into(), p.at.into());
            data.insert("kind".into(), p.genre.into());
            (p.nom, Value::Object(data))
        });
        let modele: Option<Objet> = donnees.meta("model")?;
        Ok(Self {
            props: props.collect(),
            compteurs: donnees.statistiques()?.into_iter().map(|s| (s.id, (s.valeur, s.at))).collect(),
            grains: donnees.profils()?,
            importe: donnees.meta("importedAt")?,
            catalogue: catalogue(modele.as_ref().and_then(|m| m.get("key")?.as_str())),
            modele,
            profil_actif: donnees.meta("activeProfile")?,
        })
    }

    pub fn profils(&self) -> u8 {
        self.catalogue.modele.n_profiles
    }

    /// Le dernier profil imposé à la machine, ou le premier.
    pub fn profil_actif(&self) -> u8 {
        let actif = self.profil_actif.as_ref().and_then(|p| u8::try_from(p.get("id")?.as_u64()?).ok());
        actif.filter(|p| (1..=self.profils()).contains(p)).unwrap_or(1)
    }

    fn propriete(&self, nom: Option<&str>) -> Value {
        nom.and_then(|n| self.props.get(n)).cloned().unwrap_or_default()
    }

    /// Les noms lus d'une famille, par numéro. Le premier qui n'est pas vide l'emporte.
    fn noms(&self, famille: &str) -> BTreeMap<u64, Nom> {
        let mut noms = BTreeMap::<u64, Nom>::new();
        for (propriete, data) in self.props.iter().filter(|(_, d)| d["kind"] == famille) {
            let premier = data["first"].as_u64().unwrap_or(1);
            for (numero, entree) in (premier..).zip(data["entries"].as_array().into_iter().flatten()) {
                let nom = entree["name"].as_str().filter(|n| !n.is_empty()).map(str::to_owned);
                if noms.get(&numero).is_none_or(|n| n.nom.is_none()) {
                    noms.insert(numero, Nom { nom, icone: entree["icon"].clone(), propriete: propriete.clone() });
                }
            }
        }
        noms
    }

    /// Le nom donné à une boisson sur la machine l'emporte sur celui du catalogue.
    pub fn nom(&self, boisson: &Boisson) -> String {
        nom_saisi(&self.noms("customNames"), boisson)
            .and_then(|(_, n)| n.nom.clone())
            .unwrap_or_else(|| boisson.label.to_owned())
    }

    fn bornes(&self, boisson: &Boisson) -> Option<Vec<Borne>> {
        let lue = self.props.get(&boisson.propriete_bornes()?)?.as_object()?;
        recettes::bornes_rangees(lue)
    }

    /// Contrôle une demande de préparation contre ce que la machine a déclaré.
    pub fn verifier(&self, boisson: &Boisson, profil: u8, reglages: &[Reglage]) -> std::result::Result<(), Refus> {
        verifier(boisson, profil, self.profils(), self.bornes(boisson).as_deref(), reglages)
    }

    pub fn action(&self, boisson: &Boisson, reglages: &[Reglage]) -> Action {
        Action::de_preparation(boisson, self.bornes(boisson).as_deref(), reglages)
    }

    /// Les propriétés qui décrivent ces boissons dans un profil. Toutes, si aucune n'est désignée.
    pub fn proprietes(&self, ids: Option<&[u8]>, profil: u8, bornes: bool, valeurs: bool) -> Vec<String> {
        let voulues = self.catalogue.boissons.iter().filter(|b| ids.is_none_or(|ids| ids.contains(&b.id)));
        voulues
            .flat_map(|b| {
                let limites = b.propriete_bornes().filter(|_| bornes);
                limites.into_iter().chain(b.propriete_valeurs(profil).filter(|_| valeurs))
            })
            .collect()
    }

    /// La machine compte par famille de boissons, jamais par tasse.
    fn compteur(&self, boisson: &Boisson) -> Value {
        let (id, famille) = match boisson.id {
            22 => (3025, "tea"),
            16 | 26 => return Value::Null,
            _ if boisson.milk => (3001, "beverageHotMilk"),
            _ => (3000, "beverageBlack"),
        };
        self.compteurs.get(&id).map_or(
            Value::Null,
            |(valeur, at)| json!({ "id": id, "value": valeur, "at": at, "category": famille, "scope": "category" }),
        )
    }

    /// Deux lectures désignent le grain actif ; leur désaccord est dit, jamais tranché.
    fn grain_actif(&self) -> Value {
        let synchro = self.props.get(GRAIN_CHOISI);
        let rapide = synchro.and_then(|s| s["selected"].as_i64()).filter(|i| *i >= 1);
        let actif = self.grains.iter().find(|g| g.index >= 1 && g.data.get("active") == Some(&Value::Bool(true)));
        let Some(index) = rapide.or(actif.map(|g| g.index)) else { return Value::Null };
        let champ = |cle: &str| self.grains.iter().find(|g| g.index == index).and_then(|g| g.data.get(cle)).cloned();
        let desaccord = actif.filter(|a| rapide.is_some_and(|r| r != a.index)).map(
            |a| json!({ "sync": rapide, "syncAt": synchro.map(|s| s["at"].clone()), "flag": a.index, "flagAt": a.at }),
        );
        json!({
            "index": index, "name": champ("name"), "grinder": champ("grinder"),
            "temperature": champ("temperature"), "aroma": champ("aroma"),
            "source": if rapide.is_some() { "sync" } else { "flag" }, "disagree": desaccord,
        })
    }

    fn vue_boisson(&self, boisson: &Boisson, profil: u8, noms: &BTreeMap<u64, Nom>) -> Value {
        let (bornes, valeurs) = (boisson.propriete_bornes(), boisson.propriete_valeurs(profil));
        let saisi = nom_saisi(noms, boisson);
        let nom = saisi.and_then(|(_, n)| n.nom.as_deref());
        let mut vue = json!(boisson);
        vue["label"] = nom.unwrap_or(boisson.label).into();
        vue["catalogLabel"] = boisson.label.into();
        vue["machineName"] = nom.into();
        vue["machineNameProp"] = saisi.map(|(_, n)| n.propriete.as_str()).into();
        vue["icon"] = saisi.map(|(_, n)| n.icone.clone()).unwrap_or_default();
        vue["customSlot"] = saisi.map(|(emplacement, _)| emplacement).into();
        vue["counter"] = self.compteur(boisson);
        vue["beanSystem"] = if boisson.id == BEAN_ADAPT { self.grain_actif() } else { Value::Null };
        vue["bounds"] = self.propriete(bornes.as_deref());
        vue["values"] = self.propriete(valeurs.as_deref());
        vue["composable"] = self.bornes(boisson).is_some_and(|b| composable(&b)).into();
        vue["boundsProp"] = bornes.into();
        vue["valuesProp"] = valeurs.into();
        vue
    }

    pub fn vue_boissons(&self, profil: u8) -> Value {
        let modele = self.catalogue.modele;
        let noms = self.noms("customNames");
        let ordre = &recettes::ordres(profil)[0];
        let categories: Map<_, _> = CATEGORIES.iter().map(|(cle, titre)| ((*cle).to_owned(), json!(titre))).collect();
        json!({
            "model": {
                "key": self.catalogue.cle, "type": modele.r#type, "appModelId": modele.autres.get("appModelId"),
                "productCode": modele.product_code, "nProfiles": modele.n_profiles,
                "protocolVersion": modele.autres.get("protocolVersion"), "fallback": self.catalogue.repli,
            },
            "categories": categories,
            "profileId": profil,
            "beverages":
                self.catalogue.boissons.iter().map(|b| self.vue_boisson(b, profil, &noms)).collect::<Vec<_>>(),
            "order": self.props.get(ordre).and_then(|p| p.get("beverageIds")),
            "orderProp": ordre,
            "importedAt": self.importe,
        })
    }

    pub fn vue_profils(&self) -> Value {
        let modele = self.catalogue.modele;
        let (noms, perso) = (self.noms("profileNames"), self.noms("customNames"));
        let permis = |drapeau: &str| modele.autres.get(drapeau) != Some(&Value::Bool(false));
        let profils = (1..=modele.n_profiles).map(|id| {
            let lu = noms.get(&u64::from(id));
            let nom = lu.and_then(|n| n.nom.as_deref());
            let ordre = recettes::ordres(id).iter().find_map(|p| {
                let ids = self.props.get(p)?.get("beverageIds")?.as_array()?;
                (!ids.is_empty()).then(|| ids.iter().map(|b| self.vue_favorite(b, &perso)).collect::<Vec<_>>())
            });
            json!({
                "id": id, "name": nom, "renamed": nom.is_some_and(|n| !est_nom_d_usine(n)),
                "icon": lu.map(|n| &n.icone), "source": lu.map(|n| &n.propriete), "order": ordre,
            })
        });
        let emplacements = (1..=u64::from(modele.n_custom_recipes)).map(|n| {
            let lu = perso.get(&n);
            json!({
                "slot": n, "beverageId": 229 + n, "name": lu.and_then(|l| l.nom.as_deref()),
                "icon": lu.map(|l| &l.icone), "source": lu.map(|l| &l.propriete),
            })
        });
        let props = proprietes_de_profil().into_iter().map(|nom| {
            let etat = match self.props.get(&nom) {
                None => "unread",
                Some(p) if p["absent"] == true => "absent",
                Some(_) => "read",
            };
            json!({ "prop": nom, "kind": recettes::famille(&nom), "state": etat })
        });
        json!({
            "model": {
                "key": self.catalogue.cle, "type": modele.r#type, "nProfiles": modele.n_profiles,
                "customizableProfiles": modele.autres.get("customizableProfiles"),
                "nCustomRecipes": modele.n_custom_recipes,
                "namesCustomizable": permis("profileNamesCustomizable"),
                "iconsCustomizable": permis("profileIconsCustomizable"),
            },
            "profiles": profils.collect::<Vec<_>>(),
            "customs": emplacements.collect::<Vec<_>>(),
            "props": props.collect::<Vec<_>>(),
            "importedAt": self.importe,
            // Notre dernière intention : la machine ne dit pas quel profil est actif.
            "active": self.profil_actif,
        })
    }

    fn vue_favorite(&self, id: &Value, noms: &BTreeMap<u64, Nom>) -> Value {
        let boisson = id.as_u64().and_then(|i| self.catalogue.boisson(u8::try_from(i).ok()?));
        json!({
            "id": id, "slug": boisson.map(|b| &b.slug), "label": boisson.map(|b| b.label),
            "machineName": boisson.and_then(|b| nom_saisi(noms, b)?.1.nom.as_deref()),
        })
    }

    pub fn vue_modele(&self) -> Value {
        let champ = |cle: &str| self.modele.as_ref().and_then(|m| m.get(cle)).cloned().unwrap_or_default();
        let cle = champ("key");
        let modele = self.catalogue.modele;
        let (version, connus) = table_des_modeles();
        let sans_propriete: Vec<_> = self.catalogue.boissons.iter().filter(|b| b.unaddressable).map(|b| b.id).collect();
        json!({
            "key": cle,
            "source": if cle.is_null() { "inconnu" } else { "cache local" },
            "serialProp": SERIE,
            "tableVersion": version,
            "knownModels": connus,
            "detected": cle.as_str().and_then(fiche),
            "catalog": {
                "key": self.catalogue.cle, "productCode": modele.product_code, "type": modele.r#type,
                "appModelId": modele.autres.get("appModelId"), "nProfiles": modele.n_profiles,
                "nStandardRecipes": modele.autres.get("nStandardRecipes"),
                "nCustomRecipes": modele.n_custom_recipes, "nBeverages": self.catalogue.boissons.len(),
                "support": modele.support, "fallback": self.catalogue.repli, "unaddressable": sans_propriete,
            },
            "matchesCatalog": cle.as_str().map(|c| c == self.catalogue.cle),
            "serial": champ("serial"), "machineName": champ("machineName"), "at": champ("at"),
        })
    }

    /// Une recette personnelle, avec la boisson qu'elle vise ; `null` si ce modèle ne la connaît pas.
    pub fn vue_recettes(&self, recettes: &[Recette]) -> Value {
        let noms = self.noms("customNames");
        let vues = recettes.iter().map(|r| {
            let champ = |cle: &str| r.data.get(cle).cloned().unwrap_or_default();
            let boisson = champ("beverageId").as_u64().and_then(|id| self.catalogue.boisson(u8::try_from(id).ok()?));
            let profil = champ("profileId").as_u64().and_then(|p| u8::try_from(p).ok()).filter(|p| *p > 0).unwrap_or(1);
            let apercu = Some(champ("apercu")).filter(Value::is_object).or(boisson.map(|b| self.apercu(b)));
            json!({
                "recipe": {
                    "id": r.id, "name": champ("name").as_str().unwrap_or_default(), "beverageId": champ("beverageId"),
                    "profileId": profil, "params": champ("params").as_array().cloned().unwrap_or_default(),
                    "icon": champ("icon"), "apercu": apercu, "updatedAt": r.at,
                },
                "beverage": boisson.map(|b| self.vue_boisson(b, profil, &noms)),
            })
        });
        json!({ "recipes": vues.collect::<Vec<_>>() })
    }

    /// De quoi dessiner la carte d'une recette sans son catalogue. Ne sert jamais à bâtir une trame.
    pub fn apercu(&self, boisson: &Boisson) -> Value {
        json!({
            "label": self.nom(boisson), "slug": boisson.slug, "category": boisson.category, "milk": boisson.milk,
        })
    }
}

/// L'emplacement personnel d'une boisson et le nom qu'il porte, s'il en a un.
fn nom_saisi<'a>(noms: &'a BTreeMap<u64, Nom>, boisson: &Boisson) -> Option<(u64, &'a Nom)> {
    let emplacement = u64::try_from(boisson.emplacement()?).ok()?;
    noms.get(&emplacement).filter(|n| n.nom.is_some()).map(|n| (emplacement, n))
}

/// « Profil 4 » : la machine nomme d'office ceux que personne n'a renommés.
fn est_nom_d_usine(nom: &str) -> bool {
    let nom = nom.trim().to_lowercase();
    let suite = nom.strip_prefix("profil").map(|s| s.strip_prefix('e').unwrap_or(s).trim_start());
    suite.is_some_and(|s| !s.is_empty() && s.bytes().all(|o| o.is_ascii_digit()))
}

/// Toutes les propriétés de profil : noms, noms des recettes personnelles, ordres d'affichage.
pub fn proprietes_de_profil() -> Vec<String> {
    let noms = NOMS_PROFILS.into_iter().chain(NOMS_RECETTES).map(str::to_owned);
    noms.chain(ordres_de_profil()).collect()
}

pub fn ordres_de_profil() -> impl Iterator<Item = String> {
    (1..=5).flat_map(recettes::ordres)
}

#[cfg(test)]
mod tests {
    use super::est_nom_d_usine;

    #[test]
    fn les_noms_d_usine_se_reconnaissent() {
        for usine in ["Profil 4", "PROFILE 2", "profil5"] {
            assert!(est_nom_d_usine(usine), "{usine}");
        }
        for choisi in ["Alix", "Profil", "Profil A", "Mon profil 4"] {
            assert!(!est_nom_d_usine(choisi), "{choisi}");
        }
    }
}
