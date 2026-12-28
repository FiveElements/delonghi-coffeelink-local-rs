//! Les compteurs de la machine : ceux déjà enregistrés, et la demande d'en relire.

use coffeelink_runtime::Runtime;
use coffeelink_store::Base;
use laravel::http::{IntoResponse, StatusCode};
use laravel::prelude::*;
use laravel::task;
use serde_json::{Map, Value, json};

use super::{Cible, erreur, refuser};

/// Les compteurs que montre l'application officielle.
const DE_L_APPLICATION: [u16; 15] =
    [105, 106, 108, 115, 3000, 3001, 3003, 3017, 3021, 3025, 3047, 3048, 3077, 3078, 3080];
/// Plages (premier identifiant, quantité) qui couvrent les compteurs dont le sens est connu.
const PLAGES_CONNUES: [(u16, u8); 3] = [(100, 10), (3001, 10), (3017, 10)];
pub(super) const TOUTES_LES_PLAGES: [(u16, u8); 8] =
    [(100, 10), (3001, 10), (3011, 10), (3021, 10), (3039, 10), (23000, 10), (23009, 10), (43011, 10)];

const IDS_MAX: usize = 40;
const QUANTITE_MAX: u8 = 40;
const PLAGES_MAX: usize = 12;

/// Une des trois formes : `ids`, `from` et `qty`, ou `ranges`.
#[laravel::input]
struct Demande {
    ids: Option<Vec<u16>>,
    from: Option<u16>,
    qty: Option<u8>,
    /// Des paires : le framework ne sait pas lire de n-uplets.
    ranges: Option<Vec<Vec<u16>>>,
}

impl Demande {
    /// Les plages à lire, ou ce qui ne va pas : une demande hors bornes n'est jamais rognée en silence.
    fn plages(self) -> Result<Vec<(u16, u8)>, &'static str> {
        let (plages, max): (Vec<_>, _) = match (self.ids, self.from, self.ranges) {
            (Some(ids), None, None) => (ids.into_iter().map(|id| (id, 1)).collect(), IDS_MAX),
            (None, Some(premier), None) => (vec![(premier, self.qty.unwrap_or(1))], 1),
            (None, None, Some(paires)) => {
                let plage = |paire: Vec<u16>| match paire[..] {
                    [premier, quantite] => u8::try_from(quantite).ok().map(|quantite| (premier, quantite)),
                    _ => None,
                };
                let plages = paires.into_iter().map(plage).collect::<Option<_>>();
                (plages.ok_or("chaque plage est une paire [premier, quantité]")?, PLAGES_MAX)
            }
            _ => return Err("préciser soit ids, soit from et qty, soit ranges"),
        };
        if plages.is_empty() || plages.len() > max {
            return Err("aucun compteur demandé, ou trop à la fois");
        }
        if plages.iter().any(|&(_, quantite)| !(1..=QUANTITE_MAX).contains(&quantite)) {
            return Err("quantité hors bornes : de 1 à 40");
        }
        Ok(plages)
    }
}

pub async fn index(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    Query(cible): Query<Cible>,
) -> laravel::Result<Response> {
    let id = match runtime.identifiant(cible.machine.as_deref()) {
        Ok(id) => id.to_owned(),
        Err(refus) => return Ok(refuser(&refus)),
    };
    let lues = task::spawn_blocking(move || base.machine(id).statistiques()).await??;
    let par_id = |f: fn(&coffeelink_store::Statistique) -> i64| -> Map<String, Value> {
        lues.iter().map(|s| (s.id.to_string(), f(s).into())).collect()
    };
    Ok(Json(json!({
        "stats": par_id(|s| s.valeur),
        "readAt": par_id(|s| s.at),
        "count": lues.len(),
        "appIds": DE_L_APPLICATION,
        "ranges": { "known": PLAGES_CONNUES, "all": TOUTES_LES_PLAGES },
    }))
    .into_response())
}

/// Met une lecture en file : la machine répondra à son rythme, et l'état dira où elle en est.
pub async fn store(
    runtime: Inject<Runtime>,
    Query(cible): Query<Cible>,
    request: Request,
) -> laravel::Result<Response> {
    let demande: Demande = request.json()?;
    let plages = match demande.plages() {
        Ok(plages) => plages,
        Err(message) => return Ok(erreur(StatusCode::BAD_REQUEST, message)),
    };
    let enfilee = match runtime.lire_statistiques(cible.machine.as_deref(), &plages) {
        Ok(enfilee) => enfilee,
        Err(refus) => return Ok(refuser(&refus)),
    };
    Ok(Json(json!({
        "started": true,
        "requests": plages.len(),
        "taskId": enfilee.id,
        "position": enfilee.position,
        "merged": enfilee.fusionnee,
    }))
    .into_response())
}
