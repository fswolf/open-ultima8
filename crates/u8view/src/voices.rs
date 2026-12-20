//! Voice packs (a mod): recorded lines for people's speech. A pack is a `.voice` file per
//! speaker, a zip of MP3s each named by the line it speaks, and `speaker.txt` saying whose
//! voice (`7 mordea`, or `s97 toran` for a shape): see u8data::voicepack. (For making them, a folder per speaker and a
//! `speakers.txt` listing them works too: what the generator writes.) A line with the Avatar's
//! name in it is found by the line with `{name}` there (the clip leaves the name out; the text
//! shows it).
use std::{collections::HashMap, path::Path, path::PathBuf};
use u8data::voicepack::{Pack, Who};
use u8engine::world::ObjId;

/// Where a speaker's clips are.
enum Clips {
    Pack(Pack),
    Folder(PathBuf),
}

impl Clips {
    fn get(&self, key: &str) -> Option<Vec<u8>> {
        let file = format!("{key}.mp3");
        match self {
            Self::Pack(p) => p.read(&file),
            Self::Folder(d) => std::fs::read(d.join(file)).ok(),
        }
    }
}

#[derive(Default)]
pub struct Voices {
    /// Each speaker's clips.
    speakers: HashMap<Who, Clips>,
}

impl Voices {
    /// Every pack found, in `voice-packs` beside the game's data folder (as the repository has
    /// them; its `assets/sounds/voice` is where the generator puts its clips), `voice` beside the
    /// program (where the voices download is unzipped; on macOS beside the app) and `voice` in the
    /// config folder.
    /// The first found for a speaker is theirs.
    pub fn find(data: &Path) -> Self {
        let mut places = vec![data.join("../voice-packs"), data.join("../voice-packs/assets/sounds/voice")];
        if let Some(exe) = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.to_path_buf())) {
            places.push(exe.join(if exe.ends_with("Contents/MacOS") { "../../../voice" } else { "voice" }));
        }
        places.extend(crate::settings::dir().map(|d| d.join("voice")));
        let mut v = Self::default();
        places.iter().for_each(|p| v.read(p));
        v
    }

    /// The packs in `dir`, and the folders its speakers.txt names.
    fn read(&mut self, dir: &Path) {
        let mut packs: Vec<PathBuf> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("voice")))
            .collect();
        packs.sort();
        for pack in packs.iter().filter_map(|p| Pack::open(p).ok()) {
            for who in pack.speaker().map(|s| s.0).unwrap_or_default() {
                self.speakers.entry(who).or_insert_with(|| Clips::Pack(pack.clone()));
            }
        }
        for line in std::fs::read_to_string(dir.join("speakers.txt")).unwrap_or_default().lines() {
            if let Some((n, name)) = line.split_once(char::is_whitespace) {
                for who in u8data::voicepack::whos(n).unwrap_or_default() {
                    self.speakers.entry(who).or_insert_with(|| Clips::Folder(dir.join(name.trim())));
                }
            }
        }
    }

    /// Whether a pack was found.
    pub fn any(&self) -> bool {
        !self.speakers.is_empty()
    }

    /// The clip (MP3) for `item` (of `shape` and `quality`) saying `text`, if their pack has one
    /// (theirs as an NPC, else their shape and quality's, else their shape's): the line as it is,
    /// else, if the Avatar's name (`name`) is in it, the line with `{name}` there. (Not the name
    /// first: a short one is in other words too.)
    pub fn clip(&self, item: ObjId, shape: u32, quality: u16, text: &str, name: &str) -> Option<Vec<u8>> {
        let shape = u16::try_from(shape).ok();
        let whos = [Some(Who::Npc(item)), shape.map(|s| Who::Quality(s, quality)), shape.map(Who::Shape)];
        let clips = whos.iter().flatten().find_map(|w| self.speakers.get(w))?;
        let named = (!name.is_empty() && text.contains(name)).then(|| key(&text.replace(name, "{name}")));
        [Some(key(text)), named].into_iter().flatten().find_map(|k| clips.get(&k))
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
        std::fs::write(dir.join("speakers.txt"), "2 devon\ns97 toran\ns623q4 nec4\ns754,s572 loth\n").unwrap();
        std::fs::create_dir_all(dir.join("toran")).unwrap();
        std::fs::write(dir.join("toran").join(key("With honor.") + ".mp3"), b"").unwrap();
        std::fs::create_dir_all(dir.join("nec4")).unwrap();
        std::fs::write(dir.join("nec4").join(key("Meat.") + ".mp3"), b"").unwrap();
        std::fs::create_dir_all(dir.join("loth")).unwrap();
        std::fs::write(dir.join("loth").join(key("Take me!") + ".mp3"), b"").unwrap();
        // Mordea's as a pack, beside the folders.
        let line = |t: &str| (key(t) + ".mp3", t.as_bytes().to_vec());
        let files = [(u8data::voicepack::SPEAKER.into(), b"7 mordea".to_vec()), line("Too much salt!")];
        u8data::voicepack::write(&dir.join("mordea.voice"), &files).unwrap();
        let mut v = Voices::default();
        v.read(&dir);
        assert!(v.clip(2, 0, 0, "Hello there. ", "he").is_some(), "the line's own clip, \"he\" in it or not");
        assert!(v.clip(2, 0, 0, "Farewell, friend Al, and good luck.", "Al").is_some(), "the name as {{name}}");
        assert_eq!(v.clip(7, 0, 0, "Too much salt!", "Al").as_deref(), Some(&b"Too much salt!"[..]), "from her pack");
        assert!(v.clip(7, 0, 0, "Hello there.", "Al").is_none(), "nobody else's");
        assert!(v.clip(12, 0, 0, "Hello there.", "Al").is_none(), "nor someone with no voice");
        assert!(v.clip(1234, 97, 0, "With honor.", "Al").is_some(), "by shape, for one with no number");
        assert!(v.clip(1234, 96, 0, "With honor.", "Al").is_none(), "not another shape");
        assert!(v.clip(1234, 623, 4, "Meat.", "Al").is_some(), "by shape and quality");
        assert!(v.clip(1234, 623, 3, "Meat.", "Al").is_none(), "not another quality");
        assert!([754, 572].iter().all(|&s| v.clip(1234, s, 0, "Take me!", "Al").is_some()), "one voice, two shapes");
        assert!(v.any() && !Voices::default().any(), "a pack found, and none");
        std::fs::remove_dir_all(dir).ok();
    }
}
