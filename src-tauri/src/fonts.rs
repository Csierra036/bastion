//! Lista de fuentes instaladas en el sistema (Windows y Linux).

use std::collections::BTreeMap;

use serde::Serialize;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FontInfo {
    pub family: String,
    pub monospace: bool,
}

/// Recorre las fuentes del sistema y devuelve una entrada por familia,
/// ordenada alfabéticamente, indicando si es monoespaciada.
pub fn system_fonts() -> Vec<FontInfo> {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();

    let mut families: BTreeMap<String, bool> = BTreeMap::new();
    for face in db.faces() {
        if let Some((family, _)) = face.families.first() {
            let mono = families.entry(family.clone()).or_insert(false);
            *mono |= face.monospaced;
        }
    }

    families
        .into_iter()
        .map(|(family, monospace)| FontInfo { family, monospace })
        .collect()
}
