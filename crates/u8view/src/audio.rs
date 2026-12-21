//! Audio: music (MUSIC.FLX through a SoundFont), sound effects (SOUND.FLX) and speech
//! (SOUND/E<shape>.FLX), mixed into one cpal stream. Effects can be placed at an item: the
//! viewer updates their volume and pan as the camera moves.
use anyhow::{anyhow, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SizedSample};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use u8data::{flex::Flex, music, sound};
use u8engine::ObjId;

/// What a voice is playing, so it can be found again to stop or move it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Sfx(u16),
    Speech,
}

struct Voice {
    kind: Kind,
    /// Item it comes from (0 = everywhere).
    item: ObjId,
    pcm: Arc<Vec<f32>>,
    pos: f64,
    /// Source samples per output sample.
    step: f64,
    looping: bool,
    /// A background sound (see [`AMBIENT`]).
    bg: bool,
    /// Script-set volume (0–1) and placement gains (left, right).
    volume: f32,
    gain: [f32; 2],
    /// A voice pack's line: the other sounds are turned down while it plays.
    ducks: bool,
}

/// A recording played as a song (a remade soundtrack's MP3: see the soundtrack module),
/// decoded as it plays, round and round.
struct Track {
    format: Box<dyn symphonia::core::formats::FormatReader>,
    decoder: Box<dyn symphonia::core::codecs::Decoder>,
    id: u32,
    /// Decoded (left, right) frames not yet played, and how far into them (source frames).
    buf: std::collections::VecDeque<[f32; 2]>,
    pos: f64,
    /// Source frames per output frame.
    step: f64,
    looping: bool,
}

impl Track {
    fn open(path: &Path, out_rate: u32, looping: bool) -> Option<Self> {
        use symphonia::core::{codecs::DecoderOptions, io::MediaSourceStream};
        let file = std::fs::File::open(path).ok()?;
        let stream = MediaSourceStream::new(Box::new(file), Default::default());
        let mut hint = symphonia::core::probe::Hint::new();
        hint.with_extension("mp3");
        let probed =
            symphonia::default::get_probe().format(&hint, stream, &Default::default(), &Default::default()).ok()?;
        let track = probed.format.default_track()?;
        let (id, rate) = (track.id, track.codec_params.sample_rate.unwrap_or(44_100));
        let decoder = symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default()).ok()?;
        let step = rate as f64 / out_rate as f64;
        Some(Self { format: probed.format, decoder, id, buf: Default::default(), pos: 0.0, step, looping })
    }

    /// More frames decoded; at the end, back to the start if looping. False when it's over.
    fn decode(&mut self) -> bool {
        use symphonia::core::{audio::SampleBuffer, errors::Error, formats::SeekMode, formats::SeekTo};
        for _ in 0..2 {
            while let Ok(packet) = self.format.next_packet() {
                if packet.track_id() != self.id {
                    continue;
                }
                let buf = match self.decoder.decode(&packet) {
                    Ok(b) => b,
                    Err(Error::DecodeError(_)) => continue, // (a bad frame: skipped)
                    Err(_) => break,
                };
                let spec = *buf.spec();
                let n = spec.channels.count().max(1);
                let mut samples = SampleBuffer::<f32>::new(buf.capacity() as u64, spec);
                samples.copy_interleaved_ref(buf);
                self.buf.extend(samples.samples().chunks(n).map(|f| [f[0], f[(n > 1) as usize]]));
                return true;
            }
            let start = SeekTo::Time { time: Default::default(), track_id: Some(self.id) };
            if !self.looping || self.format.seek(SeekMode::Coarse, start).is_err() {
                return false;
            }
            self.decoder.reset();
        }
        false
    }

    /// Mix into `l` and `r` at `gain`. False once it's over (not looping).
    fn render(&mut self, gain: f32, l: &mut [f32], r: &mut [f32]) -> bool {
        for (a, b) in l.iter_mut().zip(r.iter_mut()) {
            while self.buf.len() < self.pos as usize + 2 {
                if !self.decode() {
                    return false;
                }
            }
            let i = self.pos as usize;
            let f = (self.pos - i as f64) as f32;
            let (x, y) = (self.buf[i], self.buf[i + 1]);
            *a += (x[0] * (1.0 - f) + y[0] * f) * gain;
            *b += (x[1] * (1.0 - f) + y[1] * f) * gain;
            self.pos += self.step;
        }
        let done = (self.pos as usize).min(self.buf.len());
        self.buf.drain(..done);
        self.pos -= done as f64;
        true
    }
}

#[derive(Default)]
struct Mixer {
    seq: Option<music::Sequencer>,
    /// A song to go on to when the one playing (not looping) ends: after the fanfare.
    next: Option<Vec<music::Event>>,
    /// A recording playing in place of the game's song, its level, and one to go on to.
    track: Option<Track>,
    track_gain: f32,
    next_track: Option<Track>,
    voices: Vec<Voice>,
    sfx_gain: f32,
    /// The player's levels (0–1) for sound effects and for spoken lines (voice packs, the Titans).
    effects: f32,
    speech: f32,
    /// How far the other sounds are turned down for a voice pack's line (0 to 1, eased).
    ducked: f32,
}

impl Mixer {
    fn render(&mut self, l: &mut [f32], r: &mut [f32]) {
        match (&mut self.track, &mut self.seq) {
            (Some(t), _) => {
                l.iter_mut().chain(r.iter_mut()).for_each(|v| *v = 0.0);
                if !t.render(self.track_gain, l, r) {
                    self.track = self.next_track.take();
                }
            }
            (None, Some(s)) => {
                s.render(l, r);
                if s.finished() {
                    if let Some(next) = self.next.take() {
                        s.play(next);
                        s.looping = true;
                    } else if self.next_track.is_some() {
                        self.track = self.next_track.take();
                    }
                }
            }
            (None, None) => l.iter_mut().chain(r.iter_mut()).for_each(|v| *v = 0.0),
        }
        // (Eased over about a tenth of a second, a callback's worth at a time.)
        let want = self.voices.iter().any(|v| v.ducks) as u8 as f32;
        self.ducked += (want - self.ducked).clamp(-0.1, 0.1);
        let (g, ducked, effects, speech) = (self.sfx_gain, self.ducked, self.effects, self.speech);
        self.voices.retain_mut(|v| {
            let g = match v.kind {
                Kind::Speech => g * speech,
                _ if v.ducks => g,
                _ => g * effects * (1.0 - DUCK * ducked),
            };
            let n = v.pcm.len();
            for (a, b) in l.iter_mut().zip(r.iter_mut()) {
                if v.pos >= n as f64 {
                    if !v.looping || n == 0 {
                        return false;
                    }
                    v.pos -= n as f64;
                }
                let i = v.pos as usize;
                let f = (v.pos - i as f64) as f32;
                let s = v.pcm[i] * (1.0 - f) + v.pcm[(i + 1) % n] * f;
                let s = s * v.volume * g;
                *a += s * v.gain[0];
                *b += s * v.gain[1];
                v.pos += v.step;
            }
            true
        });
    }
}

/// Decoded samples and their rate.
type Clip = (Arc<Vec<f32>>, u32);

/// Decoded clips, loaded on first use.
struct Bank {
    flex: Flex,
    clips: HashMap<usize, Option<Clip>>,
}

impl Bank {
    fn open(path: Option<PathBuf>) -> Option<Self> {
        let flex = Flex::parse(std::fs::read(path?).ok()?).ok()?;
        Some(Self { flex, clips: HashMap::new() })
    }
    fn clip(&mut self, i: usize) -> Option<Clip> {
        let flex = &self.flex;
        self.clips
            .entry(i)
            .or_insert_with(|| flex.get(i).and_then(sound::decode).map(|s| (Arc::new(s.to_f32()), s.rate)))
            .clone()
    }
}

/// MUSIC.FLX songs: fighting, an enemy falling, the Avatar dying (ScummVM's constants).
/// Background sounds: looping effects (fireplaces, fountains: the scripts' playAmbientSFX) and
/// the ones that repeat on their own ([`QUIETER`]), at a quarter of other effects, times the
/// player's "Background sounds" setting. The original plays its loops at full volume and other
/// effects at half (ScummVM's AudioProcess: 0xff against 0x80), so a fireplace drowns out
/// everything near it; Ryan finds them far too loud there and here.
const AMBIENT: f32 = 0.25;
/// While a voice pack's line plays, the other sounds are turned down by this much (to about a
/// third), so wind or a fire doesn't drown it out.
const DUCK: f32 = 0.65;
/// A voice pack's clips are evened out to this loudest point (their own levels vary by voice).
const CLIP_PEAK: f32 = 0.8;

/// The music volume's step on the keys (9 and 0); the settings go by 1%.
pub const VOLUME_STEP: f32 = 0.05;

/// Footsteps' levels against other effects, walking and running.
const WALK_STEP: f32 = 0.5;
const RUN_STEP: f32 = 0.8;

/// Effects that repeat on their own and grate: background sounds too.
const QUIETER: [u16; 2] = [
    0x7a, // the hourglass's tick (HOURGLAS, as it turns; nothing else plays it)
    0xa3, // dripping water (DRIPS, DRIPS2: each drip as it animates)
];

/// Background sounds Ryan finds too loud even so, turned down by a tenth more: the docks' wind
/// and creaks by the Tenebrae bridge (the SFX marker's 0x73 and 0x74) and dripping water.
const SOFTER: [u16; 3] = [0x73, 0x74, 0xa3];

/// A level from the settings: 0 to 1, by 1%.
pub fn level(v: f32) -> f32 {
    ((v * 100.0).round() / 100.0).clamp(0.0, 1.0)
}

/// Left and right gains for a sound at `vol` (0–1) panned `pan` (−1 left … 1 right).
fn gain(vol: f32, pan: f32) -> [f32; 2] {
    [vol * (1.0 - pan.max(0.0) * 0.7), vol * (1.0 + pan.min(0.0) * 0.7)]
}

/// Is `sfx` a background sound by itself (looping, or one of [`QUIETER`])?
fn background(sfx: u16, looping: bool) -> bool {
    looping || QUIETER.contains(&sfx)
}

/// An effect's volume: what the script set (1 if nothing), less for a background sound (`bg`;
/// `ambience`: the player's setting for those, 0 to 1).
fn sfx_level(sfx: u16, script: Option<f32>, bg: bool, ambience: f32) -> f32 {
    let trim = if SOFTER.contains(&sfx) { 0.9 } else { 1.0 };
    trim * script.unwrap_or(1.0) * if bg { AMBIENT * ambience } else { 1.0 }
}
const COMBAT_SONG: usize = 98;
/// Running out of the combat stance (WORLD.C plays it as the weapon goes away).
const COMBAT_RUN_SONG: usize = 110;
const FANFARE_SONG: usize = 109;
const DEATH_SONG: usize = 44;

pub struct Audio {
    _stream: cpal::Stream,
    mix: Arc<Mutex<Mixer>>,
    rate: u32,
    data: PathBuf,
    music: Option<Flex>,
    pub songs: Vec<music::Song>,
    pub current: Option<usize>,
    pub volume: f32,
    /// The player's levels for sound effects and spoken lines, 0–1.
    pub effects_volume: f32,
    pub voice_volume: f32,
    /// Music switched off by the player.
    off: bool,
    /// The song scripts last asked for (resumed when music is switched back on).
    wanted: Option<usize>,
    effects: Option<Bank>,
    pub sfx_on: bool,
    /// Footsteps heard (Settings: Footsteps).
    pub steps_on: bool,
    /// People's lines spoken from a voice pack (Settings: Voices).
    pub voices_on: bool,
    /// A SoundFont or a remade soundtrack was found (music can play).
    pub music_ready: bool,
    /// The remade soundtrack's recordings, and whether they're played (Settings: Soundtrack).
    pub soundtrack: crate::soundtrack::Soundtrack,
    pub remade: bool,
    /// Fighting, running out of a fight, or dead: that song (MUSIC.FLX) holds, the game's wait.
    combat: Option<usize>,
    /// Script-set volume per effect.
    sfx_volume: HashMap<u16, f32>,
    /// The player's level for background sounds (fires, drips, fountains), 0–1.
    pub ambience: f32,
    speech: HashMap<u32, Option<(Bank, Vec<String>)>>,
}

impl Audio {
    /// Opens the output device. Music needs a SoundFont; effects and speech work without one.
    pub fn new(data: &Path) -> Result<Self> {
        let device = cpal::default_host().default_output_device().ok_or_else(|| anyhow!("no audio output device"))?;
        let cfg = device.default_output_config()?;
        let rate = cfg.sample_rate();
        let mix = Arc::new(Mutex::new(Mixer { sfx_gain: 0.8, effects: 1.0, speech: 1.0, ..Default::default() }));
        let music =
            u8data::find_file(data, "SOUND/MUSIC.FLX").ok().and_then(|p| Flex::parse(std::fs::read(p).ok()?).ok());
        let songs = music.as_ref().map(music::songs).unwrap_or_default();
        // (Also beside the program, a few folders up as the game is looked for, and with the settings.)
        let mut near: Vec<PathBuf> = std::env::current_exe()
            .map(|e| e.ancestors().skip(1).take(4).map(PathBuf::from).collect())
            .unwrap_or_default();
        near.extend(crate::settings::dir());
        match music::find_soundfont(data, &near) {
            Some(sf) => match music::Sequencer::new(&sf, rate) {
                Ok(seq) => {
                    eprintln!("music: {} songs, SoundFont {}, {rate} Hz", songs.len(), sf.display());
                    mix.lock().unwrap().seq = Some(seq);
                }
                Err(e) => eprintln!("music disabled: {e}"),
            },
            None => eprintln!(
                "music disabled: no SoundFont: put a General MIDI .sf2 in the game folder, next to the program or in {} (Fedora: `sudo dnf install fluid-soundfont-gm`), or set U8_SOUNDFONT=/path/to/GM.sf2",
                crate::settings::dir().map_or("the settings folder".into(), |d| d.display().to_string())
            ),
        }
        let effects = Bank::open(u8data::find_file(data, "SOUND/SOUND.FLX").ok());
        if effects.is_none() {
            eprintln!("sound effects disabled: no SOUND/SOUND.FLX");
        }
        let stream = match cfg.sample_format() {
            cpal::SampleFormat::F32 => build::<f32>(&device, cfg.into(), mix.clone())?,
            cpal::SampleFormat::I16 => build::<i16>(&device, cfg.into(), mix.clone())?,
            cpal::SampleFormat::I32 => build::<i32>(&device, cfg.into(), mix.clone())?,
            cpal::SampleFormat::U16 => build::<u16>(&device, cfg.into(), mix.clone())?,
            f => return Err(anyhow!("unsupported audio sample format {f}")),
        };
        stream.play()?;
        let soundtrack = crate::soundtrack::Soundtrack::find(data, &songs);
        if !soundtrack.is_empty() {
            eprintln!("music: a remade soundtrack found");
        }
        let music_ready = mix.lock().unwrap().seq.is_some() || !soundtrack.is_empty();
        Ok(Self {
            music_ready,
            soundtrack,
            remade: true,
            _stream: stream,
            mix,
            rate,
            data: data.to_path_buf(),
            music,
            songs,
            current: None,
            volume: 0.5,
            effects_volume: 1.0,
            voice_volume: 1.0,
            off: false,
            wanted: None,
            combat: None,
            effects,
            sfx_on: true,
            steps_on: true,
            voices_on: true,
            sfx_volume: HashMap::new(),
            ambience: 1.0,
            speech: HashMap::new(),
        })
    }

    fn mixer(&self) -> std::sync::MutexGuard<'_, Mixer> {
        self.mix.lock().unwrap_or_else(|e| e.into_inner())
    }

    // --- music ---

    /// The remade soundtrack's recording of song `i` of `songs`, opened, if it's played.
    fn recording(&self, i: Option<usize>, looping: bool) -> Option<Track> {
        let path = self.soundtrack.get(self.songs.get(i?)?.index).filter(|_| self.remade)?;
        Track::open(path, self.rate, looping)
    }

    /// Play song `i` of `songs` (None = stop): its recording (a remade soundtrack's), else the
    /// game's own.
    pub fn play(&mut self, i: Option<usize>) {
        let track = self.recording(i, true);
        let events = i
            .filter(|_| track.is_none())
            .and_then(|i| self.songs.get(i))
            .and_then(|s| music::parse_xmidi(self.music.as_ref()?.get(s.index)?, 0))
            .unwrap_or_default();
        let (volume, playing) = (self.volume, track.is_some() || !events.is_empty());
        let mut mix = self.mixer();
        (mix.next, mix.next_track, mix.track, mix.track_gain) = (None, None, track, volume);
        if let Some(seq) = &mut mix.seq {
            seq.play(events);
            seq.looping = true;
            seq.set_volume(volume);
        }
        drop(mix);
        self.current = i.filter(|_| playing);
    }

    /// The remade soundtrack on or off: the song playing starts again as it's now heard.
    pub fn set_remade(&mut self, on: bool) {
        if on != self.remade {
            self.remade = on;
            if !self.off {
                self.play(self.current);
            }
        }
    }

    /// Play MUSIC.FLX entry `index` (what scripts ask for; 0 stops). Leaves it alone if it's already
    /// playing or the player switched music off.
    pub fn play_track(&mut self, index: usize) {
        let i = self.songs.iter().position(|s| s.index == index);
        self.wanted = i;
        if !self.off && self.combat.is_none() && self.current != i && (i.is_some() || index == 0) {
            self.play(i);
        }
    }

    /// The Avatar fights (combat music, 98: NPC.C setInCombat), runs out of the stance (110) or
    /// stops (back to what the game last asked for: restoreMusic).
    pub fn set_combat(&mut self, on: bool, running: bool) {
        let want = if on { Some(COMBAT_SONG) } else { running.then_some(COMBAT_RUN_SONG) };
        if want == self.combat {
            return;
        }
        self.combat = want;
        if !self.off {
            let song = want.map_or(self.wanted, |n| self.songs.iter().position(|s| s.index == n));
            self.play(song);
        }
    }

    /// An enemy fell: the fanfare (109) once, then the combat music again.
    pub fn fanfare(&mut self) {
        let song = |n: usize| self.songs.iter().position(|s| s.index == n);
        let (Some(f), Some(c)) = (song(FANFARE_SONG), song(COMBAT_SONG)) else { return };
        if self.off || self.combat != Some(COMBAT_SONG) {
            return;
        }
        self.play(Some(f));
        let back_track = self.recording(Some(c), true);
        let back = back_track.is_none().then(|| {
            music::parse_xmidi(self.music.as_ref().and_then(|m| m.get(self.songs[c].index)).unwrap_or_default(), 0)
        });
        let mut mix = self.mixer();
        if let Some(seq) = &mut mix.seq {
            seq.looping = false;
        }
        if let Some(t) = &mut mix.track {
            t.looping = false; // (the fanfare's own recording, if it has one: once)
        }
        (mix.next, mix.next_track) = (back.flatten(), back_track);
    }

    /// The Avatar died: its lament (44), and the game's songs wait.
    pub fn death(&mut self) {
        self.combat = Some(DEATH_SONG);
        if !self.off {
            self.play(self.songs.iter().position(|s| s.index == DEATH_SONG));
        }
    }

    /// The MUSIC.FLX entry the game last asked for (to come back to after the credits).
    pub fn wanted_track(&self) -> usize {
        self.wanted.and_then(|i| self.songs.get(i)).map_or(0, |s| s.index)
    }

    pub fn next(&mut self, step: isize) {
        if self.songs.is_empty() {
            return;
        }
        let n = self.songs.len() as isize;
        let i = self.current.map_or(0, |c| (c as isize + step).rem_euclid(n) as usize);
        self.off = false;
        self.play(Some(i));
    }

    /// Music off, or back on with the song the map wants (else `fallback`).
    pub fn toggle(&mut self, fallback: usize) {
        self.off = !self.off;
        self.play(if self.off { None } else { Some(self.wanted.unwrap_or(fallback)) });
    }

    pub fn music_on(&self) -> bool {
        !self.off
    }

    /// Music off until switched back on (scripts' songs are ignored meanwhile).
    pub fn music_off(&mut self) {
        self.off = true;
        self.play(None);
    }

    /// The music's volume changed by `d`, kept to the steps (5%).
    pub fn change_volume(&mut self, d: f32) {
        self.volume = level(self.volume + d);
        self.set_music_level(1.0);
    }

    /// The sound effects' level (0–1, by 1%).
    pub fn set_effects_volume(&mut self, v: f32) {
        self.effects_volume = level(v);
        self.mixer().effects = self.effects_volume;
    }

    /// Spoken lines' level (0–1, by 1%): voice packs, the Titans and the Guardian.
    pub fn set_voice_volume(&mut self, v: f32) {
        self.voice_volume = level(v);
        self.mixer().speech = self.voice_volume;
    }

    /// The music at `level` (0–1) of its volume, while a film fades it out.
    pub fn set_music_level(&mut self, level: f32) {
        let v = self.volume * level.clamp(0.0, 1.0);
        let mut mix = self.mixer();
        mix.track_gain = v;
        if let Some(s) = &mut mix.seq {
            s.set_volume(v);
        }
    }

    // --- effects ---

    /// Start effect `sfx` (placed at `item` unless 0, at `at`: (volume, pan) where it is now, if
    /// known); a looping one replaces itself. `bg`: from something that makes background sound
    /// (as well as loops and [`QUIETER`]).
    pub fn sfx(&mut self, sfx: u16, item: ObjId, looping: bool, bg: bool, at: Option<(f32, f32)>) {
        self.play_sfx(sfx, item, looping, bg, at, 1.0);
    }

    /// A footstep, quieter than other effects (the original's 128 walking, 200 running, of 255),
    /// unless the player turned them off.
    pub fn step(&mut self, sfx: u16, item: ObjId, run: bool, at: Option<(f32, f32)>) {
        if self.steps_on {
            self.play_sfx(sfx, item, false, false, at, if run { RUN_STEP } else { WALK_STEP });
        }
    }

    fn play_sfx(&mut self, sfx: u16, item: ObjId, looping: bool, bg: bool, at: Option<(f32, f32)>, level: f32) {
        if !self.sfx_on {
            return;
        }
        let Some((pcm, rate)) = self.effects.as_mut().and_then(|b| b.clip(sfx as usize)) else { return };
        let bg = bg || background(sfx, looping);
        let volume = level * sfx_level(sfx, self.sfx_volume.get(&sfx).copied(), bg, self.ambience);
        let step = rate as f64 / self.rate as f64;
        let mut mix = self.mixer();
        if looping {
            mix.voices.retain(|v| (v.kind, v.item) != (Kind::Sfx(sfx), item));
        }
        // (Placed from the start: a far drip doesn't tick at full volume for a frame.)
        let gain = at.map_or([1.0; 2], |(vol, pan)| gain(vol, pan));
        mix.voices.push(Voice {
            kind: Kind::Sfx(sfx),
            item,
            pcm,
            pos: 0.0,
            step,
            looping,
            bg,
            volume,
            gain,
            ducks: false,
        });
    }

    pub fn stop_sfx(&mut self, sfx: u16, item: Option<ObjId>) {
        self.mixer().voices.retain(|v| !(v.kind == Kind::Sfx(sfx) && item.is_none_or(|i| i == v.item)));
    }

    pub fn set_sfx_volume(&mut self, sfx: u16, volume: u8) {
        let v = volume as f32 / 255.0;
        self.sfx_volume.insert(sfx, v);
        let mut mix = self.mixer();
        for x in mix.voices.iter_mut().filter(|x| x.kind == Kind::Sfx(sfx)) {
            x.volume = sfx_level(sfx, Some(v), x.bg, self.ambience);
        }
    }

    /// The player's level for background sounds (0–1): those playing follow at once.
    pub fn set_ambience(&mut self, level: f32) {
        self.ambience = level.clamp(0.0, 1.0);
        let mut mix = self.mixer();
        for x in mix.voices.iter_mut() {
            if let Kind::Sfx(sfx) = x.kind {
                x.volume = sfx_level(sfx, self.sfx_volume.get(&sfx).copied(), x.bg, self.ambience);
            }
        }
    }

    pub fn toggle_sfx(&mut self) {
        self.sfx_on = !self.sfx_on;
        if !self.sfx_on {
            self.mixer().voices.clear();
        }
    }

    /// Re-place every voice tied to an item: `place(item)` gives (volume, pan −1…1), or None to
    /// leave it where it was.
    pub fn place(&mut self, place: impl Fn(ObjId) -> Option<(f32, f32)>) {
        for v in self.mixer().voices.iter_mut().filter(|v| v.item != 0) {
            if let Some((vol, pan)) = place(v.item) {
                v.gain = gain(vol, pan);
            }
        }
    }

    // --- speech ---

    /// Speak a bark if its speaker (`shape`) has recorded lines matching the text. Returns how
    /// long it lasts.
    pub fn speak(&mut self, shape: u32, text: &str, item: ObjId) -> Option<f32> {
        let data = self.data.clone();
        let (bank, phrases) = self
            .speech
            .entry(shape)
            .or_insert_with(|| {
                let bank = Bank::open(u8data::lang::file(&data, &format!("SOUND/{{}}{shape}.FLX")).ok())?;
                let phrases = sound::phrases(&bank.flex);
                Some((bank, phrases))
            })
            .as_mut()?;
        let lines = match_phrases(phrases, text);
        if lines.is_empty() {
            return None;
        }
        let (mut pcm, mut rate) = (vec![], 11111);
        for n in lines {
            if let Some((clip, r)) = bank.clip(n + 1) {
                pcm.extend(clip.iter());
                pcm.extend(std::iter::repeat_n(0.0, r as usize / 8)); // a breath between lines
                rate = r;
            }
        }
        let secs = pcm.len() as f32 / rate as f32;
        let step = rate as f64 / self.rate as f64;
        let mut mix = self.mixer();
        mix.voices.retain(|v| (v.kind, v.item) != (Kind::Speech, item));
        let voice = Voice {
            kind: Kind::Speech,
            item,
            pcm: Arc::new(pcm),
            pos: 0.0,
            step,
            looping: false,
            bg: false,
            volume: 1.2,
            gain: [1.0; 2],
            ducks: false,
        };
        mix.voices.push(voice);
        Some(secs)
    }

    /// Speak a voice pack's clip (an MP3) for a bark by `item`, the other sounds turned down
    /// meanwhile. Returns how long it lasts.
    pub fn speak_clip(&mut self, mp3: Vec<u8>, item: ObjId) -> Option<f32> {
        let (pcm, rate) = decode_mp3(mp3)?;
        let secs = pcm.len() as f32 / rate as f32;
        let step = rate as f64 / self.rate as f64;
        let mut mix = self.mixer();
        mix.voices.retain(|v| (v.kind, v.item) != (Kind::Speech, item));
        let pcm = Arc::new(pcm);
        mix.voices.push(Voice {
            kind: Kind::Speech,
            item,
            pcm,
            pos: 0.0,
            step,
            looping: false,
            bg: false,
            volume: 1.0,
            gain: [1.0; 2],
            ducks: true,
        });
        Some(secs)
    }

    /// Play a recorded line as it is (the films' speech).
    pub fn say(&mut self, s: &sound::Sample) {
        let step = s.rate as f64 / self.rate as f64;
        let pcm = Arc::new(s.to_f32());
        let mut mix = self.mixer();
        mix.voices.retain(|v| v.kind != Kind::Speech);
        let gain = [1.0; 2];
        mix.voices.push(Voice {
            kind: Kind::Speech,
            item: 0,
            pcm,
            pos: 0.0,
            step,
            looping: false,
            bg: false,
            volume: 1.2,
            gain,
            ducks: false,
        });
    }

    /// `item`'s speech moved on by a click: on to the next page's words in the line (seconds
    /// in), or the line over. (Others speaking at the same time go on as they were.)
    pub fn skip_speech(&mut self, item: ObjId, s: crate::ui::Skip) {
        let rate = self.rate as f64;
        let mut mix = self.mixer();
        let mine = |v: &Voice| (v.kind, v.item) == (Kind::Speech, item);
        match s {
            crate::ui::Skip::Line => mix.voices.retain(|v| !mine(v)),
            crate::ui::Skip::Page(at) => {
                mix.voices.iter_mut().filter(|v| mine(v)).for_each(|v| v.pos = v.pos.max(at as f64 * rate * v.step))
            }
        }
    }

    pub fn stop_speech(&mut self) {
        self.mixer().voices.retain(|v| v.kind != Kind::Speech);
    }

    /// Stop every effect and line (e.g. leaving a map).
    pub fn hush(&mut self) {
        self.mixer().voices.clear();
    }
}

/// An MP3, mixed down to one channel: its samples and rate.
fn decode_mp3(mp3: Vec<u8>) -> Option<(Vec<f32>, u32)> {
    use symphonia::core::{audio::SampleBuffer, codecs::DecoderOptions, errors::Error, io::MediaSourceStream};
    let stream = MediaSourceStream::new(Box::new(std::io::Cursor::new(mp3)), Default::default());
    let mut hint = symphonia::core::probe::Hint::new();
    hint.with_extension("mp3");
    let probed =
        symphonia::default::get_probe().format(&hint, stream, &Default::default(), &Default::default()).ok()?;
    let mut format = probed.format;
    let track = format.default_track()?;
    let (id, mut rate) = (track.id, track.codec_params.sample_rate.unwrap_or(44_100));
    let mut decoder = symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default()).ok()?;
    let mut pcm = vec![];
    while let Ok(packet) = format.next_packet() {
        if packet.track_id() != id {
            continue;
        }
        let buf = match decoder.decode(&packet) {
            Ok(b) => b,
            Err(Error::DecodeError(_)) => continue, // (a bad frame: skipped)
            Err(_) => break,
        };
        let spec = *buf.spec();
        let n = spec.channels.count().max(1);
        rate = spec.rate;
        let mut samples = SampleBuffer::<f32>::new(buf.capacity() as u64, spec);
        samples.copy_interleaved_ref(buf);
        pcm.extend(samples.samples().chunks(n).map(|f| f.iter().sum::<f32>() / n as f32));
    }
    even_out(&mut pcm);
    (!pcm.is_empty()).then_some((pcm, rate))
}

/// A clip at one loudness: its loudest point at [`CLIP_PEAK`], a quiet one raised at most 4 times.
fn even_out(pcm: &mut [f32]) {
    let peak = pcm.iter().fold(0f32, |m, s| m.max(s.abs()));
    let k = (CLIP_PEAK / peak.max(1e-6)).min(4.0);
    pcm.iter_mut().for_each(|s| *s *= k);
}

fn norm(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// The recorded phrases a bark consists of, in order: greedily the longest phrase the remaining
/// text starts with. Empty unless the whole text is covered.
fn match_phrases(phrases: &[String], text: &str) -> Vec<usize> {
    let norm_phrases: Vec<String> = phrases.iter().map(|p| norm(p)).collect();
    let mut rest = norm(text);
    let mut out = vec![];
    while !rest.is_empty() {
        let best = norm_phrases
            .iter()
            .enumerate()
            .filter(|(_, p)| !p.is_empty() && rest.starts_with(p.as_str()))
            .max_by_key(|(_, p)| p.len());
        let Some((n, p)) = best else { return vec![] };
        out.push(n);
        rest = rest[p.len()..].trim_start().to_string();
    }
    out
}

fn build<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    cfg: cpal::StreamConfig,
    mix: Arc<Mutex<Mixer>>,
) -> Result<cpal::Stream> {
    let ch = cfg.channels as usize;
    let (mut l, mut r) = (Vec::<f32>::new(), Vec::<f32>::new());
    Ok(device.build_output_stream(
        cfg,
        move |out: &mut [T], _| {
            let frames = out.len() / ch.max(1);
            l.resize(frames, 0.0);
            r.resize(frames, 0.0);
            match mix.lock() {
                Ok(mut m) => m.render(&mut l, &mut r),
                Err(_) => l.iter_mut().chain(r.iter_mut()).for_each(|v| *v = 0.0),
            }
            for (i, frame) in out.chunks_mut(ch).enumerate() {
                for (c, v) in frame.iter_mut().enumerate() {
                    let s = if c % 2 == 0 { l[i] } else { r[i] };
                    *v = T::from_sample(s.clamp(-1.0, 1.0));
                }
            }
        },
        |e| eprintln!("audio: {e}"),
        None,
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice(pcm: Vec<f32>, step: f64, looping: bool) -> Voice {
        Voice {
            kind: Kind::Sfx(1),
            item: 0,
            pcm: Arc::new(pcm),
            pos: 0.0,
            step,
            looping,
            bg: false,
            volume: 1.0,
            gain: [1.0, 0.5],
            ducks: false,
        }
    }

    #[test]
    fn mixer_resamples_pans_and_retires_voices() {
        let mut m = Mixer { sfx_gain: 1.0, effects: 1.0, speech: 1.0, ..Default::default() };
        m.voices.push(voice(vec![0.0, 1.0], 0.5, false));
        let (mut l, mut r) = (vec![0.0; 6], vec![0.0; 6]);
        m.render(&mut l, &mut r);
        assert_eq!(&l[..4], &[0.0, 0.5, 1.0, 0.5]); // linear interpolation at half speed
        assert_eq!(r[2], 0.5); // right gain
        assert!(m.voices.is_empty(), "a one-shot ends");
        m.voices.push(voice(vec![0.25], 1.0, true));
        m.render(&mut l, &mut r);
        assert!(l.iter().all(|&v| v == 0.25) && m.voices.len() == 1, "a loop keeps going");
    }

    /// A voice pack's line turns the other sounds (wind on the docks) down to about a third,
    /// eased in, and back up once it's over; the line itself isn't turned down.
    #[test]
    fn a_voice_line_turns_the_rest_down() {
        let mut m = Mixer { sfx_gain: 1.0, effects: 1.0, speech: 1.0, ..Default::default() };
        m.voices.push(voice(vec![1.0], 1.0, true)); // (the wind)
        let line = Voice { ducks: true, volume: 0.0, ..voice(vec![1.0; 40], 1.0, false) };
        m.voices.push(line);
        let (mut l, mut r) = (vec![0.0; 4], vec![0.0; 4]);
        m.render(&mut l, &mut r);
        assert!((l[0] - (1.0 - DUCK * 0.1)).abs() < 1e-6, "eased in: {}", l[0]);
        for _ in 0..9 {
            m.render(&mut l, &mut r);
        }
        assert!((l[0] - (1.0 - DUCK)).abs() < 1e-6, "about a third: {}", l[0]);
        for _ in 0..11 {
            m.render(&mut l, &mut r); // (the line's 40 samples are over)
        }
        assert!(m.voices.len() == 1 && (l[0] - 1.0).abs() < 1e-6, "back up: {}", l[0]);
    }

    /// Every clip comes out at one loudness, a quiet one raised (at most 4 times).
    #[test]
    fn clips_are_evened_out() {
        let peak = |pcm: &[f32]| pcm.iter().fold(0f32, |m, s| m.max(s.abs()));
        for quiet in [0.29, 0.71] {
            let mut pcm = vec![0.1, -quiet, 0.2];
            even_out(&mut pcm);
            assert!((peak(&pcm) - CLIP_PEAK).abs() < 1e-6, "{quiet} -> {pcm:?}");
        }
        let mut whisper = vec![0.05, -0.1];
        even_out(&mut whisper);
        assert!((peak(&whisper) - 0.4).abs() < 1e-6, "a whisper only raised 4 times");
    }

    /// A remade soundtrack's MP3 plays as it's decoded, in stereo at the output's rate, and
    /// round again at its end; once, it ends. (`U8_TRACK`: an MP3 to try.)
    #[test]
    #[ignore]
    fn a_recording_plays_round() {
        let Ok(path) = std::env::var("U8_TRACK") else { return };
        let mut t = Track::open(Path::new(&path), 48_000, true).unwrap();
        let (mut l, mut r) = (vec![0.0; 48_000], vec![0.0; 48_000]);
        let mut secs = 0;
        while secs < 120 && t.render(1.0, &mut l, &mut r) {
            secs += 1;
        }
        assert_eq!(secs, 120, "round and round");
        assert!(l.iter().chain(&r).any(|v| v.abs() > 0.01), "and heard");
        let mut once = Track::open(Path::new(&path), 48_000, false).unwrap();
        let mut n = 0;
        while n < 1000 && once.render(1.0, &mut l, &mut r) {
            n += 1;
        }
        assert!(n > 5 && n < 120, "once, then over ({n} s)");
    }

    #[test]
    fn background_sounds_are_quieter() {
        // Ryan: fireplaces (playAmbientSFX's loops) were far too loud next to everything else.
        assert_eq!(sfx_level(1, None, false, 0.0), 1.0, "other effects aren't background");
        assert_eq!(sfx_level(1, None, true, 1.0), 0.25);
        assert_eq!(sfx_level(1, Some(0.5), true, 1.0), 0.125, "a script's own volume still applies");
        assert_eq!(sfx_level(1, None, true, 0.5), 0.125, "and the player's background level");
        // The bridge's wind and creaks and the drips, a tenth below that.
        for sfx in [0x73, 0x74, 0xa3] {
            assert!((sfx_level(sfx, None, true, 1.0) - 0.225).abs() < 1e-6);
        }
        assert!(background(0x86, true) && !background(1, false), "loops are");
        // And the dripping (one drip at a time) and the hourglass's tick.
        assert!(background(0xa3, false) && background(0x7a, false));
    }

    /// The Guardian's lines (barked from object 666) are recorded in SOUND/E666.FLX.
    #[test]
    #[ignore]
    fn the_guardian_has_a_voice() {
        let Ok(dir) = std::env::var("U8_DATA") else { return };
        let f = u8data::find_file(Path::new(&dir), &format!("SOUND/E{}.FLX", crate::ui::GUARDIAN)).unwrap();
        let p = sound::phrases(&Flex::parse(std::fs::read(f).unwrap()).unwrap());
        assert!(!match_phrases(&p, "I -really- do appreciate your plight, Avatar. ").is_empty(), "{p:?}");
        assert!(!match_phrases(&p, "he he he he ").is_empty(), "his laugh (GASP's eggs): {p:?}");
    }

    #[test]
    fn barks_split_into_recorded_phrases() {
        let p =
            vec!["Who dares?".to_string(), "Indeed, piteous mortal,".into(), "Indeed,".into(), "I am Hydros.".into()];
        assert_eq!(match_phrases(&p, "Indeed, piteous  mortal, I am Hydros."), vec![1, 3]);
        assert_eq!(match_phrases(&p, "who dares?"), vec![0]);
        assert!(match_phrases(&p, "Who dares? Nobody.").is_empty());
    }
}
