use crate::models::{parse_manifest, CatalogEntry, Manifest};

const CLOCK_MANIFEST: &str = include_str!("../../modules/clock/module.json");
const EXTENSIONS_MANIFEST: &str = include_str!("../../modules/extensions/module.json");

const CLOCK_PACKAGE: &[u8] = include_bytes!("../bundled/clock.dhmod");
const EXTENSIONS_PACKAGE: &[u8] = include_bytes!("../bundled/extensions.dhmod");

pub fn builtin_manifests() -> Vec<Manifest> {
    [CLOCK_MANIFEST, EXTENSIONS_MANIFEST]
        .iter()
        .filter_map(|text| parse_manifest(text).ok())
        .collect()
}

pub fn entry_from_manifest(manifest: &Manifest) -> CatalogEntry {
    CatalogEntry {
        id: manifest.id.clone(),
        name: manifest.name.clone(),
        version: Some(manifest.version.clone()),
        kind: Some(manifest.kind.clone()),
        elevated: Some(manifest.uses_elevation()),
        summary: manifest.summary.clone(),
        description: manifest.description.clone(),
        author: manifest.author.clone(),
        category: manifest.category.clone(),
        icon: manifest.icon.clone(),
        accent: manifest.accent.clone(),
        repo: manifest.repo.clone(),
        homepage: manifest.homepage.clone(),
    }
}

pub fn builtin_catalog() -> Vec<CatalogEntry> {
    builtin_manifests().iter().map(entry_from_manifest).collect()
}

pub fn bundled_bytes(id: &str) -> Option<&'static [u8]> {
    match id {
        "com.dopehub.clock" => Some(CLOCK_PACKAGE),
        "com.dopehub.file-extensions" => Some(EXTENSIONS_PACKAGE),
        _ => None,
    }
}

pub fn bundled_entries() -> Vec<(CatalogEntry, &'static [u8])> {
    builtin_manifests()
        .into_iter()
        .filter_map(|manifest| {
            let bytes = bundled_bytes(&manifest.id)?;
            Some((entry_from_manifest(&manifest), bytes))
        })
        .collect()
}
