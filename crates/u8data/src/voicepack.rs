//! Voice packs: one `.voice` file per speaker, a plain zip (any zip tool opens or makes one). It
//! holds `speaker.txt` (whose voice and a name: `7 mordea`, see Who; one person who is several
//! things in the game lists them with commas, `s754,s572 lothian`) and an MP3 per line, named by
//! the line it speaks (see the viewer's voices). Stored or deflated entries; no zip64.
use std::collections::HashMap;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// The file in a pack naming whose voice it is.
pub const SPEAKER: &str = "speaker.txt";

/// Whose voice a pack is: an NPC by number (`7`), anyone of a shape (`s97`), for people with
/// no number, like Toran at the execution, or one of a shape by its quality (`s623q4`), for those
/// who share a shape and are told apart by it, like the Ancient Necromancers.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Who {
    Npc(u16),
    Shape(u16),
    Quality(u16, u16),
}

impl std::str::FromStr for Who {
    type Err = std::num::ParseIntError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let Some(n) = s.strip_prefix(['s', 'S']) else { return s.parse().map(Self::Npc) };
        match n.split_once(['q', 'Q']) {
            Some((n, q)) => Ok(Self::Quality(n.parse()?, q.parse()?)),
            None => n.parse().map(Self::Shape),
        }
    }
}

/// A pack's index: where each entry's data is.
#[derive(Clone)]
pub struct Pack {
    path: PathBuf,
    /// File name (folders in the zip left off) → (method, compressed size, local header offset).
    entries: HashMap<String, (u16, u32, u32)>,
}

fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}
fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}
fn bad(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why.to_string())
}

impl Pack {
    /// Read a pack's index (its central directory: the clips are read when wanted).
    pub fn open(path: &Path) -> io::Result<Self> {
        let mut f = std::fs::File::open(path)?;
        let len = f.metadata()?.len();
        // The end record is in the last 22 bytes, or before a comment of up to 64 KB.
        let tail_len = len.min(22 + 0xffff);
        let mut tail = vec![0; tail_len as usize];
        f.seek(SeekFrom::Start(len - tail_len))?;
        f.read_exact(&mut tail)?;
        let end = (0..tail.len().saturating_sub(21))
            .rev()
            .find(|&i| tail[i..].starts_with(&[0x50, 0x4b, 5, 6]))
            .ok_or_else(|| bad("not a zip"))?;
        let (count, size, at) = (u16_at(&tail, end + 10), u32_at(&tail, end + 12), u32_at(&tail, end + 16));
        let mut data = vec![0; size as usize];
        f.seek(SeekFrom::Start(at as u64))?;
        f.read_exact(&mut data)?;
        let mut entries = HashMap::new();
        let mut i = 0;
        for _ in 0..count {
            if data.len() < i + 46 || !data[i..].starts_with(&[0x50, 0x4b, 1, 2]) {
                return Err(bad("broken central directory"));
            }
            let (method, size, offset) = (u16_at(&data, i + 10), u32_at(&data, i + 20), u32_at(&data, i + 42));
            let (n, x, c) =
                (u16_at(&data, i + 28) as usize, u16_at(&data, i + 30) as usize, u16_at(&data, i + 32) as usize);
            let name = String::from_utf8_lossy(data.get(i + 46..i + 46 + n).ok_or_else(|| bad("short name"))?);
            let file = name.rsplit('/').next().unwrap_or_default();
            if !file.is_empty() {
                entries.insert(file.to_string(), (method, size, offset));
            }
            i += 46 + n + x + c;
        }
        Ok(Self { path: path.to_path_buf(), entries })
    }

    /// An entry's contents, if it's there.
    pub fn read(&self, name: &str) -> Option<Vec<u8>> {
        let &(method, size, offset) = self.entries.get(name)?;
        let mut f = std::fs::File::open(&self.path).ok()?;
        let mut head = [0u8; 30];
        f.seek(SeekFrom::Start(offset as u64)).ok()?;
        f.read_exact(&mut head).ok()?;
        let skip = u16_at(&head, 26) as i64 + u16_at(&head, 28) as i64;
        f.seek(SeekFrom::Current(skip)).ok()?;
        let mut raw = vec![0; size as usize];
        f.read_exact(&mut raw).ok()?;
        match method {
            0 => Some(raw),
            8 => {
                let mut out = vec![];
                flate2::read::DeflateDecoder::new(&raw[..]).read_to_end(&mut out).ok()?;
                Some(out)
            }
            _ => None,
        }
    }

    /// Whose voice (see [`whos`]), and the pack's name.
    pub fn speaker(&self) -> Option<(Vec<Who>, String)> {
        let text = String::from_utf8(self.read(SPEAKER)?).ok()?;
        let (n, name) = text.trim().split_once(char::is_whitespace)?;
        Some((whos(n)?, name.trim().to_string()))
    }
}

/// Whose voice a speaker line gives: one [`Who`], or several with commas (`s754,s572`).
pub fn whos(s: &str) -> Option<Vec<Who>> {
    s.split(',').map(|w| w.trim().parse().ok()).collect()
}

/// Write a pack: `files` (name, contents) stored as they are (MP3s don't shrink).
pub fn write(path: &Path, files: &[(String, Vec<u8>)]) -> io::Result<()> {
    let (mut out, mut dir) = (vec![], vec![]);
    for (name, data) in files {
        let mut crc = flate2::Crc::new();
        crc.update(data);
        let (n, size, crc, at) = (name.len() as u16, data.len() as u32, crc.sum(), out.len() as u32);
        // (Version 2.0, no flags, stored, a fixed date: 1 Jan 2000.)
        let common = [
            &20u16.to_le_bytes()[..],
            &0u16.to_le_bytes(),
            &0u16.to_le_bytes(),
            &0u16.to_le_bytes(),
            &0x2821u16.to_le_bytes(),
            &crc.to_le_bytes(),
            &size.to_le_bytes(),
            &size.to_le_bytes(),
            &n.to_le_bytes(),
            &0u16.to_le_bytes(),
        ]
        .concat();
        out.extend_from_slice(&[0x50, 0x4b, 3, 4]);
        out.extend_from_slice(&common);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(data);
        dir.extend_from_slice(&[0x50, 0x4b, 1, 2]);
        dir.extend_from_slice(&20u16.to_le_bytes());
        dir.extend_from_slice(&common);
        dir.extend_from_slice(&[0; 10]); // (comment length, disk, attributes)
        dir.extend_from_slice(&at.to_le_bytes());
        dir.extend_from_slice(name.as_bytes());
    }
    let (count, size, at) = (files.len() as u16, dir.len() as u32, out.len() as u32);
    out.extend_from_slice(&dir);
    out.extend_from_slice(&[0x50, 0x4b, 5, 6, 0, 0, 0, 0]);
    out.extend_from_slice(
        &[&count.to_le_bytes()[..], &count.to_le_bytes(), &size.to_le_bytes(), &at.to_le_bytes(), &[0, 0]].concat(),
    );
    std::fs::File::create(path)?.write_all(&out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pack written here reads back; so does one deflated, in a folder (as a zip tool makes).
    #[test]
    fn packs_write_and_read() {
        let dir = std::env::temp_dir().join(format!("u8-voicepack-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("devon.voice");
        let clip = (0..5000u32).map(|i| (i * 7 % 251) as u8).collect::<Vec<_>>();
        write(&p, &[(SPEAKER.into(), b"2 devon\n".to_vec()), ("892362dd056bbf55.mp3".into(), clip.clone())]).unwrap();
        let pack = Pack::open(&p).unwrap();
        assert_eq!(pack.speaker(), Some((vec![Who::Npc(2)], "devon".into())));
        assert_eq!(whos("s754,s572"), Some(vec![Who::Shape(754), Who::Shape(572)]));
        assert_eq!(whos("s754,"), None);
        assert_eq!(
            ["s97".parse(), "S97".parse(), "97".parse(), "s623q4".parse()],
            [Ok(Who::Shape(97)), Ok(Who::Shape(97)), Ok(Who::Npc(97)), Ok(Who::Quality(623, 4))]
        );
        assert!(["sx", "", "s623q", "sq4", "97q4"].iter().all(|s| s.parse::<Who>().is_err()));
        assert_eq!(pack.read("892362dd056bbf55.mp3"), Some(clip.clone()));
        assert!(pack.read("nothing.mp3").is_none());
        // Deflated, under a folder: built by hand as zip tools lay it out.
        let mut z = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::default());
        z.write_all(&clip).unwrap();
        let packed = z.finish().unwrap();
        let mut crc = flate2::Crc::new();
        crc.update(&clip);
        let name = b"devon/892362dd056bbf55.mp3";
        let mut f = vec![0x50, 0x4b, 3, 4, 20, 0, 0, 0, 8, 0, 0, 0, 0, 0];
        f.extend_from_slice(&crc.sum().to_le_bytes());
        f.extend_from_slice(&(packed.len() as u32).to_le_bytes());
        f.extend_from_slice(&(clip.len() as u32).to_le_bytes());
        f.extend_from_slice(&(name.len() as u16).to_le_bytes());
        f.extend_from_slice(&[0, 0]);
        f.extend_from_slice(name);
        f.extend_from_slice(&packed);
        let at = f.len() as u32;
        f.extend_from_slice(&[0x50, 0x4b, 1, 2, 20, 0, 20, 0, 0, 0, 8, 0, 0, 0, 0, 0]);
        f.extend_from_slice(&crc.sum().to_le_bytes());
        f.extend_from_slice(&(packed.len() as u32).to_le_bytes());
        f.extend_from_slice(&(clip.len() as u32).to_le_bytes());
        f.extend_from_slice(&(name.len() as u16).to_le_bytes());
        f.extend_from_slice(&[0; 16]);
        f.extend_from_slice(name);
        let size = f.len() as u32 - at;
        f.extend_from_slice(&[0x50, 0x4b, 5, 6, 0, 0, 0, 0, 1, 0, 1, 0]);
        f.extend_from_slice(&size.to_le_bytes());
        f.extend_from_slice(&at.to_le_bytes());
        f.extend_from_slice(&[0, 0]);
        let q = dir.join("by-hand.voice");
        std::fs::write(&q, f).unwrap();
        assert_eq!(Pack::open(&q).unwrap().read("892362dd056bbf55.mp3"), Some(clip));
        std::fs::remove_dir_all(&dir).ok();
    }
}
