//! Les machines enregistrées : la base dit lesquelles existent, le runtime suit.
//!
//! Tout changement passe par [`Parc::modifier`] : la base d'abord, puis la liste entière relue et
//! rendue au runtime. Il n'y a donc qu'une vérité, même après un échec à mi-chemin.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use coffeelink_core::catalogue::{catalogue, fiche};
use coffeelink_core::taches::{Genre, VueFile};
use coffeelink_runtime::{ConfigMachine, Donnee, Runtime, Vue, VueMachine};
use coffeelink_store::{Base, MachineEnregistree, Objet, Result};
use serde_json::{Value, json};

use crate::config::coffeelink::{Coffeelink, Impose};
use crate::{enregistrement, grains};

/// Le réglage global qui désigne la machine par défaut.
pub const PAR_DEFAUT: &str = "defaultMachine";

pub struct Parc {
    config: Coffeelink,
    /// Deux changements simultanés pourraient sinon rendre au runtime la plus ancienne des listes.
    verrou: Mutex<()>,
    /// Quand une machine a été vidée sans quitter la liste. Le runtime l'avait déjà lâchée : tout ce
    /// qui a été lu jusque-là vient de l'appareil retiré.
    videes: Mutex<HashMap<String, i64>>,
}

impl Parc {
    pub fn new(config: Coffeelink) -> Self {
        Self { config, verrou: Mutex::new(()), videes: Mutex::default() }
    }

    /// Change la base, puis met le runtime d'accord avec elle. Bloquant.
    pub fn modifier<T>(&self, runtime: &Runtime, base: &Base, f: impl FnOnce() -> Result<T>) -> Result<T> {
        let _garde = self.verrou.lock().unwrap_or_else(PoisonError::into_inner);
        let resultat = f();
        let suite = self.config.machines(base).map(|machines| runtime.synchroniser(machines));
        let resultat = resultat?;
        suite?;
        Ok(resultat)
    }

    /// Range ce qu'une machine a déposé, puis en tient compte : un modèle ou un numéro de série tout
    /// juste lu change ce que le runtime sait d'elle. Bloquant.
    ///
    /// Rend faux, sans rien écrire, si elle a été retirée ou vidée depuis : ses données reviendraient.
    pub fn ranger(&self, runtime: &Runtime, base: &Base, donnee: &Donnee) -> Result<bool> {
        self.modifier(runtime, base, || {
            let id = donnee.machine.as_str();
            let videe = self.videes.lock().unwrap_or_else(PoisonError::into_inner).get(id).copied();
            if runtime.identifiant(Some(id)).is_err() || videe.is_some_and(|le| i128::from(donnee.at) <= i128::from(le))
            {
                return Ok(false);
            }
            enregistrement::ranger(base, donnee).map(|()| true)
        })
    }

    /// À appeler dans [`Parc::modifier`], une fois la machine lâchée par le runtime.
    pub fn noter_videe(&self, id: &str, at: i64) {
        self.videes.lock().unwrap_or_else(PoisonError::into_inner).insert(id.into(), at);
    }

    /// La liaison actuelle d'une machine, réglages imposés compris.
    pub fn liaison(&self, base: &Base, id: &str) -> Result<Option<ConfigMachine>> {
        Ok(self.config.machines(base)?.into_iter().find(|m| m.id == id))
    }

    pub fn impose(&self, id: &str) -> Impose {
        self.config.impose(id)
    }

    /// L'adresse et le port que ce serveur annonce aux machines.
    pub fn serveur(&self) -> (Option<String>, u16) {
        let serveur = self.config.serveur();
        (serveur.serveur_ip, serveur.port)
    }

    /// Le résumé de chaque machine, dans l'ordre de leur création. Aucun secret n'y figure.
    pub fn resumes(&self, base: &Base, vue: &Vue) -> Result<Vec<Value>> {
        let liaisons = self.config.machines(base)?;
        let mut fiches = Vec::new();
        for ligne in base.machines()? {
            // Une machine tout juste ajoutée ou retirée peut manquer d'un côté : elle viendra ensuite.
            let liaison = liaisons.iter().find(|m| m.id == ligne.id);
            let vue = vue.machines.iter().find(|m| m.id == ligne.id);
            if let (Some(liaison), Some(vue)) = (liaison, vue) {
                fiches.push(Resume::charger(base, ligne, liaison, self.impose(&liaison.id), vue)?);
            }
        }
        Ok(fiches.iter().map(|f| f.rendre(&fiches)).collect())
    }
}

struct Resume<'a> {
    ligne: MachineEnregistree,
    liaison: &'a ConfigMachine,
    impose: Impose,
    vue: &'a VueMachine,
    nom: String,
    details: Value,
}

impl<'a> Resume<'a> {
    fn charger(
        base: &Base,
        ligne: MachineEnregistree,
        liaison: &'a ConfigMachine,
        impose: Impose,
        vue: &'a VueMachine,
    ) -> Result<Self> {
        let donnees = base.machine(&ligne.id);
        let meta = |cle: &str| donnees.meta::<Objet>(cle).map(Option::unwrap_or_default);
        let (modele, comptes) = (meta("model")?, donnees.comptes()?);
        let cle = modele.get("key").and_then(Value::as_str);
        let nom_lu = modele.get("machineName").and_then(Value::as_str);
        let catalogue = catalogue(cle);
        // Le numéro de série n'est pas un nom : il identifie, il ne se retient pas.
        let nom = ligne.label().or_else(|| fiche(cle?)?["type"].as_str()).or(nom_lu).unwrap_or(&ligne.id).to_owned();
        let profil = meta("activeProfile")?;
        let details = json!({
            "ipCachedAt": meta("machineIp")?.get("at"),
            "lanKeyCachedAt": meta("lanKey")?.get("at"),
            "model": {
                "key": cle,
                "source": if cle.is_some() { "lu sur la machine" } else { "inconnu" },
                "machineName": nom_lu,
                "matchesCatalog": cle.map(|c| c == catalogue.cle),
                "catalogKey": catalogue.cle,
                "catalogType": catalogue.modele.r#type,
                "catalogBeverages": catalogue.boissons.len(),
                "catalogSupport": catalogue.modele.support,
            },
            "activeProfile": profil.get("id").and_then(Value::as_u64).unwrap_or(1),
            "activeProfileConfirmed": profil.get("confirmed").and_then(Value::as_bool).unwrap_or(false),
            "importedAt": donnees.meta::<i64>("importedAt")?,
            "beanPresets": grains::fiches(&donnees)?.len(),
            "counts": {
                "props": comptes.proprietes,
                "stats": comptes.statistiques,
                "beanSystems": comptes.profils,
                "recipes": comptes.recettes,
                "beanImages": comptes.images,
            },
        });
        Ok(Self { ligne, liaison, impose, vue, nom, details })
    }

    fn rendre(&self, toutes: &[Self]) -> Value {
        let (l, vue) = (self.liaison, self.vue);
        // Le numéro vient d'être lu, ou est déjà enregistré.
        let dsn = l.dsn.as_ref().or(vue.dsn.as_ref());
        let provenance = |impose: bool, connue: bool, variable: &str, lue: &str, inconnue: &str| match (impose, connue)
        {
            (true, _) => format!("{variable} (environnement)"),
            (false, true) => lue.to_owned(),
            (false, false) => inconnue.to_owned(),
        };
        let cle = !l.cle_lan.is_empty();
        let mut resume = json!({
            "id": self.ligne.id,
            "label": self.nom,
            "custom": self.ligne.label(),
            "createdAt": self.ligne.cree,
            "ip": l.ip,
            "ipSource": provenance(self.impose.ip, l.ip.is_some(), "MACHINE_IP", "saisie dans l'interface", "inconnue"),
            "dsn": dsn,
            "dsnSource": provenance(self.impose.dsn, dsn.is_some(), "MACHINE_DSN", "lu sur la machine", "inconnu"),
            "lanKeySet": cle,
            "lanKeyId": l.cle_lan_id,
            "lanKeySource": source_cle(self.impose, cle),
            "sessionActive": vue.session_depuis.is_some(),
            "reading": lecture(&vue.file),
            "running": vue.file.encours.as_ref().map(|t| &t.label),
            "queued": vue.file.total,
            "lastMonitor": vue.monitor.as_ref().map(|m| json!({ "at": m.at, "stateByte": m.monitor.state_byte })),
            "envForced": {
                "ip": self.impose.ip, "lanKey": self.impose.cle_lan, "dsn": self.impose.dsn, "modelKey": false,
            },
            "ready": l.ip.is_some() && cle && l.cle_lan_id.is_some(),
            "duplicates": self.doublons(toutes),
        });
        if let (Some(resume), Value::Object(details)) = (resume.as_object_mut(), self.details.clone()) {
            resume.extend(details);
        }
        resume
    }

    /// Les autres entrées qui désignent visiblement le même appareil : une seule recevra la session.
    fn doublons(&self, toutes: &[Self]) -> Vec<Value> {
        let meme = |a: &Option<String>, b: &Option<String>| a.is_some() && a == b;
        let autres = toutes.iter().filter(|f| f.ligne.id != self.ligne.id);
        autres
            .filter_map(|f| {
                let raison = if meme(&f.liaison.dsn, &self.liaison.dsn) {
                    "dsn"
                } else if meme(&f.liaison.ip, &self.liaison.ip) {
                    "address"
                } else {
                    return None;
                };
                Some(json!({ "id": f.ligne.id, "label": f.nom, "reason": raison }))
            })
            .collect()
    }
}

pub fn source_cle(impose: Impose, connue: bool) -> &'static str {
    match (impose.cle_lan, connue) {
        (true, _) => "LANIP_KEY (environnement)",
        (false, true) => "mémorisée dans la base",
        (false, false) => "inconnue",
    }
}

/// La lecture en cours, telle que la version Node.js la décrit.
fn lecture(file: &VueFile) -> Option<Value> {
    let t = file.encours.as_ref().filter(|t| t.genre == Genre::Lecture)?;
    // Un pas manqué est rejoué en fin de tâche : il compte alors deux fois dans le total.
    let passes = t.faits + t.non_lus + t.repris;
    Some(json!({
        "active": true,
        "id": t.id,
        "label": t.label,
        "remaining": t.total.saturating_sub(passes),
        "ok": t.faits,
        "fail": t.non_lus,
        "pending": t.pas_courant,
    }))
}
