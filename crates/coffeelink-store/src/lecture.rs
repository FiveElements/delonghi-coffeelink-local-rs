//! Le JSON rangé par la version Node.js, relu tel qu'elle a pu l'écrire.

use std::borrow::Cow;

use serde::de::DeserializeOwned;

/// JavaScript coupe un texte à l'unité UTF-16 : un nom trop long y laisse parfois une demi-paire, que
/// `serde_json` refuse avec toute la valeur.
pub(crate) fn analyser<T: DeserializeOwned>(texte: &str) -> serde_json::Result<T> {
    serde_json::from_str(&reparer(texte))
}

/// Retire les demi-paires seules : elles n'affichaient rien, et la machine n'en garde pas non plus.
fn reparer(texte: &str) -> Cow<'_, str> {
    let unite = |i: usize| u16::from_str_radix(texte.get(i..i + 6)?.strip_prefix("\\u")?, 16).ok();
    let (mut repare, mut copie, mut i) = (String::new(), 0, 0);
    while let Some(saut) = texte[i..].find('\\') {
        i += saut;
        match (unite(i), unite(i + 6)) {
            (Some(0xd800..=0xdbff), Some(0xdc00..=0xdfff)) => i += 12,
            (Some(0xd800..=0xdfff), _) => {
                repare.push_str(&texte[copie..i]);
                i += 6;
                copie = i;
            }
            // Avec le caractère qu'il échappe : un antislash échappé n'annonce rien.
            _ => i += 1 + texte[i + 1..].chars().next().map_or(0, char::len_utf8),
        }
    }
    if copie == 0 {
        return texte.into();
    }
    repare.push_str(&texte[copie..]);
    repare.into()
}

#[cfg(test)]
mod tests {
    use super::reparer;

    #[test]
    fn seules_les_demi_paires_disparaissent() {
        for (avant, apres) in [
            (r#""Café \ud83e""#, r#""Café ""#),
            (r#""\uD83E\n\uDED8é""#, r#""\né""#),
            (r#""\ud83e\ud83e\udED8""#, r#""\ud83e\udED8""#),
            (r#"["\\\ud83e","b"]"#, r#"["\\","b"]"#),
        ] {
            assert_eq!(reparer(avant), apres);
        }
        for intact in [r#""\ud83e\uded8""#, r#""C:\\ud83e""#, r#""\u00e9 \" é""#, r#""\ud8"#, "\\é", "\\", ""] {
            assert_eq!(reparer(intact), intact);
        }
    }
}
