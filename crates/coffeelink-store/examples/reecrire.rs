//! Relit toute une base et la réécrit à l'identique, pour `scripts/verif-base.mjs`.
//!
//! N'affiche que des décomptes : une base réelle contient des secrets.
//! ⚠️ À n'utiliser que sur une copie.

use std::path::Path;

use coffeelink_store::Base;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let chemin = std::env::args().nth(1).ok_or("chemin d'une copie de base attendu")?;
    let base = Base::ouvrir(Path::new(&chemin))?;
    for machine in base.machines()? {
        base.renommer_machine(&machine.id, machine.label())?;
        let donnees = base.machine(&machine.id);
        let metas = donnees.metas()?;
        for p in donnees.proprietes()? {
            donnees.enregistrer_propriete(&p)?;
        }
        for p in donnees.profils()? {
            donnees.enregistrer_profil(&p)?;
        }
        for s in donnees.statistiques()? {
            donnees.enregistrer_statistiques(&[(s.id, s.valeur)], s.at)?;
        }
        for r in donnees.recettes()? {
            donnees.enregistrer_recette(&r)?;
        }
        for (id, _) in donnees.dates_images()? {
            if let Some(image) = donnees.image(&id)? {
                donnees.enregistrer_image(&id, &image)?;
            }
        }
        // En dernier : les écritures précédentes ont déplacé la date d'import.
        for m in &metas {
            donnees.definir_meta(&m.cle, &m.valeur, m.at)?;
        }
        println!(
            "{} : {:?}, {} valeurs, clé LAN {}",
            machine.id,
            donnees.comptes()?,
            metas.len(),
            donnees.cle_lan()?.is_some()
        );
    }
    println!("{} jeton(s)", base.jetons()?.len());
    Ok(())
}
