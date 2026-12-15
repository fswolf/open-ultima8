//! The game's languages. A translated install keeps its own files beside the English ones, named
//! by the language's letter: USECODE/GUSECODE.FLX (the scripts, so all the words), STATIC/GINTRO.SKF
//! (the intro's subtitles), STATIC/GCREDITS.DAT, SOUND/G<n>.FLX (speech). The game plays in the
//! translation it finds (or the one the player picks), and any file a translation lacks is
//! taken from English. The fan-made U8 Multilingual Patch adds languages the same way, but with
//! two letters and the name cut to DOS's 8 (USECODE/PtUSECOD.FLX); whatever languages it holds
//! are found by their scripts. Its DOS game plays English unless told otherwise (`u8 -lan PT`),
//! so here too its languages play once picked in the settings.
use crate::{find_file, Result};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Names by the letters files start with: the original's one, the patch's two (any other two
/// are shown as they are).
const NAMES: [(&str, &str); 22] = [
    ("E", "English"),
    ("G", "German"),
    ("F", "French"),
    ("S", "Spanish"),
    ("J", "Japanese"),
    ("En", "English"),
    ("De", "German"),
    ("Ge", "German"),
    ("Fr", "French"),
    ("Sp", "Spanish"),
    ("Es", "Spanish"),
    ("Pt", "Portuguese"),
    ("Br", "Portuguese (Brazil)"),
    ("It", "Italian"),
    ("Pl", "Polish"),
    ("Ru", "Russian"),
    ("Cz", "Czech"),
    ("Cs", "Czech"),
    ("Hu", "Hungarian"),
    ("Nl", "Dutch"),
    ("Sv", "Swedish"),
    ("Jp", "Japanese"),
];

const SCRIPTS: &str = "USECODE/{}USECODE.FLX";

/// The language the player picked (empty: none, it's found).
static WANTED: Mutex<String> = Mutex::new(String::new());

/// Play in `lang` (the letters its files start with) where its files are there (None: the one found).
pub fn prefer(lang: Option<&str>) {
    *WANTED.lock().unwrap_or_else(|e| e.into_inner()) = lang.unwrap_or("").to_string();
}

/// `pattern` (`{}` for the language) in `lang`'s files: one letter as the original names them,
/// two as the patch does (the name cut to 8).
fn find(root: &Path, pattern: &str, lang: &str) -> Result<PathBuf> {
    let (dir, name) = pattern.rsplit_once('/').unwrap_or(("", pattern));
    let name = name.replace("{}", lang);
    let (stem, ext) = name.rsplit_once('.').unwrap_or((&name, ""));
    let name = format!("{}.{ext}", &stem[..stem.len().min(8)]);
    find_file(root, &if dir.is_empty() { name } else { format!("{dir}/{name}") })
}

/// The languages whose scripts are in the install: the original's (`E`, `G`...), then the
/// patch's (`Pt`, `Sp`...; its English is left out when the original's is there).
pub fn available(root: &Path) -> Vec<String> {
    let mut have: Vec<String> =
        ["E", "G", "F", "S", "J"].into_iter().filter(|c| find(root, SCRIPTS, c).is_ok()).map(String::from).collect();
    let mut two: Vec<String> = find_file(root, "USECODE")
        .and_then(|d| Ok(std::fs::read_dir(d)?))
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let n = e.ok()?.file_name().to_string_lossy().to_string();
            let (code, rest) = n.split_at_checked(2)?;
            (rest.eq_ignore_ascii_case("USECOD.FLX") && code.chars().all(|c| c.is_ascii_alphabetic())).then(|| {
                let mut c = code.chars();
                c.next().unwrap().to_ascii_uppercase().to_string() + &c.as_str().to_ascii_lowercase()
            })
        })
        .filter(|c| !(c == "En" && have.iter().any(|h| h == "E")))
        .collect();
    two.sort();
    two.dedup();
    have.extend(two);
    have
}

/// The language to play in: the one picked, if it's there; else an original translation, if there
/// is one (an install of one keeps the English files too); else English.
pub fn of(root: &Path) -> String {
    let have = available(root);
    let wanted = WANTED.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(w) = have.iter().find(|h| h.eq_ignore_ascii_case(&wanted)) {
        return w.clone();
    }
    have.iter().find(|h| h.len() == 1 && *h != "E").cloned().unwrap_or_else(|| "E".into())
}

pub fn name(lang: &str) -> String {
    NAMES.iter().find(|n| n.0.eq_ignore_ascii_case(lang)).map_or(lang.to_string(), |n| n.1.to_string())
}

/// A file named by language (`{}` stands for its letters), in the language played, else English.
pub fn file(root: &Path, pattern: &str) -> Result<PathBuf> {
    find(root, pattern, &of(root)).or_else(|_| find(root, pattern, "E")).or_else(|_| find(root, pattern, "En"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (The picked language is the whole program's: one test at a time.)
    static ONE: Mutex<()> = Mutex::new(());

    fn install(files: &[&str]) -> PathBuf {
        let root = std::env::temp_dir().join(format!("u8-lang-{}-{}", std::process::id(), files.len()));
        std::fs::create_dir_all(root.join("USECODE")).unwrap();
        std::fs::create_dir_all(root.join("STATIC")).unwrap();
        for f in files {
            std::fs::write(root.join(f), b"").unwrap();
        }
        root
    }

    /// A German install (English and German scripts) plays in German, English if picked; files a
    /// translation hasn't got come from English.
    #[test]
    fn a_translation_is_found_and_can_be_put_aside() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let root = install(&["USECODE/eusecode.flx", "USECODE/GUSECODE.FLX", "STATIC/EINTRO.SKF"]);
        assert_eq!(available(&root), ["E", "G"]);
        assert_eq!(of(&root), "G");
        assert!(file(&root, SCRIPTS).unwrap().ends_with("GUSECODE.FLX"));
        assert!(file(&root, "STATIC/{}INTRO.SKF").unwrap().ends_with("EINTRO.SKF"), "English when it hasn't one");
        prefer(Some("e"));
        assert_eq!(of(&root), "E");
        prefer(Some("F"));
        assert_eq!(of(&root), "G", "not there: the one found");
        prefer(None);
        std::fs::remove_dir_all(&root).ok();
    }

    /// The U8 Multilingual Patch's two-letter files: every language it holds is there to pick,
    /// English until picked; what it hasn't got comes from English.
    #[test]
    fn the_multilingual_patchs_languages_can_be_picked() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let root = install(&[
            "USECODE/EUSECODE.FLX",
            "USECODE/EnUSECOD.FLX",
            "USECODE/PtUSECOD.FLX",
            "USECODE/SPUSECOD.FLX",
            "USECODE/itusecod.flx",
            "USECODE/XxUSECOD.FLX",
            "STATIC/PtINTRO.SKF",
            "STATIC/EINTRO.SKF",
        ]);
        assert_eq!(available(&root), ["E", "It", "Pt", "Sp", "Xx"]);
        assert_eq!(of(&root), "E", "the patch's DOS game plays English unless told");
        assert_eq!(
            available(&root).iter().map(|l| name(l)).collect::<Vec<_>>(),
            ["English", "Italian", "Portuguese", "Spanish", "Xx"]
        );
        prefer(Some("Pt"));
        assert!(file(&root, SCRIPTS).unwrap().ends_with("PtUSECOD.FLX"));
        assert!(file(&root, "STATIC/{}INTRO.SKF").unwrap().ends_with("PtINTRO.SKF"));
        assert!(file(&root, "STATIC/{}CREDITS.DAT").is_err(), "none at all: none");
        prefer(Some("sp"));
        assert!(file(&root, SCRIPTS).unwrap().ends_with("SPUSECOD.FLX"));
        assert!(file(&root, "STATIC/{}INTRO.SKF").unwrap().ends_with("EINTRO.SKF"));
        prefer(None);
        std::fs::remove_dir_all(&root).ok();
        let root = install(&["USECODE/EnUSECOD.FLX", "USECODE/PtUSECOD.FLX"]);
        assert_eq!(available(&root), ["En", "Pt"], "only the patch's English: that one");
        assert!(file(&root, SCRIPTS).unwrap().ends_with("EnUSECOD.FLX"));
        std::fs::remove_dir_all(&root).ok();
    }
}
