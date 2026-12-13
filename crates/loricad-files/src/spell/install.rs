//! Putting a dictionary the user picked into the dictionary folder.

use std::path::{Path, PathBuf};

use loricad_core::spell::Language;
use spellbook::Dictionary;

use super::read_text;

/// Why a dictionary could not be added.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstallError {
    /// The file's name is not a language code such as `fr_FR`.
    NotALanguage,
    /// The other file of the pair is missing, or a file is not UTF-8 text.
    Unreadable,
    /// Not a Hunspell dictionary this version can read.
    NotHunspell,
    /// The folder could not be made or written to.
    Folder,
}

/// Copy the pair `picked` belongs to (`fr_FR.aff` or `fr_FR.dic`, either
/// one) into `folder`, creating it if needed. Both files are read and parsed
/// first, so a bad pair leaves the folder as it was. Returns the language.
pub fn install(picked: &Path, folder: &Path) -> Result<Language, InstallError> {
    let stem = picked
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let language = Language::parse(&stem).ok_or(InstallError::NotALanguage)?;
    let aff = read_text(&picked.with_extension("aff")).ok_or(InstallError::Unreadable)?;
    let dic = read_text(&picked.with_extension("dic")).ok_or(InstallError::Unreadable)?;
    if Dictionary::new(&aff, &dic).is_err() {
        return Err(InstallError::NotHunspell);
    }
    std::fs::create_dir_all(folder).map_err(|_| InstallError::Folder)?;
    let target = |ext: &str| -> PathBuf { folder.join(format!("{stem}.{ext}")) };
    std::fs::write(target("aff"), aff).map_err(|_| InstallError::Folder)?;
    std::fs::write(target("dic"), dic).map_err(|_| InstallError::Folder)?;
    Ok(language)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(dir: &Path, stem: &str) {
        std::fs::write(dir.join(format!("{stem}.aff")), "SET UTF-8\n").unwrap();
        std::fs::write(dir.join(format!("{stem}.dic")), "1\nfenêtre\n").unwrap();
    }

    #[test]
    fn either_file_of_a_pair_copies_both_and_the_folder_is_made() {
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        let folder = to.path().join("new").join("dictionaries");
        pair(from.path(), "fr_FR");
        let got = install(&from.path().join("fr_FR.dic"), &folder).unwrap();
        assert_eq!(got.code(), "fr-FR");
        assert!(folder.join("fr_FR.aff").is_file() && folder.join("fr_FR.dic").is_file());
        let mut d = super::super::Dictionaries::built_in();
        let before = d.infos().len();
        assert!(d.scan_folder(&folder).is_empty());
        assert_eq!(d.infos().len(), before + 1);
    }

    #[test]
    fn a_bad_pair_leaves_the_folder_empty() {
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        std::fs::write(from.path().join("de_DE.aff"), "SET UTF-8\n").unwrap();
        assert_eq!(
            install(&from.path().join("de_DE.aff"), to.path()),
            Err(InstallError::Unreadable)
        );
        std::fs::write(from.path().join("my words.aff"), "x").unwrap();
        assert_eq!(
            install(&from.path().join("my words.aff"), to.path()),
            Err(InstallError::NotALanguage)
        );
        std::fs::write(from.path().join("es_ES.aff"), "SET UTF-8\nPFX\n").unwrap();
        std::fs::write(from.path().join("es_ES.dic"), "not a number\n").unwrap();
        assert_eq!(
            install(&from.path().join("es_ES.dic"), to.path()),
            Err(InstallError::NotHunspell)
        );
        assert_eq!(std::fs::read_dir(to.path()).unwrap().count(), 0);
    }
}
