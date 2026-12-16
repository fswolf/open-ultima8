//! A remade soundtrack (a mod): MP3s played for the game's songs in place of its MIDI. They sit
//! in a `music` folder (any case) beside the game's folder, in it, beside the program (on macOS
//! beside the app) or in the settings folder. `tracks.txt` there says which file is which song
//! (`<song name or MUSIC.FLX number> <file>`, one a line); without one, the files are taken as
//! Dustin Naegel's orchestral album as Bandcamp names them (`... - 03 The Docks.mp3`). Songs
//! with no file play from the game as before.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use u8data::music::Song;

/// Dustin Naegel's "Ultima VIII: Pagan - Orchestral Re-Arrangement": the album's track number
/// for each of the game's songs. (Its 05 joins the reef and the east road, and 11 is a longer
/// running: the game plays them apart, so the separate versions, 22, 23 and 30. The stings and
/// cues it has no remake of, fall, snare, chopping, quotes, stabing, release and the fanfare,
/// stay the game's.)
const ORCHESTRAL: [(&str, u32); 26] = [
    ("theme", 1),
    ("intro", 2),
    ("docks", 3),
    ("tenebrae", 4),
    ("cemetary", 6),
    ("catacomb", 7),
    ("deadcity", 8),
    ("shrine", 9),
    ("zealans", 10),
    ("earth", 12),
    ("water", 13),
    ("air", 14),
    ("fire", 15),
    ("stratos", 16),
    ("hydros", 17),
    ("combat", 18),
    ("ether", 19),
    ("endgame", 20),
    ("spells", 21),
    ("eastroad", 22),
    ("reef", 23),
    ("execute", 27),
    ("pyros", 28),
    ("lythos", 29),
    ("running", 30),
    ("death", 31),
];

#[derive(Default)]
pub struct Soundtrack {
    /// MUSIC.FLX entry → its recording.
    files: HashMap<usize, PathBuf>,
}

impl Soundtrack {
    /// The first `music` folder found with recordings in it (see the module).
    pub fn find(data: &Path, songs: &[Song]) -> Self {
        let mut places = vec![data.join(".."), data.to_path_buf()];
        if let Some(exe) = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.to_path_buf())) {
            let mac = exe.ends_with("Contents/MacOS");
            places.push(if mac { exe.join("../../..") } else { exe });
        }
        places.extend(crate::settings::dir());
        let files = places.iter().filter_map(|p| folder(p, "music")).map(|d| read(&d, songs)).find(|f| !f.is_empty());
        Self { files: files.unwrap_or_default() }
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// The recording for MUSIC.FLX entry `index`, if there is one.
    pub fn get(&self, index: usize) -> Option<&Path> {
        self.files.get(&index).map(PathBuf::as_path)
    }
}

/// `dir`'s child named `name`, in any case.
fn folder(dir: &Path, name: &str) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.is_dir() && p.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(name)))
}

/// The songs `dir`'s recordings stand for: as its tracks.txt says, else as the album's numbers.
fn read(dir: &Path, songs: &[Song]) -> HashMap<usize, PathBuf> {
    let song = |s: &str| {
        s.parse()
            .ok()
            .filter(|&n| songs.iter().any(|x| x.index == n))
            .or_else(|| songs.iter().find(|x| x.name.eq_ignore_ascii_case(s)).map(|x| x.index))
    };
    let listed = folder_file(dir, "tracks.txt").and_then(|p| std::fs::read_to_string(p).ok());
    if let Some(text) = listed {
        return text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .filter_map(|l| {
                let (s, f) = l.split_once(char::is_whitespace)?;
                Some((song(s)?, dir.join(f.trim())))
            })
            .filter(|(_, p)| p.is_file())
            .collect();
    }
    let mp3s = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path());
    let numbered: HashMap<u32, PathBuf> = mp3s
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("mp3")))
        .filter_map(|p| Some((album_number(&p.file_stem()?.to_string_lossy())?, p)))
        .collect();
    ORCHESTRAL.iter().filter_map(|&(s, n)| Some((song(s)?, numbered.get(&n)?.clone()))).collect()
}

/// A file in `dir` named `name`, in any case.
fn folder_file(dir: &Path, name: &str) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.is_file() && p.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(name)))
}

/// The track number in a Bandcamp file name (`Artist - Album - 03 Title`, or `03 Title`).
fn album_number(stem: &str) -> Option<u32> {
    let rest = stem
        .rsplit(" - ")
        .find(|part| part.len() > 3 && part.as_bytes()[2] == b' ' && part[..2].bytes().all(|b| b.is_ascii_digit()));
    let rest = rest.or_else(|| (stem.len() > 3 && stem.as_bytes()[2] == b' ').then_some(stem))?;
    rest[..2].parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The album's own file names find their songs (the separate versions, not the joined
    /// ones), and a tracks.txt instead says which is which, by name or number.
    #[test]
    fn the_albums_files_find_their_songs() {
        let a = "Dustin Naegel - Ultima VIII- Pagan – Orchestral Re-Arrangement";
        assert_eq!(album_number(&format!("{a} - 03 The Docks")), Some(3));
        assert_eq!(album_number(&format!("{a} - 22 Bonus Track 01 - The East Road (Discrete Version)")), Some(22));
        assert_eq!(album_number("07 The Upper Catacombs"), Some(7));
        assert_eq!(album_number(&format!("{a} - Back Cover")), None);
        let dir = std::env::temp_dir().join(format!("ou8-music-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for f in [
            "03 The Docks",
            "05 Fisherman's Reef and East Road",
            "23 Bonus Track 02 - Fisherman's Reef (Discrete Version)",
        ] {
            std::fs::write(dir.join(format!("{a} - {f}.mp3")), b"").unwrap();
        }
        let songs = [("docks", 52), ("reef", 57), ("eastroad", 48), ("fall", 50)]
            .map(|(n, i)| Song { name: n.into(), index: i });
        let found = read(&dir, &songs);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found[&52].to_string_lossy().contains("03 The Docks"));
        assert!(found[&57].to_string_lossy().contains("23 Bonus"), "the reef on its own");
        std::fs::write(dir.join("Tracks.TXT"), "# mine\nfall mine.mp3\n48 road.mp3\ndocks gone.mp3\n").unwrap();
        std::fs::write(dir.join("mine.mp3"), b"").unwrap();
        std::fs::write(dir.join("road.mp3"), b"").unwrap();
        let found = read(&dir, &songs);
        assert_eq!(
            found.keys().copied().collect::<std::collections::BTreeSet<_>>(),
            [48, 50].into(),
            "listed, and there"
        );
        std::fs::remove_dir_all(dir).ok();
    }
}
