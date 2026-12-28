//! Ce qu'il faut pour parler à une machine : son adresse et sa clé LAN.
//!
//! La clé, le mot de passe et les jetons du compte ne figurent dans aucune réponse ni aucun journal.

use coffeelink_core::recettes::{NOMS_PROFILS, NOMS_RECETTES, SERIE};
use coffeelink_runtime::{Runtime, Sonde};
use coffeelink_store::Base;
use laravel::http::{IntoResponse, StatusCode};
use laravel::prelude::*;
use serde_json::{Value, json};

use super::machines::en_base;
use super::{Cible, erreur, inconnue, maintenant, refuser};
use crate::cloud::{CleTrouvee, Cloud, Echec, Identifiants};
use crate::parc::{Parc, source_cle};

/// La session du compte De'Longhi, commune à toutes les machines. Un secret.
pub(super) const SESSION: &str = "aylaRefresh";

pub(super) const ADRESSE_INVALIDE: &str =
    "adresse invalide : attendu une IPv4 ou un nom d'hôte, sans schéma ni port ni chemin.";
/// L'adresse d'une machine a changé pendant qu'on l'interrogeait.
pub(super) const AILLEURS: &str = "la machine a été modifiée entre-temps : recommencer";

pub(super) fn est_un_hote(v: &str) -> bool {
    let bord = |o: Option<&u8>| o.is_some_and(u8::is_ascii_alphanumeric);
    let octets = v.as_bytes();
    octets.len() <= 253
        && bord(octets.first())
        && bord(octets.last())
        && octets.iter().all(|o| o.is_ascii_alphanumeric() || matches!(o, b'.' | b'-'))
}

// --- sonde ----------------------------------------------------------------------------------------

/// Demande à la machine qui elle est, et retient son numéro de série. `None` si elle a disparu.
pub(super) async fn sonder(
    parc: &Inject<Parc>,
    runtime: &Runtime,
    base: &Inject<Base>,
    id: &str,
) -> laravel::Result<Option<Sonde>> {
    let Ok(sonde) = runtime.sonder(id).await else { return Ok(None) };
    if let Some(dsn) = sonde.dsn.clone() {
        let (id, hote) = (id.to_owned(), sonde.hote.clone());
        en_base(parc, runtime, base, move |parc, runtime, base| {
            parc.modifier(runtime, base, || {
                // Le numéro d'un ancien appareil ne doit pas être attribué à la nouvelle adresse.
                match parc.liaison(base, &id)? {
                    Some(liaison) if liaison.ip == hote => base.machine(&id).definir_dsn(&dsn, maintenant()),
                    _ => Ok(()),
                }
            })
        })
        .await?;
    }
    Ok(Some(sonde))
}

/// Trois verdicts : personne ne répond, quelque chose d'autre répond, ou c'est bien une machine.
pub(super) fn decrire(sonde: &Sonde) -> Value {
    json!({
        "reachable": sonde.statut.is_some(),
        "isMachine": sonde.dsn.is_some(),
        "status": sonde.statut,
        "error": sonde.erreur,
    })
}

/// Pourquoi le numéro de série manque : chaque cause a sa réparation.
fn sans_dsn(sonde: Option<&Sonde>) -> String {
    let motif = match sonde {
        Some(Sonde { hote: Some(hote), statut: Some(statut), .. }) => format!(
            "quelque chose répond à {hote} (HTTP {statut}) sans annoncer de numéro de série : \
             ce n'est probablement pas la machine à café. Vérifier l'adresse."
        ),
        Some(Sonde { hote: Some(hote), erreur, .. }) => format!(
            "la machine n'a pas répondu à {hote} ({}). Son numéro ne se lit que sur elle : vérifier qu'elle est \
             sous tension et joignable, ou définir MACHINE_DSN.",
            erreur.as_deref().unwrap_or("sans détail")
        ),
        _ => "aucune adresse n'est enregistrée : renseigner d'abord celle de la machine.".into(),
    };
    format!("numéro de série inconnu, et la clé est rangée sous ce numéro : {motif}")
}

/// Demande le modèle et les noms qui n'ont jamais été lus, dès que l'adresse et la clé sont là.
///
/// Rien que des lectures ; `None` s'il n'y a rien à lire ou si la liaison est encore impossible.
async fn premiere_lecture(
    parc: &Inject<Parc>,
    runtime: &Runtime,
    base: &Inject<Base>,
    id: &str,
) -> laravel::Result<Option<Vec<String>>> {
    let cible = id.to_owned();
    let noms = en_base(parc, runtime, base, move |_, _, base| {
        let machine = base.machine(&cible);
        let mut noms = Vec::new();
        if machine.meta::<Value>("model")?.is_none() {
            noms.push(SERIE.to_owned());
        }
        for nom in NOMS_PROFILS.iter().chain(&NOMS_RECETTES) {
            if machine.propriete(nom)?.is_none() {
                noms.push((*nom).to_owned());
            }
        }
        Ok(noms)
    })
    .await?;
    if noms.is_empty() {
        return Ok(None);
    }
    let demande = runtime.lire_proprietes(Some(id), "Première lecture (modèle et noms)", &noms);
    Ok(demande.is_ok().then_some(noms))
}

// --- adresse --------------------------------------------------------------------------------------

pub async fn adresse(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    parc: Inject<Parc>,
    Query(cible): Query<Cible>,
) -> laravel::Result<Response> {
    let id = match runtime.identifiant(cible.machine.as_deref()) {
        Ok(id) => id,
        Err(refus) => return Ok(refuser(&refus)),
    };
    let resume = en_base(&parc, &runtime, &base, move |parc, runtime, base| {
        Ok(parc.resumes(base, &runtime.vue())?.into_iter().find(|m| m["id"] == id))
    })
    .await?
    .unwrap_or_default();
    let (serveur, port) = parc.serveur();
    Ok(Json(json!({
        "ip": resume["ip"],
        "source": resume["ipSource"],
        "envForced": resume["envForced"]["ip"],
        "cachedAt": resume["ipCachedAt"],
        "dsn": resume["dsn"],
        "dsnSource": resume["dsnSource"],
        "serverIp": serveur,
        "serverPort": port,
    }))
    .into_response())
}

/// Enregistre l'adresse, puis la teste : une adresse muette doit être signalée tout de suite.
pub async fn definir_adresse(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    parc: Inject<Parc>,
    Query(cible): Query<Cible>,
    request: Request,
) -> laravel::Result<Response> {
    let corps: Value = request.json()?;
    let id = match runtime.identifiant(cible.machine.as_deref()) {
        Ok(id) => id,
        Err(refus) => return Ok(refuser(&refus)),
    };
    let ip = corps["ip"].as_str().unwrap_or_default().trim().to_owned();
    if !est_un_hote(&ip) {
        return Ok(erreur(StatusCode::BAD_REQUEST, ADRESSE_INVALIDE));
    }
    let (cle, voulue) = (id.clone(), ip.clone());
    let changee = en_base(&parc, &runtime, &base, move |parc, runtime, base| {
        parc.modifier(runtime, base, || {
            let Some(avant) = parc.liaison(base, &cle)? else { return Ok(None) };
            let changee = avant.ip.as_ref() != Some(&voulue);
            if changee && parc.impose(&cle).ip {
                return Ok(Some(Err(())));
            }
            let (machine, at) = (base.machine(&cle), maintenant());
            // Une autre adresse peut être un autre appareil : son numéro est à relire. Une première
            // adresse ne dit rien de tel.
            if changee && avant.ip.is_some() {
                machine.effacer_meta("dsn")?;
            }
            machine.definir_meta("machineIp", &json!({ "value": voulue, "at": at }), at)?;
            Ok(Some(Ok(changee)))
        })
    })
    .await?;
    let changee = match changee {
        Some(Ok(changee)) => changee,
        Some(Err(())) => {
            let message = "MACHINE_IP impose l'adresse de cette machine : la retirer de l'environnement du serveur, \
                           puis le redémarrer, pour la choisir ici";
            return Ok(erreur(StatusCode::CONFLICT, message));
        }
        None => return Ok(inconnue(&id)),
    };
    runtime.noter(&id, "adresse", format!("{} : {ip}", if changee { "enregistrée" } else { "confirmée" }));
    let Some(sonde) = sonder(&parc, &runtime, &base, &id).await? else { return Ok(inconnue(&id)) };
    let lecture = premiere_lecture(&parc, &runtime, &base, &id).await?;
    let (cle, impose) = (id.clone(), parc.impose(&id));
    let liaison =
        en_base(&parc, &runtime, &base, move |parc, _, base| Ok(parc.liaison(base, &cle)?.map(|l| (l.ip, l.dsn))))
            .await?;
    let Some((ip, dsn)) = liaison else { return Ok(inconnue(&id)) };
    Ok(Json(json!({
        "ok": true,
        "ip": ip,
        "source": if impose.ip { "MACHINE_IP (environnement)" } else { "saisie dans l'interface" },
        "changed": changee,
        "probe": decrire(&sonde),
        "dsnSource": match (impose.dsn, dsn.is_some()) {
            (true, _) => "MACHINE_DSN (environnement)",
            (false, true) => "lu sur la machine",
            (false, false) => "inconnu",
        },
        "dsn": dsn,
        "initialRead": lecture,
    }))
    .into_response())
}

pub async fn oublier_adresse(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    parc: Inject<Parc>,
    Query(cible): Query<Cible>,
) -> laravel::Result<Response> {
    let id = match runtime.identifiant(cible.machine.as_deref()) {
        Ok(id) => id,
        Err(refus) => return Ok(refuser(&refus)),
    };
    let cle = id.clone();
    let (retiree, reste) = en_base(&parc, &runtime, &base, move |parc, runtime, base| {
        let retiree = parc.modifier(runtime, base, || base.machine(&cle).effacer_meta("machineIp"))?;
        Ok((retiree, parc.liaison(base, &cle)?.and_then(|l| l.ip)))
    })
    .await?;
    runtime.noter(&id, "adresse", if retiree { "oubliée" } else { "déjà absente" });
    let source = if reste.is_some() { "MACHINE_IP (environnement)" } else { "inconnue" };
    Ok(Json(json!({ "removed": retiree, "ip": reste, "source": source })).into_response())
}

// --- clé LAN --------------------------------------------------------------------------------------

/// Dit si la clé est là et d'où elle vient. Son numéro circule en clair ; elle, jamais.
pub async fn cle(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    parc: Inject<Parc>,
    Query(cible): Query<Cible>,
) -> laravel::Result<Response> {
    let id = match runtime.identifiant(cible.machine.as_deref()) {
        Ok(id) => id,
        Err(refus) => return Ok(refuser(&refus)),
    };
    let resume = en_base(&parc, &runtime, &base, move |parc, runtime, base| {
        Ok(parc.resumes(base, &runtime.vue())?.into_iter().find(|m| m["id"] == id))
    })
    .await?
    .unwrap_or_default();
    Ok(Json(json!({
        "set": resume["lanKeySet"],
        "keyId": resume["lanKeyId"],
        "source": resume["lanKeySource"],
        "cachedAt": resume["lanKeyCachedAt"],
        "missingConfig": [],
        "dsn": resume["dsn"],
    }))
    .into_response())
}

/// Demande la clé au compte De'Longhi. Le mot de passe ne sert que le temps de cette requête.
pub async fn decouvrir_cle(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    parc: Inject<Parc>,
    cloud: Inject<Cloud>,
    Query(cible): Query<Cible>,
    request: Request,
) -> laravel::Result<Response> {
    let corps: Value = request.json()?;
    let id = match runtime.identifiant(cible.machine.as_deref()) {
        Ok(id) => id,
        Err(refus) => return Ok(refuser(&refus)),
    };
    let qui = Identifiants::lire(&corps);
    if !qui.complets() && !qui.absents() {
        return Ok(erreur(StatusCode::BAD_REQUEST, "e-mail et mot de passe requis (ou un jwt)"));
    }
    // Avant de confier un mot de passe à qui que ce soit : la clé trouvée ne servirait pas.
    if parc.impose(&id).cle_lan {
        let message = "LANIP_KEY impose la clé de cette machine : la retirer de l'environnement du serveur, puis le \
                       redémarrer, pour la récupérer ici";
        return Ok(erreur(StatusCode::CONFLICT, message));
    }
    match decouvrir(&runtime, &base, &parc, &cloud, &id, &qui, corps["remember"] == true).await? {
        Ok(reponse) => Ok(reponse),
        Err(echec) => {
            runtime.noter(&id, "clé LAN", format!("échec de la découverte ({echec})"));
            Ok(erreur(StatusCode::BAD_GATEWAY, &echec.to_string()))
        }
    }
}

async fn decouvrir(
    runtime: &Runtime,
    base: &Inject<Base>,
    parc: &Inject<Parc>,
    cloud: &Cloud,
    id: &str,
    qui: &Identifiants,
    memoriser: bool,
) -> laravel::Result<Result<Response, Echec>> {
    // Une fois mémorisé, ce numéro dispense de joindre la machine.
    let (cle, connu) = (id.to_owned(), |l: coffeelink_runtime::ConfigMachine| l.dsn);
    let mut dsn =
        en_base(parc, runtime, base, move |parc, _, base| Ok(parc.liaison(base, &cle)?.and_then(connu))).await?;
    if dsn.is_none() {
        let sonde = sonder(parc, runtime, base, id).await?;
        dsn = sonde.as_ref().and_then(|s| s.dsn.clone());
        if dsn.is_none() {
            return Ok(Err(Echec::Refuse(sans_dsn(sonde.as_ref()))));
        }
    }
    let dsn = dsn.unwrap_or_default();

    let acces = match acceder(runtime, base, parc, cloud, id, qui, memoriser).await? {
        Ok(Some(acces)) => acces,
        Ok(None) => {
            let message = json!({
                "error": "e-mail et mot de passe requis (ou un jwt) : aucune session du compte n'est mémorisée",
                "needsCredentials": true,
            });
            return Ok(Ok((StatusCode::BAD_REQUEST, Json(message)).into_response()));
        }
        Err(echec) => return Ok(Err(echec)),
    };
    let trouvee = match cloud.cle_lan(&acces, &dsn).await {
        Ok(trouvee) => trouvee,
        Err(echec) => return Ok(Err(echec)),
    };
    let CleTrouvee { cle: secret, id: numero, statut, maintien } = trouvee;
    let (longueur, cible) = (secret.len(), id.to_owned());
    let changee = en_base(parc, runtime, base, move |parc, runtime, base| {
        parc.modifier(runtime, base, || {
            // Le compte a pris plusieurs secondes : la clé d'un appareil n'irait pas à un autre.
            let Some(avant) = parc.liaison(base, &cible)?.filter(|l| l.dsn.as_ref() == Some(&dsn)) else {
                return Ok(None);
            };
            let changee = avant.cle_lan != secret || avant.cle_lan_id != Some(numero);
            base.machine(&cible).definir_cle_lan(&secret, numero, maintenant())?;
            Ok(Some(changee))
        })
    })
    .await?;
    let Some(changee) = changee else { return Ok(Ok(erreur(StatusCode::CONFLICT, AILLEURS))) };
    let suite = if changee { "enregistrée" } else { "confirmée" };
    runtime.noter(id, "clé LAN", format!("{suite} (numéro {numero}, {})", qui.origine()));
    let lecture = premiere_lecture(parc, runtime, base, id).await?;
    let session = en_base(parc, runtime, base, |_, _, base| base.reglage::<Value>(SESSION)).await?;
    Ok(Ok(Json(json!({
        "ok": true,
        "keyId": numero,
        "keyLength": longueur,
        "lanStatus": statut,
        "keepAlive": maintien,
        "changed": changee,
        "source": source_cle(parc.impose(id), true),
        "initialRead": lecture,
        // Ayla ne rend pas toujours de quoi mémoriser la session : ne pas l'annoncer à tort.
        "cloudSession": session.is_some(),
    }))
    .into_response()))
}

/// Un jeton d'accès : par les identifiants s'il y en a, sinon par la session mémorisée, sinon
/// `AYLA_TOKEN`. `None` si rien de tout cela n'existe.
async fn acceder(
    runtime: &Runtime,
    base: &Inject<Base>,
    parc: &Inject<Parc>,
    cloud: &Cloud,
    id: &str,
    qui: &Identifiants,
    memoriser: bool,
) -> laravel::Result<Result<Option<String>, Echec>> {
    let retenir = |jeton: String| {
        en_base(parc, runtime, base, move |_, _, base| {
            let at = maintenant();
            base.definir_reglage(SESSION, &json!({ "token": jeton, "at": at }), at)
        })
    };
    if qui.complets() {
        let jetons = match cloud.connecter(qui).await {
            Ok(jetons) => jetons,
            Err(echec) => return Ok(Err(echec)),
        };
        match jetons.renouvellement {
            Some(jeton) if memoriser => retenir(jeton).await?,
            None if memoriser => {
                runtime.noter(id, "compte", "Ayla n'a rien donné qui permette de mémoriser la session")
            }
            _ => {}
        }
        return Ok(Ok(Some(jetons.acces)));
    }
    let session = en_base(parc, runtime, base, |_, _, base| base.reglage::<Value>(SESSION)).await?;
    if let Some(jeton) = session.as_ref().and_then(|s| s["token"].as_str()) {
        match cloud.renouveler(jeton).await {
            Ok(jetons) => {
                if let Some(jeton) = jetons.renouvellement {
                    retenir(jeton).await?;
                }
                return Ok(Ok(Some(jetons.acces)));
            }
            // Le service se tait : la session vaut peut-être encore.
            Err(echec @ Echec::Injoignable(_)) => return Ok(Err(echec)),
            Err(echec) => {
                runtime.noter(id, "compte", format!("session mémorisée refusée, donc oubliée ({echec})"));
                en_base(parc, runtime, base, |_, _, base| base.effacer_reglage(SESSION)).await?;
            }
        }
    }
    Ok(Ok(cloud.jeton_configure.clone()))
}

pub async fn oublier_cle(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    parc: Inject<Parc>,
    Query(cible): Query<Cible>,
) -> laravel::Result<Response> {
    let id = match runtime.identifiant(cible.machine.as_deref()) {
        Ok(id) => id,
        Err(refus) => return Ok(refuser(&refus)),
    };
    let cle = id.clone();
    let retiree = en_base(&parc, &runtime, &base, move |parc, runtime, base| {
        parc.modifier(runtime, base, || base.machine(&cle).effacer_meta("lanKey"))
    })
    .await?;
    runtime.noter(&id, "clé LAN", if retiree { "oubliée" } else { "déjà absente" });
    let impose = parc.impose(&id);
    let corps = json!({ "removed": retiree, "set": impose.cle_lan, "source": source_cle(impose, false) });
    Ok(Json(corps).into_response())
}

// --- session du compte ----------------------------------------------------------------------------

/// Dit si la session du compte est mémorisée, et depuis quand. Jamais le jeton.
pub async fn session(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    parc: Inject<Parc>,
    cloud: Inject<Cloud>,
) -> laravel::Result<Json<Value>> {
    let session = en_base(&parc, &runtime, &base, |_, _, base| base.reglage::<Value>(SESSION)).await?;
    let at = session.as_ref().map(|s| s["at"].clone());
    Ok(Json(json!({ "set": session.is_some(), "at": at, "tokenConfigured": cloud.jeton_configure.is_some() })))
}

pub async fn oublier_session(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    parc: Inject<Parc>,
) -> laravel::Result<Json<Value>> {
    let retiree = en_base(&parc, &runtime, &base, |_, _, base| {
        let presente = base.reglage::<Value>(SESSION)?.is_some();
        base.effacer_reglage(SESSION)?;
        Ok(presente)
    })
    .await?;
    Ok(Json(json!({ "removed": retiree, "set": false })))
}

#[cfg(test)]
mod tests {
    use super::est_un_hote;

    #[test]
    fn une_adresse_est_un_hote_et_rien_d_autre() {
        for ok in ["192.168.1.42", "cafe", "cafe.maison.lan", "m-1", &"a".repeat(253)] {
            assert!(est_un_hote(ok), "{ok}");
        }
        let long = "a".repeat(254);
        for non in ["", "http://cafe", "cafe:80", "cafe/x", "-cafe", "cafe.", "ca fe", "café", "a@b", "[::1]", &long] {
            assert!(!est_un_hote(non), "{non}");
        }
    }
}
