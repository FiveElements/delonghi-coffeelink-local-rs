//! Range dans la base ce que le runtime lit sur les machines.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use coffeelink_runtime::protocole_grains::PROPRIETE_SYNC;
use coffeelink_runtime::{Contenu, Donnee};
use coffeelink_store::{Base, DonneesMachine, Objet, Profil, Propriete, Result};
use serde_json::{Value, json};

use crate::reglages::{SOURCE_PROPRIETE, SOURCE_TRAME};

/// Une donnée sans machine n'en est pas une : elle marque un point de la file.
const REPERE: &str = "";

/// Enregistre dans son propre fil, l'un après l'autre : SQLite n'a qu'un écrivain, et Diesel bloque.
pub struct Enregistreur {
    depot: Sender<Donnee>,
    /// Pris par le fil à son lancement.
    lectures: Mutex<Option<Receiver<Donnee>>>,
    fil: OnceLock<JoinHandle<()>>,
    atteint: Sender<()>,
    reperes: Mutex<Receiver<()>>,
}

impl Enregistreur {
    pub fn new() -> Self {
        let (depot, lectures) = mpsc::channel();
        let (atteint, reperes) = mpsc::channel();
        let (lectures, reperes) = (Mutex::new(Some(lectures)), Mutex::new(reperes));
        Self { depot, lectures, fil: OnceLock::new(), atteint, reperes }
    }

    pub fn depot(&self) -> &Sender<Donnee> {
        &self.depot
    }

    /// Le fil s'arrête quand plus personne ne peut déposer, une fois la file vidée.
    pub fn lancer(&self, ranger: impl Fn(&Donnee) + Send + 'static) -> std::io::Result<()> {
        let Some(lectures) = self.lectures.lock().unwrap_or_else(PoisonError::into_inner).take() else {
            return Ok(());
        };
        let atteint = self.atteint.clone();
        let fil = std::thread::Builder::new().name("enregistrement".into()).spawn(move || {
            for donnee in lectures {
                if donnee.machine == REPERE {
                    let _ = atteint.send(());
                } else {
                    ranger(&donnee);
                }
            }
        })?;
        // Lancé une seule fois : `lectures` n'est prise qu'ici.
        let _ = self.fil.set(fil);
        Ok(())
    }

    /// Faux si le fil n'est pas lancé, ou s'il est mort : plus rien ne serait enregistré.
    pub fn est_vivant(&self) -> bool {
        self.fil.get().is_some_and(|fil| !fil.is_finished())
    }

    /// Attend que tout ce qui est déjà déposé soit rangé. Rend faux passé ce délai. Bloquant.
    pub fn vider(&self, delai: Duration) -> bool {
        let reperes = self.reperes.lock().unwrap_or_else(PoisonError::into_inner);
        // Celui d'une attente abandonnée ne vaut pas pour celle-ci.
        while reperes.try_recv().is_ok() {}
        let repere = Donnee { machine: REPERE.into(), at: 0, contenu: Contenu::Statistiques(Vec::new()) };
        self.depot.send(repere).is_ok() && reperes.recv_timeout(delai).is_ok()
    }
}

/// Une lecture entre en entier, ou pas du tout.
pub fn ranger(base: &Base, donnee: &Donnee) -> Result<()> {
    base.machine(&donnee.machine).ensemble(|machine| ecrire(machine, donnee))
}

fn ecrire(machine: &DonneesMachine<'_>, donnee: &Donnee) -> Result<()> {
    let at = i64::try_from(donnee.at).unwrap_or(i64::MAX);
    match &donnee.contenu {
        Contenu::Statistiques(releve) => {
            let releve: Vec<_> = releve.iter().map(|&(id, valeur)| (i64::from(id), i64::from(valeur))).collect();
            machine.enregistrer_statistiques(&releve, at)
        }
        Contenu::Sommes(sommes) => {
            machine.enregistrer_sommes(&objet(serde_json::to_value(sommes)?)?, at).map(|_precedentes| ())
        }
        Contenu::Dsn(dsn) => machine.definir_dsn(dsn, at),
        // Les mêmes lignes que la version Node.js, qui doit pouvoir reprendre la base.
        Contenu::Grain { propriete, profil } => {
            let data = objet(json!({ "index": profil.index, "hex": profil.hex }))?;
            let genre = Some("beanSystem".into());
            machine.enregistrer_propriete(&Propriete { nom: propriete.clone(), at, genre, data })?;
            let mut data = objet(serde_json::to_value(profil)?)?;
            data.insert("at".into(), at.into());
            machine.enregistrer_profil(&Profil { index: profil.index.into(), at, data })
        }
        Contenu::SynchroGrains(synchro) => machine.enregistrer_propriete(&Propriete {
            nom: PROPRIETE_SYNC.into(),
            at,
            genre: Some("beanSync".into()),
            data: objet(serde_json::to_value(synchro)?)?,
        }),
        Contenu::ProfilImpose(profil) => {
            machine.definir_meta("activeProfile", &json!({ "id": profil, "confirmed": true, "at": at }), at)
        }
        Contenu::Reglages { propriete, releve, hex } => {
            if let Some(nom) = propriete {
                let entrees: Vec<_> = releve.iter().map(|(a, v)| json!({ "addr": a, "value": v })).collect();
                let (genre, data) = (Some("settings".into()), objet(json!({ "entries": entrees, "hex": hex }))?);
                machine.enregistrer_propriete(&Propriete { nom: nom.clone(), at, genre, data })?;
            }
            let source = if propriete.is_some() { SOURCE_PROPRIETE } else { SOURCE_TRAME };
            machine.noter_reglages(releve, source, at)
        }
        Contenu::Propriete { nom, lue } => {
            let (genre, data) = (Some(lue.genre.to_owned()), lue.data.clone());
            machine.enregistrer_propriete(&Propriete { nom: nom.clone(), at, genre, data })?;
            match lue.data.get("modelKey") {
                Some(cle) => machine.definir_meta("model", &modele(cle, &lue.data, at), at),
                None => Ok(()),
            }
        }
    }
}

fn objet(valeur: Value) -> Result<Objet> {
    Ok(serde_json::from_value(valeur)?)
}

/// Le modèle, tel que la version Node.js le mémorise.
fn modele(cle: &Value, data: &Objet, at: i64) -> Value {
    json!({ "key": cle, "serial": data.get("serial"), "machineName": data.get("machineName"), "at": at })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::sync::{Arc, mpsc};
    use std::time::Duration;

    use coffeelink_core::{recettes, reglages, sommes};
    use coffeelink_runtime::{Contenu, Donnee, ecam, protocole_grains as grains};
    use coffeelink_store::{Base, DonneesMachine};
    use serde_json::{Value, json};

    use super::{Enregistreur, ranger};

    /// Chaque sorte de lecture, et ce que le code de la version Node.js en range.
    fn reference() -> Value {
        serde_json::from_str(include_str!("../../fixtures/enregistrement.json")).unwrap()
    }

    fn contenu(sorte: &str, nom: &str, valeur: &str) -> Contenu {
        let reglages = |propriete| Contenu::Reglages {
            propriete,
            releve: reglages::decoder(valeur).unwrap(),
            hex: ecam::brut(valeur).unwrap(),
        };
        match sorte {
            "sommes" => Contenu::Sommes(sommes::decoder(valeur).unwrap()),
            "grain" => Contenu::Grain { propriete: nom.into(), profil: grains::decoder(valeur).unwrap() },
            "synchro" => Contenu::SynchroGrains(grains::decoder_synchro(valeur).unwrap()),
            "reglages" => reglages(Some(nom.into())),
            "trame" => reglages(None),
            _ => Contenu::Propriete { nom: nom.into(), lue: recettes::decoder(nom, valeur).unwrap().unwrap() },
        }
    }

    /// Les lignes d'une machine, telles que la référence les décrit.
    fn lignes(m: &DonneesMachine<'_>) -> Value {
        let props: Vec<_> = m.proprietes().unwrap().iter().map(|p| json!([p.nom, p.at, p.genre, p.data])).collect();
        let grains: Vec<_> = m.profils().unwrap().iter().map(|p| json!([p.index, p.at, p.data])).collect();
        let meta: Vec<_> = m.metas().unwrap().iter().map(|v| json!([v.cle, v.valeur, v.at])).collect();
        json!({ "props": props, "grains": grains, "meta": meta })
    }

    #[test]
    fn chaque_sorte_de_lecture_se_range_comme_dans_node() {
        for cas in reference().as_array().unwrap() {
            let base = Base::en_memoire().unwrap();
            for lecture in cas["lectures"].as_array().unwrap() {
                let [nom, valeur] = ["nom", "valeur"].map(|c| lecture[c].as_str().unwrap());
                let contenu = contenu(cas["sorte"].as_str().unwrap(), nom, valeur);
                let donnee = Donnee { machine: "m1".into(), at: lecture["at"].as_u64().unwrap(), contenu };
                ranger(&base, &donnee).unwrap();
            }
            assert_eq!(lignes(&base.machine("m1")), cas["lignes"], "{}", cas["sorte"]);
        }
    }

    #[test]
    fn le_profil_recu_par_la_machine_devient_le_profil_actif() {
        let base = Base::en_memoire().unwrap();
        ranger(&base, &Donnee { machine: "m1".into(), at: 7, contenu: Contenu::ProfilImpose(3) }).unwrap();
        let actif = base.machine("m1").meta::<Value>("activeProfile").unwrap();
        assert_eq!(actif, Some(json!({ "id": 3, "confirmed": true, "at": 7 })));
    }

    #[test]
    fn une_lecture_entre_en_entier_ou_pas_du_tout() {
        let base = Base::en_memoire().unwrap();
        let m = base.machine("m1");
        // Les réglages déjà connus ne sont pas de la forme attendue : on ne sait pas les compléter.
        m.definir_meta("reglages", &json!([1]), 1).unwrap();
        let reference = reference();
        let cas = reference.as_array().unwrap().iter().find(|c| c["sorte"] == "reglages").unwrap();
        let valeur = cas["lectures"][0]["valeur"].as_str().unwrap();
        let donnee = Donnee { machine: "m1".into(), at: 5, contenu: contenu("reglages", "d280_machine_sett", valeur) };
        assert!(ranger(&base, &donnee).unwrap_err().to_string().contains("reglages"));
        assert!(m.proprietes().unwrap().is_empty());
        assert_eq!(m.meta::<Value>("reglages").unwrap(), Some(json!([1])), "rien n'est effacé");
    }

    #[test]
    fn chaque_lecture_est_rangee_chez_sa_machine() {
        let base = Arc::new(Base::en_memoire().unwrap());
        base.creer_machine(None, 1).unwrap();
        let (enregistreur, rangee) = (Enregistreur::new(), Arc::clone(&base));
        enregistreur.lancer(move |donnee| ranger(&rangee, donnee).unwrap()).unwrap();
        for contenu in [Contenu::Statistiques(vec![(105, 7), (3000, u32::MAX)]), Contenu::Dsn("AC000W0TEST".into())] {
            enregistreur.depot().send(Donnee { machine: "m2".into(), at: 5, contenu }).unwrap();
        }
        assert!(enregistreur.vider(Duration::from_secs(10)));

        let lues: Vec<_> = base.machine("m2").statistiques().unwrap().iter().map(|s| (s.id, s.valeur, s.at)).collect();
        assert_eq!(lues, [(105, 7, 5), (3000, i64::from(u32::MAX), 5)]);
        assert_eq!(base.machine("m2").dsn().unwrap().as_deref(), Some("AC000W0TEST"));
        assert!(base.machine("m1").statistiques().unwrap().is_empty());
    }

    #[test]
    fn un_fil_mort_se_voit() {
        let enregistreur = Enregistreur::new();
        assert!(!enregistreur.est_vivant(), "pas encore lancé");
        enregistreur.lancer(|_| panic!("panne simulée")).unwrap();
        assert!(enregistreur.est_vivant());
        let donnee = Donnee { machine: "m1".into(), at: 1, contenu: Contenu::Dsn("AC000W0TEST".into()) };
        enregistreur.depot().send(donnee).unwrap();
        assert!(!enregistreur.vider(Duration::from_secs(10)));
        // Le fil libère sa file un instant avant de finir.
        for _ in 0..500 {
            if !enregistreur.est_vivant() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("un fil mort passe pour vivant");
    }

    #[test]
    fn l_attente_des_lectures_est_bornee() {
        let enregistreur = Enregistreur::new();
        let (debloquer, bloque) = mpsc::channel::<()>();
        enregistreur.lancer(move |_| assert!(bloque.recv().is_err())).unwrap();
        let donnee = Donnee { machine: "m1".into(), at: 1, contenu: Contenu::Dsn("AC000W0TEST".into()) };
        enregistreur.depot().send(donnee).unwrap();
        assert!(!enregistreur.vider(Duration::from_millis(20)));
        drop(debloquer);
        assert!(enregistreur.vider(Duration::from_secs(10)));
    }
}
