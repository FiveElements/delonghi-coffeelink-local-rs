//! Ce que ce serveur sait de sa propre version.

use serde_json::{Value, json};

pub const NUMERO: &str = env!("CARGO_PKG_VERSION");
/// Donné par la construction de l'image. Absent d'une compilation locale : l'arbre de travail peut
/// différer du dernier commit, et l'annoncer tromperait.
const COMMIT: Option<&str> = option_env!("COFFEELINK_COMMIT");

pub fn decrire() -> Value {
    json!({ "version": NUMERO, "commit": court(COMMIT) })
}

/// Un argument de build non renseigné arrive vide.
fn court(commit: Option<&str>) -> Option<&str> {
    commit.filter(|c| !c.is_empty()).map(|c| c.get(..7).unwrap_or(c))
}

#[cfg(test)]
mod tests {
    use super::court;

    #[test]
    fn un_commit_se_raccourcit_ou_manque() {
        assert_eq!(court(Some("0123456789abcdef")), Some("0123456"));
        assert_eq!((court(Some("")), court(None)), (None, None));
    }
}
