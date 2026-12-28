//! Ce que le serveur garde des cafés : les profils lus sur la machine, les configurations mémorisées
//! ici, et leurs visuels.
//!
//! La machine ne connaît ni photo ni torréfaction. Le visuel d'un emplacement suit donc son
//! **index**, pas le café qui s'y trouve. Tout est rangé comme dans la version Node.js.

use std::sync::{Mutex, PoisonError};

use coffeelink_runtime::photo::Photo;
use coffeelink_runtime::protocole_grains::{AROME, MOUTURE, PROPRIETE_SYNC, Reglages, TEMPERATURE, tronquer_nom};
use coffeelink_store::{DonneesMachine, Image, Objet, Profil, Result};
use serde_json::{Value, json};

const FICHES: &str = "beanPresets";
const TORREFACTIONS: &str = "beanRoasts";

/// Ces listes se relisent pour se réécrire : deux enregistrements simultanés en perdraient un.
static ECRITURE: Mutex<()> = Mutex::new(());

/// Ce que devient la photo lors d'un enregistrement.
pub enum Changement {
    Aucun,
    Retirer,
    Remplacer(Photo),
}

/// Une configuration à mémoriser.
pub struct Fiche {
    /// Celle à remplacer ; une nouvelle sinon.
    pub id: Option<String>,
    pub nom: String,
    pub reglages: Reglages,
    pub torrefaction: Option<u8>,
    pub photo: Changement,
}

/// Les photos des emplacements côtoient celles des configurations, nommées `b1`, `b2`…
pub fn cle_emplacement(index: i64) -> String {
    format!("s{index}")
}

/// Réponse de `GET /api/beanadapt`, sans ce que seul le runtime connaît.
pub fn tableau(machine: &DonneesMachine<'_>, seuil: u32) -> Result<Value> {
    let profils = machine.profils()?;
    let synchro = machine.propriete(PROPRIETE_SYNC)?;
    let mesure = |champ: &str| synchro.as_ref().and_then(|s| s.data.get(champ)).and_then(Value::as_i64);
    let (ecoulement, espressos) = (mesure("ecoulementMs"), mesure("espressos"));
    let profil_actif: Option<Objet> = machine.meta("activeProfile")?;
    Ok(json!({
        "beans": emplacements(machine, &profils)?,
        "activeBean": actif(&profils, mesure("selected")),
        "presets": fiches(machine)?,
        "bounds": { "grinder": MOUTURE, "aroma": AROME, "temperature": TEMPERATURE },
        "activeProfile": profil_actif.and_then(|p| p.get("id")?.as_i64()).unwrap_or(1),
        "sync": {
            "at": synchro.as_ref().map(|s| s.at),
            "ecoulementMs": ecoulement,
            "ecoulementS": ecoulement.map(|ms| ms / 1000),
            "espressos": espressos,
            "seuil": seuil,
            // Inconnu n'est pas refusé.
            "permis": espressos.map(|n| n >= i64::from(seuil)),
        },
    }))
}

fn emplacements(machine: &DonneesMachine<'_>, profils: &[Profil]) -> Result<Vec<Value>> {
    let torrefactions: Objet = machine.meta(TORREFACTIONS)?.unwrap_or_default();
    let dates = machine.dates_images()?;
    let vue = |p: &Profil| {
        let cle = cle_emplacement(p.index);
        json!({
            "index": p.index,
            "name": p.data.get("name"),
            "grinder": p.data.get("grinder"),
            "temperature": p.data.get("temperature"),
            "aroma": p.data.get("aroma"),
            "at": p.at,
            "visible": p.data.get("visible"),
            "active": p.data.get("active"),
            "isToggle": p.index == 0,
            "roast": torrefactions.get(&p.index.to_string()),
            "imageAt": date(&dates, &cle),
        })
    };
    Ok(profils.iter().map(vue).collect())
}

fn date(dates: &[(String, i64)], cle: &str) -> Option<i64> {
    dates.iter().find(|(id, _)| id == cle).map(|&(_, at)| at)
}

/// Le profil actif, d'après deux lectures indépendantes. Leur désaccord est dit, pas tranché en
/// silence : l'une des deux est simplement plus ancienne.
fn actif(profils: &[Profil], choisi: Option<i64>) -> Value {
    let choisi = choisi.filter(|&i| i >= 1);
    // Chaque profil se lit à son heure : plusieurs peuvent se croire actifs, le dernier lu l'emporte.
    let marque = profils
        .iter()
        .filter(|p| p.index >= 1 && p.data.get("active") == Some(&Value::Bool(true)))
        .max_by_key(|p| p.at)
        .map(|p| p.index);
    let Some(index) = choisi.or(marque) else { return Value::Null };
    json!({ "index": index, "disagree": choisi.is_some() && marque.is_some_and(|m| m != index) })
}

pub fn fiches(machine: &DonneesMachine<'_>) -> Result<Vec<Objet>> {
    let mut fiches = lire_fiches(machine)?;
    let dates = machine.dates_images()?;
    for fiche in &mut fiches {
        let image = date(&dates, identifiant(fiche));
        fiche.insert("imageAt".into(), image.into());
    }
    Ok(fiches)
}

fn lire_fiches(machine: &DonneesMachine<'_>) -> Result<Vec<Objet>> {
    Ok(machine.meta(FICHES)?.unwrap_or_default())
}

fn ecrire_fiches(machine: &DonneesMachine<'_>, fiches: Vec<Objet>, at: i64) -> Result<()> {
    machine.definir_meta(FICHES, &fiches.into_iter().map(Value::Object).collect(), at)
}

fn identifiant(fiche: &Objet) -> &str {
    fiche.get("id").and_then(Value::as_str).unwrap_or_default()
}

/// Mémorise une configuration et rend son identifiant. Rien n'est envoyé à la machine.
pub fn memoriser(machine: &DonneesMachine<'_>, fiche: Fiche, at: i64) -> Result<String> {
    let _verrou = ECRITURE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut fiches = lire_fiches(machine)?;
    let connue = fiche.id.and_then(|id| fiches.iter().position(|f| identifiant(f) == id));
    let i = connue.unwrap_or_else(|| {
        let numeros = fiches.iter().filter_map(|f| identifiant(f).strip_prefix('b')?.parse::<u64>().ok());
        let id = format!("b{}", numeros.max().unwrap_or(0) + 1);
        fiches.push(Objet::from_iter([("id".into(), id.into()), ("createdAt".into(), at.into())]));
        fiches.len() - 1
    });
    let r = fiche.reglages;
    fiches[i].extend([
        ("name".into(), tronquer_nom(&fiche.nom).into()),
        ("grinder".into(), r.mouture().into()),
        ("temperature".into(), r.temperature().into()),
        ("aroma".into(), r.arome().into()),
        ("roast".into(), fiche.torrefaction.into()),
        ("at".into(), at.into()),
    ]);
    let id = identifiant(&fiches[i]).to_owned();
    ecrire_fiches(machine, fiches, at)?;
    changer_photo(machine, &id, fiche.photo, at)?;
    Ok(id)
}

/// Oublie une configuration et sa photo. Rend faux si elle n'existait plus.
pub fn oublier(machine: &DonneesMachine<'_>, id: &str, at: i64) -> Result<bool> {
    let _verrou = ECRITURE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut fiches = lire_fiches(machine)?;
    let avant = fiches.len();
    fiches.retain(|f| identifiant(f) != id);
    if fiches.len() == avant {
        return Ok(false);
    }
    ecrire_fiches(machine, fiches, at)?;
    // Un identifiant peut resservir : il ne doit pas retrouver l'ancienne photo.
    machine.supprimer_image(id)?;
    Ok(true)
}

/// Change le visuel d'un emplacement et rend la date de sa photo. Rien n'est envoyé à la machine.
pub fn illustrer(
    machine: &DonneesMachine<'_>,
    index: i64,
    torrefaction: Option<u8>,
    photo: Changement,
    at: i64,
) -> Result<Option<i64>> {
    let _verrou = ECRITURE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut torrefactions: Objet = machine.meta(TORREFACTIONS)?.unwrap_or_default();
    match torrefaction {
        Some(niveau) => torrefactions.insert(index.to_string(), niveau.into()),
        None => torrefactions.remove(&index.to_string()),
    };
    machine.definir_meta(TORREFACTIONS, &Value::Object(torrefactions), at)?;
    let cle = cle_emplacement(index);
    changer_photo(machine, &cle, photo, at)?;
    Ok(date(&machine.dates_images()?, &cle))
}

fn changer_photo(machine: &DonneesMachine<'_>, cle: &str, photo: Changement, at: i64) -> Result<()> {
    match photo {
        Changement::Aucun => Ok(()),
        Changement::Retirer => machine.supprimer_image(cle).map(|_| ()),
        Changement::Remplacer(Photo { mime, octets }) => {
            machine.enregistrer_image(cle, &Image { mime: mime.into(), octets, at })
        }
    }
}
