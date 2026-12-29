//! La file de tâches d'une machine : l'ordonnanceur, et rien d'autre.
//!
//! La machine ne prend qu'**une** commande par visite : il n'y a jamais deux trames en vol. Une
//! [`Tache`] est une suite de [`Pas`], un pas étant ce qu'on sert lors d'une visite.
//!
//! Module pur : l'instant (en millisecondes) est toujours un paramètre. Il ne dit que *quoi* servir ;
//! la présence (`device_connected`) appartient au protocole et reste à l'appelant.

use std::collections::VecDeque;

use serde::{Serialize, Serializer};

/// Une tâche peut être suspendue, à une frontière de pas, par une tâche de rang strictement
/// supérieur. Une commande n'en coupe donc jamais une autre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rang {
    /// Réservé aux arrêts : jamais refusé, même file pleine.
    Urgent,
    Commande,
    Lecture,
    /// Ce qui ne périme pas (compteurs d'usage) laisse passer ce qu'on attend devant l'écran.
    LectureBasse,
}

impl Serialize for Rang {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_u8(*self as u8)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Genre {
    Lecture,
    Commande,
}

/// Échéance d'une lecture de propriété.
pub const DELAI_PROPRIETE: u64 = 8_000;
/// Échéance d'une lecture ECAM : la machine calcule parfois.
pub const DELAI_REPONSE: u64 = 12_000;
/// Sans aucun contact pendant ce temps, la machine est muette et toute la file est abandonnée.
pub const DELAI_MUET: u64 = 25_000;
/// Le même délai quand la machine répond sans venir, ou quand un arrêt attend : relevé sur une ECAM
/// réelle, elle refuse parfois les annonces 35 s, puis revient d'elle-même.
pub const DELAI_REFUS: u64 = 90_000;
/// Le même délai pour une commande qui n'est pas encore partie : sur une liaison Wi-Fi difficile, la
/// machine ne passe que toutes les 30 s. Pas plus : un café ne doit pas couler quand on est reparti.
pub const DELAI_COMMANDE: u64 = 60_000;
/// Un arrêt est redit, une visite sur deux : perdu, il laisserait couler. Moins souvent si rien ne coule.
const ENVOIS_ARRET: u32 = 3;
const ENVOIS_ARRET_SI_COULE: u32 = 6;
/// Avant cela, un « repos » peut dater d'avant la boisson qu'on arrête.
const REPOS_CREDIBLE: u64 = 5_000;
/// Au-delà, on refuse plutôt que de gonfler sans fin.
pub const FILE_MAX: usize = 32;
const FINIES_GARDEES: usize = 5;

/// Ce qui conclut un pas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Attente {
    /// La machine doit envoyer la propriété qui porte le nom du pas.
    Propriete,
    /// La machine doit répondre à cette commande ECAM.
    Reponse { trame: String, commande: u8 },
    /// Commande qui agit : rien ne revient. Le délai est une **présence à tenir**, et l'atteindre
    /// est un succès.
    Fenetre { trame: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EtatPas {
    Attente,
    Servi { a: u64 },
    Fait,
    Manque,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pas {
    pub nom: String,
    pub attente: Attente,
    delai: u64,
    etat: EtatPas,
    /// Déjà remis une fois en fin de tâche, faute de réponse.
    repris: bool,
}

impl Pas {
    pub fn new(nom: impl Into<String>, attente: Attente, delai: u64) -> Self {
        Self { nom: nom.into(), attente, delai, etat: EtatPas::Attente, repris: false }
    }

    fn attend_une_reponse(&self) -> bool {
        matches!(self.etat, EtatPas::Servi { .. }) && !matches!(self.attente, Attente::Fenetre { .. })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Etat {
    Attente,
    Encours,
    Faite,
    /// Tout a été livré, mais un arrêt a coupé ce qui devait se dérouler.
    Interrompue,
    Echouee,
    Annulee,
}

#[derive(Debug, Clone)]
pub struct Tache {
    numero: u64,
    libelle: String,
    rang: Rang,
    genre: Genre,
    /// Deux demandes de même clé sont LA MÊME demande. `None` pour toute commande qui agit :
    /// demander deux cafés n'est pas demander un café.
    cle: Option<String>,
    pas: Vec<Pas>,
    courant: usize,
    etat: Etat,
    creee: u64,
    demarree: Option<u64>,
    finie: Option<u64>,
    non_lus: usize,
    faits: usize,
    motif: Option<String>,
    repetitions: u32,
    coupee_par: Option<String>,
    preparation: Option<u8>,
    /// La machine a quitté le repos depuis que cette boisson est partie.
    a_coule: bool,
    /// Le profil que cette commande impose à la machine.
    profil: Option<u8>,
    /// Un arrêt : passe devant tout, se redit, et n'est réussi que si la machine revient au repos.
    arret: bool,
    envois: u32,
    premier_envoi: Option<u64>,
    /// La dernière visite a servi l'arrêt : la suivante demande l'état.
    vient_de_partir: bool,
    /// Ce qui tient la présence à la place de la demande d'état.
    soutien: Option<String>,
    /// Remplace les demandes du même genre qui ne sont pas parties : le dernier choix l'emporte.
    exclusive: bool,
}

impl Tache {
    pub fn new(libelle: impl Into<String>, rang: Rang, genre: Genre, pas: Vec<Pas>) -> Self {
        Self {
            numero: 0,
            libelle: libelle.into(),
            rang,
            genre,
            cle: None,
            pas,
            courant: 0,
            etat: Etat::Attente,
            creee: 0,
            demarree: None,
            finie: None,
            non_lus: 0,
            faits: 0,
            motif: None,
            repetitions: 1,
            coupee_par: None,
            preparation: None,
            a_coule: false,
            profil: None,
            arret: false,
            envois: 0,
            premier_envoi: None,
            vient_de_partir: false,
            soutien: None,
            exclusive: false,
        }
    }

    /// Fait couler cette boisson : un arrêt l'annule si elle n'est pas encore partie.
    pub fn qui_prepare(mut self, boisson: u8) -> Self {
        self.preparation = Some(boisson);
        self
    }

    pub fn qui_impose(mut self, profil: u8) -> Self {
        self.profil = Some(profil);
        self
    }

    pub fn qui_arrete(mut self) -> Self {
        self.arret = true;
        self
    }

    pub fn avec_soutien(mut self, trame: Option<String>) -> Self {
        self.soutien = trame;
        self
    }

    pub fn exclusive(mut self) -> Self {
        self.exclusive = true;
        self
    }

    pub fn avec_cle(mut self, cle: impl Into<String>) -> Self {
        self.cle = Some(cle.into());
        self
    }

    pub fn genre(&self) -> Genre {
        self.genre
    }

    pub fn libelle(&self) -> &str {
        &self.libelle
    }

    fn id(&self) -> String {
        format!("t{}", self.numero)
    }

    fn pas_courant(&self) -> Option<&Pas> {
        self.pas.get(self.courant)
    }

    /// Un pas servi qui attend sa réponse. Une fenêtre servie n'attend rien : sa trame est livrée.
    fn en_vol(&self) -> bool {
        self.pas_courant().is_some_and(Pas::attend_une_reponse)
    }

    fn est_partie(&self) -> bool {
        self.pas.iter().any(|p| p.etat != EtatPas::Attente)
    }

    /// L'arrêt doit-il être redit à cette visite ?
    fn a_redire(&mut self, coule: bool) -> bool {
        let plafond = if coule { ENVOIS_ARRET_SI_COULE } else { ENVOIS_ARRET };
        let servi = matches!(self.pas_courant(), Some(Pas { etat: EtatPas::Servi { .. }, .. }));
        self.arret && servi && self.envois < plafond && !std::mem::take(&mut self.vient_de_partir)
    }

    fn franchir(&mut self) {
        self.pas[self.courant].etat = EtatPas::Fait;
        self.faits += 1;
        self.courant += 1;
    }

    fn vue(&self) -> VueTache {
        VueTache {
            id: self.id(),
            label: self.libelle.clone(),
            rang: self.rang,
            genre: self.genre,
            etat: self.etat,
            total: self.pas.len(),
            faits: self.faits,
            non_lus: self.non_lus,
            pas_courant: self.pas_courant().filter(|_| self.etat == Etat::Encours).map(|p| p.nom.clone()),
            repris: self.pas.iter().filter(|p| p.repris).count(),
            motif: self.motif.clone(),
            repetitions: self.repetitions,
            cree_a: self.creee,
            demarre_a: self.demarree,
            fini_a: self.finie,
            preparation: self.preparation,
            partie: self.est_partie(),
        }
    }
}

/// Mêmes champs que l'API de la version Node.js.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VueTache {
    pub id: String,
    pub label: String,
    pub rang: Rang,
    pub genre: Genre,
    pub etat: Etat,
    pub total: usize,
    pub faits: usize,
    pub non_lus: usize,
    pub pas_courant: Option<String>,
    pub repris: usize,
    pub motif: Option<String>,
    pub repetitions: u32,
    pub cree_a: u64,
    pub demarre_a: Option<u64>,
    pub fini_a: Option<u64>,
    /// La boisson que cette tâche fait couler.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preparation: Option<u8>,
    /// La machine en a reçu au moins une partie : même annulée, elle a pu agir.
    pub partie: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct VueFile {
    pub encours: Option<VueTache>,
    pub attente: Vec<VueTache>,
    /// Les dernières terminées, la plus récente d'abord : un échec doit rester visible.
    pub finies: Vec<VueTache>,
    pub total: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Enfilee {
    pub id: String,
    /// Nombre de tâches devant elle.
    pub position: usize,
    /// Une demande identique attendait déjà.
    pub fusionnee: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Refusee {
    #[error("file pleine ({FILE_MAX} tâches en attente) : réessayer quand elle se sera écoulée")]
    FilePleine,
    /// Deux écrans, ou un assistant, demandent presque ensemble : un seul café doit couler.
    #[error("une préparation est déjà en cours : attendre sa fin, ou l'arrêter")]
    DejaEnPreparation,
}

#[derive(Debug, PartialEq, Eq)]
pub enum AServir<'a> {
    Pas {
        tache: &'a str,
        pas: &'a Pas,
        /// Le profil que la machine prend avec cette trame.
        profil: Option<u8>,
    },
    /// Le pas est parti : tenir la présence, avec cette trame s'il y en a une.
    Soutien(Option<&'a str>),
    Rien,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Evenement {
    /// Aucun contact : la tâche échoue et les `restantes` sont annulées avec elle.
    Muette {
        id: String,
        libelle: String,
        restantes: usize,
    },
    Repris {
        id: String,
        pas: String,
    },
    Perdu {
        id: String,
        pas: String,
    },
    Finie {
        id: String,
        libelle: String,
        etat: Etat,
        faits: usize,
        motif: Option<String>,
    },
}

#[derive(Debug, Default)]
pub struct File {
    sequence: u64,
    /// Seule la tête a le droit d'être servie.
    liste: Vec<Tache>,
    finies: VecDeque<Tache>,
    dernier_contact: u64,
    /// La machine a répondu, sans venir pour autant.
    dernier_signe: Option<u64>,
    /// Le dernier état reçu dit-il la machine au repos, et quand ?
    repos: Option<(bool, u64)>,
}

impl File {
    /// Un arrêt attend encore de partir : rien ne doit le retarder.
    pub fn urgence(&self) -> bool {
        self.liste
            .iter()
            .any(|t| t.rang == Rang::Urgent && t.pas_courant().is_some_and(|p| matches!(p.etat, EtatPas::Attente)))
    }

    pub fn est_vide(&self) -> bool {
        self.liste.is_empty()
    }

    pub fn vue(&self) -> VueFile {
        let (encours, attente) = match self.liste.split_first() {
            Some((tete, reste)) if tete.etat == Etat::Encours => (Some(tete.vue()), reste),
            _ => (None, self.liste.as_slice()),
        };
        VueFile {
            encours,
            attente: attente.iter().map(Tache::vue).collect(),
            finies: self.finies.iter().map(Tache::vue).collect(),
            total: self.liste.len(),
        }
    }

    /// Une boisson est demandée, ou coule encore. Sa tâche dure plus qu'elle : revenue au repos après
    /// avoir coulé, elle a fini ; au repos avant, elle n'a pas commencé.
    fn prepare(&self) -> bool {
        let au_repos = matches!(self.repos, Some((true, _)));
        self.liste.iter().any(|t| t.preparation.is_some() && t.pas_courant().is_some() && !(t.a_coule && au_repos))
    }

    /// Ajoute une tâche à sa place, ou la fond dans une demande identique **encore en attente**.
    ///
    /// # Errors
    ///
    /// File pleine, sauf pour un arrêt : c'est le seul geste qui agit sur une machine qui coule. Ou une
    /// boisson demandée avant la fin de la précédente.
    pub fn enfiler(&mut self, mut tache: Tache, maintenant: u64) -> Result<Enfilee, Refusee> {
        if tache.preparation.is_some() && self.prepare() {
            return Err(Refusee::DejaEnPreparation);
        }
        if tache.rang == Rang::Urgent {
            // Une boisson demandée juste avant coulerait sinon juste après l'arrêt.
            while let Some(i) = self.liste.iter().position(|t| t.preparation.is_some() && !t.est_partie()) {
                self.finir(i, Etat::Annulee, Some(format!("annulée par « {} »", tache.libelle)), maintenant);
            }
        }
        if tache.arret
            && let Some(i) = self.liste.iter().position(|t| t.arret)
        {
            // Redemandé : il repart tout de suite, au lieu d'attendre la fin du premier.
            let t = &mut self.liste[i];
            (t.pas, t.courant, t.faits, t.envois, t.premier_envoi) = (tache.pas, 0, 0, 0, None);
            t.demarree = t.demarree.map(|_| maintenant);
            let numero = t.numero;
            return Ok(self.enfilee(numero, true));
        }
        if tache.exclusive {
            while let Some(i) = self.liste.iter().position(|t| t.exclusive && t.cle != tache.cle && !t.est_partie()) {
                self.finir(i, Etat::Annulee, Some(format!("remplacée par « {} »", tache.libelle)), maintenant);
            }
        }
        let jumelle = tache
            .cle
            .as_ref()
            .and_then(|cle| self.liste.iter().position(|t| t.cle.as_ref() == Some(cle) && t.etat == Etat::Attente));
        if let Some(i) = jumelle {
            let numero = self.liste[i].numero;
            // Elle prend le rang le plus élevé des deux, sinon une demande pressée attendrait au fond.
            if tache.rang < self.liste[i].rang {
                let mut jumelle = self.liste.remove(i);
                jumelle.rang = tache.rang;
                self.placer(jumelle);
            }
            return Ok(self.enfilee(numero, true));
        }
        if tache.rang != Rang::Urgent && self.liste.len() >= FILE_MAX {
            return Err(Refusee::FilePleine);
        }
        self.sequence += 1;
        tache.numero = self.sequence;
        tache.creee = maintenant;
        self.placer(tache);
        Ok(self.enfilee(self.sequence, false))
    }

    fn enfilee(&self, numero: u64, fusionnee: bool) -> Enfilee {
        let position = self.liste.iter().position(|t| t.numero == numero).unwrap_or_default();
        Enfilee { id: format!("t{numero}"), position, fusionnee }
    }

    /// Ce qu'il faut servir lors de cette visite.
    pub fn a_servir(&mut self, maintenant: u64) -> AServir<'_> {
        self.reclasser();
        let Some(tete) = self.liste.first_mut() else { return AServir::Rien };
        demarrer(tete, maintenant);
        let coule = matches!(self.repos, Some((false, a)) if tete.premier_envoi.is_some_and(|envoi| a >= envoi));
        let redire = tete.a_redire(coule);
        let Some(pas) = tete.pas.get_mut(tete.courant) else { return AServir::Rien };
        if pas.etat == EtatPas::Attente {
            pas.etat = EtatPas::Servi { a: maintenant };
        } else if !redire {
            return AServir::Soutien(tete.soutien.as_deref());
        }
        if tete.arret {
            tete.envois += 1;
            tete.premier_envoi.get_or_insert(maintenant);
            tete.vient_de_partir = true;
        }
        AServir::Pas { tache: &tete.libelle, pas, profil: tete.profil }
    }

    /// La machine a envoyé cette propriété. Vrai si un pas l'attendait.
    pub fn propriete_recue(&mut self, nom: &str, maintenant: u64) -> bool {
        self.apparier(maintenant, |p| p.attente == Attente::Propriete && p.nom == nom)
    }

    /// La machine a répondu à cette commande ECAM. Vrai si un pas l'attendait.
    ///
    /// L'appariement se fait sur la commande : une réponse tardive, ou un état poussé spontanément,
    /// ne doit pas déclarer lu ce qui ne l'a pas été.
    pub fn reponse_recue(&mut self, recue: u8, maintenant: u64) -> bool {
        self.apparier(maintenant, |p| matches!(p.attente, Attente::Reponse { commande, .. } if commande == recue))
    }

    /// Toute tâche, pas seulement la tête : une tâche suspendue peut recevoir sa réponse.
    fn apparier(&mut self, maintenant: u64, convient: impl Fn(&Pas) -> bool) -> bool {
        self.contact(maintenant);
        let trouvee = self
            .liste
            .iter_mut()
            .find(|t| t.pas_courant().is_some_and(|p| matches!(p.etat, EtatPas::Servi { .. }) && convient(p)));
        trouvee.map(Tache::franchir).is_some()
    }

    /// Toute visite prouve que la machine est là, même si elle ne conclut aucun pas.
    pub fn contact(&mut self, maintenant: u64) {
        self.dernier_contact = maintenant;
    }

    /// La machine a répondu à notre annonce, même pour la refuser : elle n'est pas éteinte.
    pub fn signe(&mut self, maintenant: u64) {
        self.dernier_signe = Some(maintenant);
    }

    /// La machine a donné son état : c'est la seule preuve qu'un arrêt a porté.
    pub fn etat_recu(&mut self, au_repos: bool, maintenant: u64) {
        self.repos = Some((au_repos, maintenant));
        if !au_repos {
            for t in self.liste.iter_mut().filter(|t| t.preparation.is_some() && t.est_partie()) {
                t.a_coule = true;
            }
        }
        if au_repos
            && let Some(tete) = self.liste.first_mut()
            && tete.arret
            && tete.envois > 1
            && tete.pas_courant().is_some()
            && tete.premier_envoi.is_some_and(|envoi| maintenant.saturating_sub(envoi) >= REPOS_CREDIBLE)
        {
            tete.franchir();
        }
    }

    /// Fait passer le temps : échéances, reprises, fins, machine muette.
    ///
    /// Ne juge que la tête : une tâche suspendue ne doit pas mourir d'une attente imposée. À appeler
    /// régulièrement, même si la machine ne vient pas — c'est justement ce cas qu'il faut voir.
    pub fn tic(&mut self, maintenant: u64) -> Vec<Evenement> {
        self.reclasser();
        let Some(tete) = self.liste.first_mut() else { return Vec::new() };
        demarrer(tete, maintenant);

        let depuis = tete.demarree.unwrap_or(0).max(self.dernier_contact);
        let vivante = self.dernier_signe.is_some_and(|a| maintenant.saturating_sub(a) <= DELAI_MUET);
        // Jamais servie, elle n'a rien pu faire : ce n'est pas la même nouvelle qu'une issue inconnue.
        let jamais_partie = tete.genre == Genre::Commande && !tete.est_partie();
        let patience = match (vivante || tete.arret, jamais_partie) {
            (true, _) => DELAI_REFUS,
            (false, true) => DELAI_COMMANDE,
            (false, false) => DELAI_MUET,
        };
        if maintenant.saturating_sub(depuis) > patience {
            let (id, libelle, restantes) = (tete.id(), tete.libelle.clone(), self.liste.len() - 1);
            let etat = if jamais_partie { Etat::Annulee } else { Etat::Echouee };
            self.finir(0, etat, Some("muette".into()), maintenant);
            self.annuler(None, "muette", maintenant);
            return vec![Evenement::Muette { id, libelle, restantes }];
        }

        let mut evenements = Vec::new();
        if let Some(pas) = tete.pas.get_mut(tete.courant) {
            let EtatPas::Servi { a } = pas.etat else { return evenements };
            if maintenant.saturating_sub(a) <= pas.delai {
                return evenements;
            }
            if tete.arret {
                let depuis_l_envoi =
                    self.repos.filter(|(_, recu)| tete.premier_envoi.is_some_and(|envoi| *recu >= envoi));
                let motif = match depuis_l_envoi {
                    Some((true, _)) => None,
                    Some((false, _)) => Some("la machine ne s'est pas dite au repos"),
                    None => Some("la machine n'a pas confirmé"),
                };
                if let Some(motif) = motif {
                    let (id, libelle, faits) = (tete.id(), tete.libelle.clone(), tete.faits);
                    self.finir(0, Etat::Echouee, Some(motif.into()), maintenant);
                    return vec![Evenement::Finie {
                        id,
                        libelle,
                        etat: Etat::Echouee,
                        faits,
                        motif: Some(motif.into()),
                    }];
                }
            }
            let (id, nom) = (format!("t{}", tete.numero), pas.nom.clone());
            if matches!(pas.attente, Attente::Fenetre { .. }) {
                tete.franchir();
            } else {
                pas.etat = EtatPas::Manque;
                if pas.repris {
                    tete.non_lus += 1;
                    evenements.push(Evenement::Perdu { id, pas: nom });
                } else {
                    // Une seconde chance, en fin de tâche pour ne pas bloquer les pas suivants.
                    let reprise = Pas { etat: EtatPas::Attente, repris: true, ..pas.clone() };
                    tete.pas.push(reprise);
                    evenements.push(Evenement::Repris { id, pas: nom });
                }
                tete.courant += 1;
            }
            if tete.courant < tete.pas.len() {
                return evenements;
            }
        }
        evenements.push(self.conclure(maintenant));
        evenements
    }

    /// Annule une tâche, ou toutes. Elles rejoignent les terminées avec leur motif.
    ///
    /// Une boisson déjà partie n'est pas annulée pour autant : elle coule peut-être, et le dit.
    pub fn annuler(&mut self, id: Option<&str>, motif: &str, maintenant: u64) -> usize {
        self.retirer(|t| id.is_none_or(|id| t.id() == id), motif, maintenant)
    }

    /// Annule tout, sauf un arrêt : il protège quelqu'un, et finit de lui-même.
    pub fn annuler_sauf_arret(&mut self, motif: &str, maintenant: u64) -> usize {
        self.retirer(|t| !t.arret, motif, maintenant)
    }

    fn retirer(&mut self, convient: impl Fn(&Tache) -> bool, motif: &str, maintenant: u64) -> usize {
        let mut retirees = 0;
        while let Some(i) = self.liste.iter().position(&convient) {
            let t = &self.liste[i];
            let (etat, motif) = match (t.preparation.is_some() && t.est_partie(), &t.coupee_par) {
                (false, _) => (Etat::Annulee, motif.into()),
                (true, Some(arret)) => (Etat::Interrompue, format!("coupée par « {arret} »")),
                (true, None) => (Etat::Echouee, format!("déjà envoyée, suivi abandonné ({motif})")),
            };
            self.finir(i, etat, Some(motif), maintenant);
            retirees += 1;
        }
        retirees
    }

    /// Annule ce qui agirait sur la machine et n'est pas parti. Les lectures et les arrêts restent.
    pub fn annuler_commandes(&mut self, motif: &str, maintenant: u64) -> usize {
        let mut annulees = 0;
        while let Some(i) =
            self.liste.iter().position(|t| t.genre == Genre::Commande && t.rang != Rang::Urgent && !t.est_partie())
        {
            self.finir(i, Etat::Annulee, Some(motif.into()), maintenant);
            annulees += 1;
        }
        annulees
    }

    /// Place une tâche devant la première de rang plus faible — jamais devant une tête en vol, dont
    /// la réponse pourrait alors être attribuée à l'intruse. Sauf un arrêt, qui n'attend aucune réponse.
    fn placer(&mut self, tache: Tache) {
        let tete = self.liste.first().map(|t| t.numero);
        let debut = usize::from(!tache.arret && self.liste.first().is_some_and(Tache::en_vol));
        let i = self.liste.iter().skip(debut).position(|t| t.rang > tache.rang);
        self.liste.insert(i.map_or(self.liste.len(), |i| i + debut), tache);
        self.ceder(tete);
    }

    /// À une frontière de pas, l'ordre des rangs redevient la loi. Tri stable : premier arrivé,
    /// premier servi à rang égal.
    fn reclasser(&mut self) {
        let Some(tete) = self.liste.first() else { return };
        let numero = tete.numero;
        if !tete.en_vol() {
            self.liste.sort_by_key(|t| t.rang);
        }
        self.ceder(Some(numero));
    }

    /// L'ancienne tête a perdu sa place : si elle tenait une fenêtre, sa commande est livrée et ce
    /// pas est accompli. Si c'est un arrêt qui l'a délogée, elle se conclura interrompue.
    fn ceder(&mut self, ancienne: Option<u64>) {
        let Some(nouvelle) = self.liste.first() else { return };
        if ancienne.is_none_or(|n| n == nouvelle.numero) {
            return;
        }
        let arret = (nouvelle.rang == Rang::Urgent).then(|| nouvelle.libelle.clone());
        let Some(t) = self.liste.iter_mut().find(|t| Some(t.numero) == ancienne) else { return };
        let tenait_une_fenetre = t
            .pas_courant()
            .is_some_and(|p| matches!(p.attente, Attente::Fenetre { .. }) && matches!(p.etat, EtatPas::Servi { .. }));
        if tenait_une_fenetre {
            t.franchir();
            t.coupee_par = arret.or(t.coupee_par.take());
        }
    }

    /// Fin normale de la tête.
    fn conclure(&mut self, maintenant: u64) -> Evenement {
        let tete = &self.liste[0];
        let (etat, motif) = match (tete.non_lus, &tete.coupee_par) {
            (0, None) => (Etat::Faite, None),
            (0, Some(arret)) => (Etat::Interrompue, Some(format!("fenêtre coupée par « {arret} »"))),
            (n, _) => (Etat::Echouee, Some(format!("{n} sans réponse"))),
        };
        let (id, libelle, faits) = (tete.id(), tete.libelle.clone(), tete.faits);
        self.finir(0, etat, motif.clone(), maintenant);
        Evenement::Finie { id, libelle, etat, faits, motif }
    }

    /// Range une tâche parmi les terminées. Celles de même clé se replient sur le dernier verdict,
    /// avec leur compte : cinq échecs suivis d'un succès ne doivent pas se lire comme un incident.
    fn finir(&mut self, i: usize, etat: Etat, motif: Option<String>, maintenant: u64) {
        let mut tache = self.liste.remove(i);
        tache.etat = etat;
        tache.motif = motif;
        tache.finie = Some(maintenant);
        if tache.cle.is_some()
            && let Some(j) = self.finies.iter().position(|t| t.cle == tache.cle)
            && let Some(precedente) = self.finies.remove(j)
        {
            tache.repetitions = precedente.repetitions + 1;
        }
        self.finies.push_front(tache);
        // Le dernier arrêt et la dernière boisson restent quoi qu'il arrive : l'interface en tire ses
        // alertes, et une machine muette range d'un coup toutes les lectures par-dessus.
        while self.finies.len() > FINIES_GARDEES {
            let arret = self.finies.iter().position(|t| t.arret);
            let boisson = self.finies.iter().position(|t| t.preparation.is_some());
            let Some(i) = (0..self.finies.len()).rev().find(|i| Some(*i) != arret && Some(*i) != boisson) else {
                break;
            };
            self.finies.remove(i);
        }
    }
}

/// Une tâche démarre en atteignant la tête, pas en étant servie : sinon une machine qui ne vient
/// jamais ne serait jamais déclarée muette.
fn demarrer(tache: &mut Tache, maintenant: u64) {
    if tache.etat == Etat::Attente {
        tache.etat = Etat::Encours;
        tache.demarree = Some(maintenant);
    }
}
