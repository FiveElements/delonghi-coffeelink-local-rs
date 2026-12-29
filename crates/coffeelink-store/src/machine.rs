//! Les données d'une machine : aucune de ces opérations n'existe sans dire laquelle.

use std::sync::{Mutex, PoisonError};

use diesel::prelude::*;
use diesel::upsert::excluded;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::schema::{bean_images, bean_systems, meta, props, recipes, stats};
use crate::{Base, Objet, Result, a_reecrire, analyser};

/// Une propriété lue sur la machine.
#[derive(Debug, Clone, PartialEq)]
pub struct Propriete {
    pub nom: String,
    pub at: i64,
    pub genre: Option<String>,
    pub data: Objet,
}

/// Un profil de grains.
#[derive(Debug, Clone, PartialEq)]
pub struct Profil {
    pub index: i64,
    pub at: i64,
    pub data: Objet,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Queryable)]
pub struct Statistique {
    pub id: i64,
    pub valeur: i64,
    pub at: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Recette {
    pub id: String,
    pub at: i64,
    pub data: Objet,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Meta {
    pub cle: String,
    pub valeur: Value,
    pub at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Queryable)]
pub struct Image {
    pub mime: String,
    pub octets: Vec<u8>,
    pub at: i64,
}

/// La clé LAN mémorisée. Pas de `Debug` : c'est un secret.
#[derive(Clone, PartialEq, Eq)]
pub struct CleLan {
    pub cle: String,
    pub id: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Comptes {
    pub proprietes: i64,
    pub statistiques: i64,
    pub profils: i64,
    pub recettes: i64,
    pub images: i64,
}

pub struct DonneesMachine<'a> {
    acces: Acces<'a>,
    id: String,
}

enum Acces<'a> {
    Base(&'a Base),
    /// Dans la transaction ouverte par [`DonneesMachine::ensemble`].
    Transaction(&'a Mutex<&'a mut SqliteConnection>),
}

impl<'a> DonneesMachine<'a> {
    pub(crate) fn new(base: &'a Base, id: String) -> Self {
        Self { acces: Acces::Base(base), id }
    }

    /// Exécute `f` dans une seule transaction : tout ce qu'elle écrit entre, ou rien, et ce qu'elle lit
    /// ne change pas entre-temps. ⚠️ Elle ne passe que par la machine reçue : la base est verrouillée.
    pub fn ensemble<T>(&self, f: impl FnOnce(&DonneesMachine<'_>) -> Result<T>) -> Result<T> {
        self.ecrire(|c| {
            let c = Mutex::new(c);
            f(&DonneesMachine { acces: Acces::Transaction(&c), id: self.id.clone() })
        })
    }

    /// Pour une seule instruction.
    fn lire<T>(&self, f: impl FnOnce(&mut SqliteConnection) -> Result<T>) -> Result<T> {
        match &self.acces {
            Acces::Base(base) => base.lire(f),
            Acces::Transaction(c) => f(&mut c.lock().unwrap_or_else(PoisonError::into_inner)),
        }
    }

    /// Tout ou rien.
    fn ecrire<T>(&self, f: impl FnOnce(&mut SqliteConnection) -> Result<T>) -> Result<T> {
        match &self.acces {
            Acces::Base(base) => base.ecrire(f),
            Acces::Transaction(c) => c.lock().unwrap_or_else(PoisonError::into_inner).transaction(f),
        }
    }

    // --- valeurs diverses -----------------------------------------------------------------------

    /// Une valeur illisible compte comme absente : pour la modifier, voir [`Self::meta_a_reecrire`].
    pub fn meta<T: DeserializeOwned>(&self, cle: &str) -> Result<Option<T>> {
        self.lire(|c| self.lire_meta(c, cle))
    }

    /// La valeur qu'on va modifier puis ranger.
    ///
    /// # Errors
    ///
    /// Si elle est illisible : la croire absente l'effacerait.
    pub fn meta_a_reecrire<T: DeserializeOwned>(&self, cle: &str) -> Result<Option<T>> {
        self.lire(|c| self.relire_meta(c, cle))
    }

    pub fn metas(&self) -> Result<Vec<Meta>> {
        let lignes: Vec<(String, String, i64)> = self.lire(|c| {
            Ok(meta::table
                .filter(meta::machine.eq(&self.id))
                .select((meta::key, meta::value, meta::at))
                .order(meta::key)
                .load(c)?)
        })?;
        lignes.into_iter().map(|(cle, v, at)| Ok(Meta { cle, valeur: analyser(&v)?, at })).collect()
    }

    pub fn definir_meta(&self, cle: &str, valeur: &Value, at: i64) -> Result<()> {
        self.lire(|c| self.ecrire_meta(c, cle, valeur, at))
    }

    pub fn effacer_meta(&self, cle: &str) -> Result<bool> {
        self.lire(|c| Ok(diesel::delete(meta::table.find((&self.id, cle))).execute(c)? > 0))
    }

    fn lire_meta<T: DeserializeOwned>(&self, c: &mut SqliteConnection, cle: &str) -> Result<Option<T>> {
        Ok(self.texte_meta(c, cle)?.and_then(|t| analyser(&t).ok()))
    }

    fn relire_meta<T: DeserializeOwned>(&self, c: &mut SqliteConnection, cle: &str) -> Result<Option<T>> {
        a_reecrire(cle, self.texte_meta(c, cle)?)
    }

    fn texte_meta(&self, c: &mut SqliteConnection, cle: &str) -> Result<Option<String>> {
        Ok(meta::table.find((&self.id, cle)).select(meta::value).first(c).optional()?)
    }

    fn ecrire_meta(&self, c: &mut SqliteConnection, cle: &str, valeur: &Value, at: i64) -> Result<()> {
        diesel::insert_into(meta::table)
            .values((
                meta::machine.eq(&self.id),
                meta::key.eq(cle),
                meta::value.eq(valeur.to_string()),
                meta::at.eq(at),
            ))
            .on_conflict((meta::machine, meta::key))
            .do_update()
            .set((meta::value.eq(excluded(meta::value)), meta::at.eq(excluded(meta::at))))
            .execute(c)?;
        Ok(())
    }

    /// Date de la dernière donnée lue **sur la machine** : un réglage saisi ici n'y touche pas.
    fn dater_import(&self, c: &mut SqliteConnection, at: i64) -> Result<()> {
        self.ecrire_meta(c, "importedAt", &at.into(), at)
    }

    // --- liaison --------------------------------------------------------------------------------

    pub fn adresse(&self) -> Result<Option<String>> {
        self.valeur_datee("machineIp")
    }

    pub fn dsn(&self) -> Result<Option<String>> {
        self.valeur_datee("dsn")
    }

    pub fn definir_dsn(&self, dsn: &str, at: i64) -> Result<()> {
        self.definir_meta("dsn", &json!({ "value": dsn, "at": at }), at)
    }

    /// Ces valeurs sont rangées sous la forme `{ value, at }`.
    fn valeur_datee(&self, cle: &str) -> Result<Option<String>> {
        let objet: Option<Objet> = self.meta(cle)?;
        let texte = objet.as_ref().and_then(|o| o.get("value")).and_then(Value::as_str);
        Ok(texte.filter(|t| !t.is_empty()).map(str::to_owned))
    }

    pub fn definir_cle_lan(&self, cle: &str, id: u64, at: i64) -> Result<()> {
        self.definir_meta("lanKey", &json!({ "lanip_key": cle, "lanip_key_id": id, "at": at }), at)
    }

    /// `None` si aucune clé n'est mémorisée, ou si elle est inexploitable.
    pub fn cle_lan(&self) -> Result<Option<CleLan>> {
        let objet: Option<Objet> = self.meta("lanKey")?;
        Ok(objet.and_then(|o| {
            let id = o.get("lanip_key_id")?;
            Some(CleLan {
                cle: o.get("lanip_key")?.as_str().filter(|c| !c.is_empty())?.to_owned(),
                id: id.as_u64().or_else(|| id.as_str()?.parse().ok())?,
            })
        }))
    }

    // --- données lues sur la machine ------------------------------------------------------------

    pub fn enregistrer_propriete(&self, p: &Propriete) -> Result<()> {
        self.ecrire(|c| {
            diesel::insert_into(props::table)
                .values((
                    props::machine.eq(&self.id),
                    props::name.eq(&p.nom),
                    props::at.eq(p.at),
                    props::kind.eq(&p.genre),
                    props::data.eq(serde_json::to_string(&p.data)?),
                ))
                .on_conflict((props::machine, props::name))
                .do_update()
                .set((
                    props::at.eq(excluded(props::at)),
                    props::kind.eq(excluded(props::kind)),
                    props::data.eq(excluded(props::data)),
                ))
                .execute(c)?;
            self.dater_import(c, p.at)
        })
    }

    pub fn propriete(&self, nom: &str) -> Result<Option<Propriete>> {
        let ligne = self.lire(|c| {
            Ok(props::table
                .find((&self.id, nom))
                .select((props::name, props::at, props::kind, props::data))
                .first(c)
                .optional()?)
        })?;
        ligne.map(en_propriete).transpose()
    }

    pub fn proprietes(&self) -> Result<Vec<Propriete>> {
        let lignes: Vec<_> = self.lire(|c| {
            Ok(props::table
                .filter(props::machine.eq(&self.id))
                .select((props::name, props::at, props::kind, props::data))
                .order(props::name)
                .load(c)?)
        })?;
        lignes.into_iter().map(en_propriete).collect()
    }

    pub fn enregistrer_profil(&self, p: &Profil) -> Result<()> {
        self.ecrire(|c| {
            diesel::insert_into(bean_systems::table)
                .values((
                    bean_systems::machine.eq(&self.id),
                    bean_systems::idx.eq(p.index),
                    bean_systems::at.eq(p.at),
                    bean_systems::data.eq(serde_json::to_string(&p.data)?),
                ))
                .on_conflict((bean_systems::machine, bean_systems::idx))
                .do_update()
                .set((
                    bean_systems::at.eq(excluded(bean_systems::at)),
                    bean_systems::data.eq(excluded(bean_systems::data)),
                ))
                .execute(c)?;
            self.dater_import(c, p.at)
        })
    }

    pub fn profils(&self) -> Result<Vec<Profil>> {
        let lignes: Vec<(i64, i64, String)> = self.lire(|c| {
            Ok(bean_systems::table
                .filter(bean_systems::machine.eq(&self.id))
                .select((bean_systems::idx, bean_systems::at, bean_systems::data))
                .order(bean_systems::idx)
                .load(c)?)
        })?;
        lignes.into_iter().map(|(index, at, d)| Ok(Profil { index, at, data: analyser(&d)? })).collect()
    }

    /// Une réponse de la machine porte plusieurs compteurs : ils entrent tous, ou aucun.
    pub fn enregistrer_statistiques(&self, releve: &[(i64, i64)], at: i64) -> Result<()> {
        self.ecrire(|c| {
            for &(id, valeur) in releve {
                diesel::insert_into(stats::table)
                    .values((stats::machine.eq(&self.id), stats::id.eq(id), stats::value.eq(valeur), stats::at.eq(at)))
                    .on_conflict((stats::machine, stats::id))
                    .do_update()
                    .set((stats::value.eq(excluded(stats::value)), stats::at.eq(excluded(stats::at))))
                    .execute(c)?;
            }
            self.dater_import(c, at)
        })
    }

    pub fn statistiques(&self) -> Result<Vec<Statistique>> {
        self.lire(|c| {
            Ok(stats::table
                .filter(stats::machine.eq(&self.id))
                .select((stats::id, stats::value, stats::at))
                .order(stats::id)
                .load(c)?)
        })
    }

    /// Range un relevé de sommes de contrôle, le précédent passant dans `checksumsPrev`.
    ///
    /// Rend le précédent : c'est la paire qui dit ce qui a changé sur la machine.
    pub fn enregistrer_sommes(&self, releve: &Objet, at: i64) -> Result<Option<Objet>> {
        self.ecrire(|c| {
            let precedent: Option<Objet> = self.relire_meta(c, "checksums")?;
            if let Some(p) = &precedent {
                self.ecrire_meta(c, "checksumsPrev", &Value::Object(p.clone()), at)?;
            }
            let mut courant = Objet::new();
            courant.insert("at".into(), at.into());
            courant.extend(releve.clone());
            self.ecrire_meta(c, "checksums", &Value::Object(courant), at)?;
            self.dater_import(c, at)?;
            Ok(precedent)
        })
    }

    /// Range des réglages, par adresse, sans toucher aux autres. `source` dit d'où vient la valeur.
    pub fn noter_reglages(&self, releve: &[(u32, u32)], source: &str, at: i64) -> Result<()> {
        self.ecrire(|c| {
            let mut connus: Objet = self.relire_meta(c, "reglages")?.unwrap_or_default();
            for (adresse, valeur) in releve {
                connus.insert(adresse.to_string(), json!({ "value": valeur, "at": at, "source": source }));
            }
            self.ecrire_meta(c, "reglages", &Value::Object(connus), at)
        })
    }

    // --- données de l'utilisateur ---------------------------------------------------------------

    pub fn enregistrer_recette(&self, r: &Recette) -> Result<()> {
        let mut data = r.data.clone();
        data.insert("updatedAt".into(), r.at.into());
        self.lire(|c| {
            diesel::insert_into(recipes::table)
                .values((
                    recipes::machine.eq(&self.id),
                    recipes::id.eq(&r.id),
                    recipes::at.eq(r.at),
                    recipes::data.eq(serde_json::to_string(&data)?),
                ))
                .on_conflict((recipes::machine, recipes::id))
                .do_update()
                .set((recipes::at.eq(excluded(recipes::at)), recipes::data.eq(excluded(recipes::data))))
                .execute(c)?;
            Ok(())
        })
    }

    pub fn recettes(&self) -> Result<Vec<Recette>> {
        let lignes: Vec<(String, i64, String)> = self.lire(|c| {
            Ok(recipes::table
                .filter(recipes::machine.eq(&self.id))
                .select((recipes::id, recipes::at, recipes::data))
                .order(recipes::at)
                .load(c)?)
        })?;
        lignes.into_iter().map(|(id, at, d)| Ok(Recette { id, at, data: analyser(&d)? })).collect()
    }

    pub fn supprimer_recette(&self, id: &str) -> Result<bool> {
        self.lire(|c| Ok(diesel::delete(recipes::table.find((&self.id, id))).execute(c)? > 0))
    }

    pub fn enregistrer_image(&self, id: &str, image: &Image) -> Result<()> {
        self.lire(|c| {
            diesel::insert_into(bean_images::table)
                .values((
                    bean_images::machine.eq(&self.id),
                    bean_images::id.eq(id),
                    bean_images::mime.eq(&image.mime),
                    bean_images::bytes.eq(&image.octets),
                    bean_images::at.eq(image.at),
                ))
                .on_conflict((bean_images::machine, bean_images::id))
                .do_update()
                .set((
                    bean_images::mime.eq(excluded(bean_images::mime)),
                    bean_images::bytes.eq(excluded(bean_images::bytes)),
                    bean_images::at.eq(excluded(bean_images::at)),
                ))
                .execute(c)?;
            Ok(())
        })
    }

    pub fn image(&self, id: &str) -> Result<Option<Image>> {
        self.lire(|c| {
            Ok(bean_images::table
                .find((&self.id, id))
                .select((bean_images::mime, bean_images::bytes, bean_images::at))
                .first(c)
                .optional()?)
        })
    }

    /// Les images présentes et leur date, sans charger leurs octets.
    pub fn dates_images(&self) -> Result<Vec<(String, i64)>> {
        self.lire(|c| {
            Ok(bean_images::table
                .filter(bean_images::machine.eq(&self.id))
                .select((bean_images::id, bean_images::at))
                .order(bean_images::id)
                .load(c)?)
        })
    }

    pub fn supprimer_image(&self, id: &str) -> Result<bool> {
        self.lire(|c| Ok(diesel::delete(bean_images::table.find((&self.id, id))).execute(c)? > 0))
    }

    // --- ensemble -------------------------------------------------------------------------------

    pub fn comptes(&self) -> Result<Comptes> {
        self.lire(|c| self.compter(c))
    }

    /// Efface tout ce qui appartient à cette machine, clé LAN comprise, sans la retirer.
    pub fn reinitialiser(&self) -> Result<Comptes> {
        self.ecrire(|c| {
            let efface = self.compter(c)?;
            diesel::delete(props::table.filter(props::machine.eq(&self.id))).execute(c)?;
            diesel::delete(bean_systems::table.filter(bean_systems::machine.eq(&self.id))).execute(c)?;
            diesel::delete(stats::table.filter(stats::machine.eq(&self.id))).execute(c)?;
            diesel::delete(recipes::table.filter(recipes::machine.eq(&self.id))).execute(c)?;
            diesel::delete(bean_images::table.filter(bean_images::machine.eq(&self.id))).execute(c)?;
            diesel::delete(meta::table.filter(meta::machine.eq(&self.id))).execute(c)?;
            Ok(efface)
        })
    }

    fn compter(&self, c: &mut SqliteConnection) -> Result<Comptes> {
        Ok(Comptes {
            proprietes: props::table.filter(props::machine.eq(&self.id)).count().get_result(c)?,
            statistiques: stats::table.filter(stats::machine.eq(&self.id)).count().get_result(c)?,
            profils: bean_systems::table.filter(bean_systems::machine.eq(&self.id)).count().get_result(c)?,
            recettes: recipes::table.filter(recipes::machine.eq(&self.id)).count().get_result(c)?,
            images: bean_images::table.filter(bean_images::machine.eq(&self.id)).count().get_result(c)?,
        })
    }
}

fn en_propriete((nom, at, genre, data): (String, i64, Option<String>, String)) -> Result<Propriete> {
    Ok(Propriete { nom, at, genre, data: analyser(&data)? })
}
