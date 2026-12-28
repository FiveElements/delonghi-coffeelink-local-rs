use std::net::IpAddr;
use std::path::PathBuf;

use coffeelink_core::catalogue::generation;
use coffeelink_runtime::{Config, ConfigMachine, Generation};
use coffeelink_store::{Base, MACHINE_INITIALE, Objet};
use laravel::config::Section;

// Pas de `Debug` : cette section porte la clé LAN.
#[derive(Clone, Section)]
pub struct Coffeelink {
    #[env("COFFEELINK_SERVER_IP")]
    pub serveur_ip: Option<String>,
    #[env("COFFEELINK_DEVICE_PORT", default = 3000)]
    pub port: u16,
    #[env("MACHINE_SOURCE_IP")]
    pub machine_source: Option<IpAddr>,

    /// Autorise ce qui agit sur une machine ; à `false`, le serveur ne fait que lire.
    #[env("COFFEELINK_COMMANDES", default = true)]
    pub commandes: bool,

    #[env("DATA_DIR", default = "data")]
    pub donnees: String,
    #[env("DATABASE_FILE")]
    pub base: Option<String>,

    // Ces réglages décrivent la première machine, et l'emportent sur la base.
    #[env("MACHINE_IP")]
    pub machine_ip: Option<String>,
    /// À ne changer que pour une machine simulée : une vraie écoute sur 80.
    #[env("MACHINE_PORT", default = 80)]
    pub machine_port: u16,
    #[env("MACHINE_DSN")]
    pub dsn: Option<String>,
    #[env("LANIP_KEY")]
    pub cle_lan: Option<String>,
    #[env("LANIP_KEY_ID")]
    pub cle_lan_id: Option<u64>,
    #[env("MACHINE_GENERATION")]
    pub generation: Option<Generation>,

    #[env("ALLOWED_HOSTS", separator = ",")]
    pub hotes: Vec<String>,
}

/// Les réglages d'une machine que l'environnement impose : l'interface ne peut pas les changer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Impose {
    pub ip: bool,
    pub cle_lan: bool,
    pub dsn: bool,
}

fn rempli(v: &Option<String>) -> Option<String> {
    v.as_deref().map(str::trim).filter(|v| !v.is_empty()).map(str::to_owned)
}

impl Coffeelink {
    pub fn chemin_base(&self) -> PathBuf {
        rempli(&self.base).map_or_else(|| PathBuf::from(&self.donnees).join("lan-server.db"), PathBuf::from)
    }

    pub fn serveur(&self) -> Config {
        Config {
            serveur_ip: rempli(&self.serveur_ip),
            port: self.port,
            machine_source: self.machine_source,
            commandes: self.commandes,
        }
    }

    /// L'environnement ne décrit que la première machine.
    pub fn impose(&self, id: &str) -> Impose {
        if id != MACHINE_INITIALE {
            return Impose::default();
        }
        let [ip, cle_lan, dsn] = [&self.machine_ip, &self.cle_lan, &self.dsn].map(|v| rempli(v).is_some());
        Impose { ip, cle_lan, dsn }
    }

    /// Les machines de la base, celle par défaut en tête.
    pub fn machines(&self, base: &Base) -> coffeelink_store::Result<Vec<ConfigMachine>> {
        let mut machines = Vec::new();
        for m in base.machines()? {
            let donnees = base.machine(&m.id);
            let cle = donnees.cle_lan()?;
            let modele: Option<Objet> = donnees.meta("model")?;
            let modele = modele.as_ref().and_then(|m| m.get("key")?.as_str());
            let mut config = ConfigMachine {
                label: m.label().map(str::to_owned),
                ip: donnees.adresse()?,
                port: 80,
                dsn: donnees.dsn()?,
                cle_lan_id: cle.as_ref().map(|c| c.id),
                cle_lan: cle.map(|c| c.cle).unwrap_or_default(),
                generation: modele.map(generation).unwrap_or_default(),
                id: m.id,
            };
            if config.id == MACHINE_INITIALE {
                self.imposer(&mut config);
            }
            machines.push(config);
        }
        let defaut: Option<String> = base.reglage("defaultMachine")?;
        // Tri stable : les autres gardent leur ordre de création.
        machines.sort_by_key(|m| Some(&m.id) != defaut.as_ref());
        Ok(machines)
    }

    fn imposer(&self, m: &mut ConfigMachine) {
        m.port = self.machine_port;
        m.generation = self.generation.unwrap_or(m.generation);
        m.ip = rempli(&self.machine_ip).or(m.ip.take());
        m.dsn = rempli(&self.dsn).or(m.dsn.take());
        // La clé et son numéro vont ensemble : ne jamais associer l'une à celui d'une autre.
        if let Some(cle) = rempli(&self.cle_lan) {
            m.cle_lan = cle;
            m.cle_lan_id = self.cle_lan_id;
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use coffeelink_runtime::Generation;
    use coffeelink_store::Base;
    use laravel::config::Env;
    use serde_json::json;

    use super::Coffeelink;

    fn base() -> Base {
        let base = Base::en_memoire().unwrap();
        base.creer_machine(Some("Bureau"), 4_000_000_000_000).unwrap(); // Après la première.
        for (id, n) in [("m1", 1), ("m2", 2)] {
            let m = base.machine(id);
            m.definir_meta("machineIp", &json!({ "value": format!("192.0.2.{n}"), "at": 1 }), 1).unwrap();
            m.definir_meta("lanKey", &json!({ "lanip_key": format!("cle{n}"), "lanip_key_id": n, "at": 1 }), 1)
                .unwrap();
        }
        base
    }

    #[test]
    fn les_machines_viennent_de_la_base() {
        let base = base();
        let machines = Coffeelink::from_env(&Env::default()).machines(&base).unwrap();
        let vues: Vec<_> = machines.iter().map(|m| (m.id.as_str(), m.ip.as_deref(), m.cle_lan_id)).collect();
        assert_eq!(vues, [("m1", Some("192.0.2.1"), Some(1)), ("m2", Some("192.0.2.2"), Some(2))]);
        assert_eq!(machines[1].label.as_deref(), Some("Bureau"));

        base.definir_reglage("defaultMachine", &json!("m2"), 1).unwrap();
        assert_eq!(Coffeelink::from_env(&Env::default()).machines(&base).unwrap()[0].id, "m2");
    }

    #[test]
    fn la_generation_vient_du_modele_sauf_si_elle_est_imposee() {
        let base = base();
        for id in ["m1", "m2"] {
            base.machine(id).definir_meta("model", &json!({ "key": "17072" }), 1).unwrap();
        }
        let generations = |env: Env| -> Vec<_> {
            let machines = Coffeelink::from_env(&env).machines(&base).unwrap();
            machines.iter().map(|m| m.generation).collect()
        };
        assert_eq!(generations(Env::default()), [Generation::Striker; 2]);
        let impose = Env::from_iter([("MACHINE_GENERATION", "classic")]);
        assert_eq!(generations(impose), [Generation::Classic, Generation::Striker]);
    }

    #[test]
    fn l_environnement_ne_l_emporte_que_pour_la_premiere() {
        let env = Env::from_iter([("MACHINE_IP", "198.51.100.1"), ("LANIP_KEY", "autre")]);
        let machines = Coffeelink::from_env(&env).machines(&base()).unwrap();
        assert_eq!(machines[0].ip.as_deref(), Some("198.51.100.1"));
        assert_eq!(
            (machines[0].cle_lan.as_str(), machines[0].cle_lan_id),
            ("autre", None),
            "pas le numéro de l'ancienne"
        );
        assert_eq!((machines[1].cle_lan.as_str(), machines[1].cle_lan_id), ("cle2", Some(2)));
    }
}
