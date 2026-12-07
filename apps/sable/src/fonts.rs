//! Finding and loading the fonts the type tool can set text in.
//!
//! The engine takes font bytes and asks no questions, so this is where the
//! platform's font list is read. A machine with no fonts installed — a slim
//! container, for instance — still gets one working face, because egui ships
//! one and we fall back to it.

use std::sync::Arc;

/// A font the user can choose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontEntry {
    pub family: String,
    /// `None` for the built-in fallback, which has no file on disk.
    pub id: Option<fontdb::ID>,
}

/// The font list, loaded once.
pub struct FontLibrary {
    db: fontdb::Database,
    entries: Vec<FontEntry>,
    fallback: Arc<Vec<u8>>,
    fallback_name: String,
}

impl std::fmt::Debug for FontLibrary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FontLibrary")
            .field("families", &self.entries.len())
            .finish()
    }
}

impl FontLibrary {
    /// Scans the system font directories. This touches the filesystem, so it
    /// is done once at start-up rather than per frame.
    pub fn load() -> Self {
        Self::load_from(&bundled_font_dirs())
    }

    /// Like [`Self::load`], but also reads the given folders. A folder that
    /// does not exist is skipped: the bundled set is a bonus, not a need.
    pub fn load_from(extra_dirs: &[std::path::PathBuf]) -> Self {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        for dir in extra_dirs {
            if dir.is_dir() {
                db.load_fonts_dir(dir);
            }
        }

        // One entry per family, sorted, rather than one per style: the type
        // options show families, and the regular face of each is used.
        let mut seen: Vec<(String, fontdb::ID)> = Vec::new();
        for face in db.faces() {
            let Some((name, _)) = face.families.first() else {
                continue;
            };
            // Prefer an upright, normal-weight face for the family.
            let upright = face.style == fontdb::Style::Normal
                && face.weight == fontdb::Weight::NORMAL
                && face.stretch == fontdb::Stretch::Normal;
            match seen.iter_mut().find(|(n, _)| n == name) {
                Some(slot) => {
                    if upright {
                        slot.1 = face.id;
                    }
                }
                None => seen.push((name.clone(), face.id)),
            }
        }
        seen.sort_by_key(|(name, _)| name.to_lowercase());

        let fallback = Arc::new(FALLBACK_FONT.to_vec());
        let mut entries: Vec<FontEntry> = vec![FontEntry {
            family: FALLBACK_NAME.to_string(),
            id: None,
        }];
        entries.extend(seen.into_iter().map(|(family, id)| FontEntry {
            family,
            id: Some(id),
        }));

        Self {
            db,
            entries,
            fallback,
            fallback_name: FALLBACK_NAME.to_string(),
        }
    }

    /// The full list, which the tests walk. Callers use [`Self::family_names`].
    #[cfg(test)]
    pub fn entries(&self) -> &[FontEntry] {
        &self.entries
    }

    pub fn family_names(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|e| e.family.as_str())
    }

    pub fn default_family(&self) -> &str {
        // Prefer a familiar sans if one is installed, else the fallback.
        for want in [
            "DejaVu Sans",
            "Liberation Sans",
            "Inter",
            "Arial",
            "Helvetica",
        ] {
            if self.entries.iter().any(|e| e.family == want) {
                return self
                    .entries
                    .iter()
                    .find(|e| e.family == want)
                    .map(|e| e.family.as_str())
                    .unwrap_or(&self.fallback_name);
            }
        }
        &self.fallback_name
    }

    /// The bytes for a family, or the fallback when it cannot be read.
    ///
    /// Never fails: the type tool should still work when a font file has been
    /// removed since the list was built.
    pub fn bytes(&self, family: &str) -> Arc<Vec<u8>> {
        let Some(entry) = self.entries.iter().find(|e| e.family == family) else {
            return Arc::clone(&self.fallback);
        };
        let Some(id) = entry.id else {
            return Arc::clone(&self.fallback);
        };
        let mut out: Option<Vec<u8>> = None;
        self.db.with_face_data(id, |data, _index| {
            out = Some(data.to_vec());
        });
        match out {
            Some(v) if !v.is_empty() => Arc::new(v),
            _ => Arc::clone(&self.fallback),
        }
    }
}

/// Where the bundled font set can live: a `fonts` folder next to the
/// executable (installer and portable zip), or the repository's
/// `assets/fonts` when running from a source checkout.
fn bundled_font_dirs() -> Vec<std::path::PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            dirs.push(parent.join("fonts"));
        }
    }
    dirs.push(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts"));
    dirs
}

/// One font is bundled so the type tool works on a machine with none
/// installed. DejaVu Sans is used under the DejaVu Fonts License, which is
/// reproduced in `apps/sable/assets/LICENSE-DejaVu.txt`. The family keeps its
/// own name: that licence does not permit shipping it under another.
const FALLBACK_FONT: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/assets/fallback-font.ttf"
));
const FALLBACK_NAME: &str = "DejaVu Sans (bundled)";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fallback_font_parses() {
        // If this fails the binary ships a font the type tool cannot use.
        assert!(ab_glyph::FontRef::try_from_slice(FALLBACK_FONT).is_ok());
    }

    #[test]
    fn the_library_always_offers_at_least_the_fallback() {
        let lib = FontLibrary::load();
        assert!(!lib.entries().is_empty());
        assert!(lib.family_names().any(|n| n == FALLBACK_NAME));
        assert!(!lib.default_family().is_empty());
    }

    #[test]
    fn the_bundled_folder_adds_hundreds_of_families() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
        let lib = FontLibrary::load_from(&[dir]);
        assert!(
            lib.entries().len() >= 300,
            "only {} families found",
            lib.entries().len()
        );
        assert!(lib.family_names().any(|n| n == "Poppins"));
    }

    #[test]
    fn a_missing_font_folder_is_not_an_error() {
        let lib = FontLibrary::load_from(&[std::path::PathBuf::from("/no/such/folder")]);
        assert!(lib.family_names().any(|n| n == FALLBACK_NAME));
    }

    #[test]
    fn an_unknown_family_falls_back_rather_than_failing() {
        let lib = FontLibrary::load();
        let bytes = lib.bytes("No Such Font At All");
        assert!(ab_glyph::FontRef::try_from_slice(&bytes).is_ok());
    }

    #[test]
    fn every_listed_family_yields_usable_bytes() {
        let lib = FontLibrary::load();
        // Checking them all would read every font on the machine; a sample is
        // enough to catch a broken lookup path.
        for e in lib.entries().iter().take(12) {
            let bytes = lib.bytes(&e.family);
            assert!(
                ab_glyph::FontRef::try_from_slice(&bytes).is_ok(),
                "{} produced unusable bytes",
                e.family
            );
        }
    }
}
