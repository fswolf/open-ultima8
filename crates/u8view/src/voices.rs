//! Voice packs (a mod, being tried out): recorded lines for people's speech. A pack is a folder
//! of MP3s per speaker, each named by the line it speaks, and `speakers.txt` saying whose folder
//! is whose (`7 mordea`). A line with the Avatar's name in it is found by the line with `{name}`
//! there (the clip leaves the name out; the text shows it).
use std::{collections::HashMap, path::Path, path::PathBuf};
use u8engine::world::ObjId;

#[derive(Default)]
pub struct Voices {
    /// Each speaker's folder, by NPC number.
    folders: HashMap<ObjId, PathBuf>,
}

impl Voices {
    /// The first pack found: `voice-packs/assets/sounds/voice` beside the game's data folder
    /// (where the generator puts it), else `voice` beside the program or in the config folder.
    pub fn find(data: &Path) -> Self {
        let mut places = vec![data.join("../voice-packs/assets/sounds/voice")];
        places.extend(std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("voice"))));
        places.extend(crate::settings::dir().map(|d| d.join("voice")));
        places.iter().find_map(|p| Self::read(p)).unwrap_or_default()
    }

    fn read(dir: &Path) -> Option<Self> {
        let list = std::fs::read_to_string(dir.join("speakers.txt")).ok()?;
        let folders = list
            .lines()
            .filter_map(|l| {
                let (n, name) = l.split_once(char::is_whitespace)?;
                Some((n.trim().parse().ok()?, dir.join(name.trim())))
            })
            .collect();
        Some(Self { folders })
    }

    /// Whether a pack was found.
    pub fn any(&self) -> bool {
        !self.folders.is_empty()
    }

    /// The clip for `npc` saying `text`, if the pack has one: the line as it is, else, if the
    /// Avatar's name (`name`) is in it, the line with `{name}` there. (Not the name first: a
    /// short one is in other words too.)
    pub fn clip(&self, npc: ObjId, text: &str, name: &str) -> Option<PathBuf> {
        let dir = self.folders.get(&npc)?;
        let named = (!name.is_empty() && text.contains(name)).then(|| key(&text.replace(name, "{name}")));
        [Some(key(text)), named].into_iter().flatten().map(|k| dir.join(k + ".mp3")).find(|p| p.is_file())
    }
}

/// A line's file name: its words with single spaces, hashed (FNV-1a, 64 bits, as 16 hex digits).
pub fn key(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let hash = line.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    format!("{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same names as the line list's (made with the same rule): spaces don't matter; a line
    /// with the Avatar's name in it is found as the line with `{name}`, and a name that's part of
    /// other words doesn't spoil a line's own clip.
    #[test]
    fn a_line_finds_its_clip_by_name() {
        assert_eq!(key("Playing with my food, eh? "), "c7497e39ca65ed91");
        assert_eq!(key("Hello  there."), "892362dd056bbf55");
        let dir = std::env::temp_dir().join(format!("ou8-voices-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("devon")).unwrap();
        for line in ["Hello there.", "Farewell, friend {name}, and good luck."] {
            std::fs::write(dir.join("devon").join(key(line) + ".mp3"), b"").unwrap();
        }
        std::fs::write(dir.join("speakers.txt"), "2 devon\n").unwrap();
        let v = Voices::read(&dir).unwrap();
        assert!(v.clip(2, "Hello there. ", "he").is_some(), "the line's own clip, \"he\" in it or not");
        assert!(v.clip(2, "Farewell, friend Al, and good luck.", "Al").is_some(), "the name as {{name}}");
        assert!(v.clip(7, "Hello there.", "Al").is_none(), "nobody else's");
        assert!(v.any() && !Voices::default().any(), "a pack found, and none");
        std::fs::remove_dir_all(dir).ok();
    }
}
