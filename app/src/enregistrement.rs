//! Range dans la base ce que le runtime lit sur les machines.

use std::ops::Deref;
use std::sync::mpsc::Receiver;

use coffeelink_runtime::protocole_grains::PROPRIETE_SYNC;
use coffeelink_runtime::{Contenu, Donnee};
use coffeelink_store::{Base, Objet, Profil, Propriete, Result};
use serde_json::{Value, json};

use crate::reglages::{SOURCE_PROPRIETE, SOURCE_TRAME};

/// Enregistre dans son propre fil, l'un après l'autre : SQLite n'a qu'un écrivain, et Diesel bloque.
///
/// Le fil s'arrête avec le runtime, une fois le canal vidé.
pub fn lancer(
    base: impl Deref<Target = Base> + Send + 'static,
    lectures: Receiver<Donnee>,
    temoin: impl Fn(&str, std::result::Result<(), String>) + Send + 'static,
) -> std::io::Result<()> {
    std::thread::Builder::new().name("enregistrement".into()).spawn(move || {
        for donnee in lectures {
            temoin(&donnee.machine, ranger(&base, &donnee).map_err(|e| e.to_string()));
        }
    })?;
    Ok(())
}

fn ranger(base: &Base, donnee: &Donnee) -> Result<()> {
    let machine = base.machine(&donnee.machine);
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

    use coffeelink_runtime::{Contenu, Donnee};
    use coffeelink_store::Base;

    #[test]
    fn chaque_lecture_est_rangee_chez_sa_machine() {
        let base = Arc::new(Base::en_memoire().unwrap());
        base.creer_machine(None, 1).unwrap();
        let (depot, lectures) = mpsc::channel();
        let (dire, compte_rendu) = mpsc::channel();
        super::lancer(Arc::clone(&base), lectures, move |id, r| dire.send((id.to_owned(), r)).unwrap()).unwrap();
        for contenu in [Contenu::Statistiques(vec![(105, 7), (3000, u32::MAX)]), Contenu::Dsn("AC000W0TEST".into())] {
            depot.send(Donnee { machine: "m2".into(), at: 5, contenu }).unwrap();
        }
        drop(depot);

        assert_eq!(compte_rendu.iter().collect::<Vec<_>>(), [("m2".into(), Ok(())), ("m2".into(), Ok(()))]);
        let lues: Vec<_> = base.machine("m2").statistiques().unwrap().iter().map(|s| (s.id, s.valeur, s.at)).collect();
        assert_eq!(lues, [(105, 7, 5), (3000, i64::from(u32::MAX), 5)]);
        assert_eq!(base.machine("m2").dsn().unwrap().as_deref(), Some("AC000W0TEST"));
        assert!(base.machine("m1").statistiques().unwrap().is_empty());
    }
}
