//! Les jetons d'accès MCP. Seule leur empreinte est conservée.

use diesel::prelude::*;

use crate::schema::mcp_tokens as t;
use crate::{Base, Identifiant, Result};

#[derive(Debug, Clone, PartialEq, Eq, Queryable)]
pub struct Jeton {
    pub id: i64,
    pub nom: String,
    pub portees: String,
    pub cree: i64,
    pub utilise: Option<i64>,
    pub revoque: Option<i64>,
}

type Colonnes = (t::id, t::name, t::scopes, t::created_at, t::last_used_at, t::revoked_at);
const COLONNES: Colonnes = (t::id, t::name, t::scopes, t::created_at, t::last_used_at, t::revoked_at);

impl Base {
    pub fn creer_jeton(&self, nom: &str, empreinte: &str, portees: &str, at: i64) -> Result<i64> {
        self.ecrire(|c| {
            diesel::insert_into(t::table)
                .values((t::name.eq(nom), t::token_hash.eq(empreinte), t::scopes.eq(portees), t::created_at.eq(at)))
                .execute(c)?;
            Ok(diesel::sql_query("SELECT last_insert_rowid() AS id").get_result::<Identifiant>(c)?.id)
        })
    }

    pub fn jetons(&self) -> Result<Vec<Jeton>> {
        self.lire(|c| Ok(t::table.select(COLONNES).order(t::created_at).load(c)?))
    }

    /// Rend aussi un jeton révoqué : c'est à l'appelant de le refuser.
    pub fn jeton_par_empreinte(&self, empreinte: &str) -> Result<Option<Jeton>> {
        self.lire(|c| Ok(t::table.select(COLONNES).filter(t::token_hash.eq(empreinte)).first(c).optional()?))
    }

    pub fn noter_usage_jeton(&self, id: i64, at: i64) -> Result<()> {
        self.lire(|c| {
            diesel::update(t::table.find(id)).set(t::last_used_at.eq(at)).execute(c)?;
            Ok(())
        })
    }

    /// Rend `false` si le jeton n'existe pas ou l'était déjà.
    pub fn revoquer_jeton(&self, id: i64, at: i64) -> Result<bool> {
        self.lire(|c| {
            let actif = t::table.filter(t::id.eq(id)).filter(t::revoked_at.is_null());
            Ok(diesel::update(actif).set(t::revoked_at.eq(at)).execute(c)? > 0)
        })
    }
}
