<p align="center">
  <img src="docs/open-u8-banner.jpg" width="100%" alt="Open Ultima VIII: Pagan: the title in gold over a firelit coast, beside a burning pentagram">
</p>

<p align="center">
  <b>Ultima VIII: Pagan</b>, rebuilt to play on today's computers: Linux, Windows and macOS,<br>
  and handhelds like the Steam Deck and ROG Ally.<br>
  A new engine written in Rust that runs the original game's own data and scripts,<br>
  with modern upscaling, smooth zoom and a lot of small quality-of-life fixes.
</p>

<p align="center">
  <a href="../../releases/latest"><b>Download</b></a> ·
  <a href="#getting-started">Getting started</a> ·
  <a href="#voice-packs">Voice packs</a> ·
  <a href="#orchestral-soundtrack">Orchestral soundtrack</a> ·
  <a href="#steam-deck-and-rog-ally">Steam Deck</a> ·
  <a href="#building-from-source">Build it yourself</a> ·
  <a href="https://youtu.be/ZoKZ4VHBxGg">Watch it play</a> ·
  <a href="https://discord.gg/zCP5wZm5VZ">Discord</a>
</p>

<p align="center">
  <img src="docs/screenshots/tenebrae.png" width="800" alt="The castle in Tenebrae">
</p>

> **No game data is included.** You need your own copy of Ultima VIII (GOG or the original CD).
> Open Ultima8 replaces the game's program, not its world: everything you see and every line
> anyone speaks comes from your copy.

## Why

Pagan is a great game that's awkward to play now: DOSBox, a 320×200 picture stretched to a modern
screen, and a few rough edges the original shipped with. Open Ultima8 runs the game natively and
aims to play **exactly like the original** (same scripts, same rules, same saves) while making
it look and handle as if it were made this decade.

- **One-to-one with the original.** Your saved games load, and new saves use the original's format.
  People keep their schedules, scripts run as written and combat follows the original's rules.
- **On every desktop.** Ultima VIII was only ever released for DOS. Open Ultima8 runs it natively
  on Linux, Windows and macOS (Apple Silicon and Intel), using the data files from your own copy.
- **Sharp at any size.** Several upscalers (crisp pixels, xBRZ, MMPX, xBR, ScaleFX, CRT scanlines) and a
  smooth zoom from 1× to 8×. Windows, speech and menus keep their own size.
- **Smooth movement.** The Avatar glides instead of hopping a pixel at a time; mouse and keyboard
  both work.
- **Handhelds and controllers.** Play on the Steam Deck, the ROG Ally or with any Xbox-style pad:
  the left stick walks (lean further to run), the right stick moves the pointer, and every
  button the mouse and keyboard have is on the pad. Plug it in or out while you play.
- **Readable.** Books and scrolls in a clean book typeface at your screen's full resolution;
  speech placed over whoever's speaking, and hidden when they're on another floor.
- **Voices and music (optional).** Voice packs give the game's people spoken lines, and the
  game can play Dustin Naegel's orchestral re-arrangement of its soundtrack. See
  [Voice packs](#voice-packs) and [Orchestral soundtrack](#orchestral-soundtrack).
- **Enhanced lighting (optional).** Nights get darker and fires, candles, lava and lamps glow,
  flames flickering; off by default, with its strength in Settings → Graphics. See
  [Enhanced lighting](#enhanced-lighting).
- **Quieter.** Fireplaces, wind, drips and other background sounds well below other effects,
  with their own level in the settings; footsteps can be turned off.
- **Lost content, if you want it.** An option (off by default) puts back pieces the original has
  every word and picture for but never links up: the Key of the Necromancer, the walking dead,
  lines for Mordea's death. See [Restored content](#restored-content).
- **Every setting in one place.** F1 opens a settings panel with tabs for video, sound,
  controls and the game, plus a list of every control; keys, mouse, pad or touch work it.
- **Little extras.** Discord status, quick save/load, a health and mana gauge, and a picker
  that asks where your game is.

<table>
  <tr>
    <td colspan="2" align="center"><img src="docs/screenshots/zoom.png" alt="Zoomed out and zoomed in"><br><sub>Zoom from the whole neighbourhood down to the cobblestones</sub></td>
  </tr>
  <tr>
    <td width="50%" align="center"><img src="docs/screenshots/menu.jpg" alt="The main menu book over the paused game"><br><sub>The original's menu, sharp at any size</sub></td>
    <td width="50%" align="center"><img src="docs/screenshots/pentagram.jpg" alt="The pentagram"><br><sub>The original's scenes, run by its own scripts</sub></td>
  </tr>
  <tr>
    <td width="50%" align="center"><img src="docs/screenshots/kith-book.jpg" alt="A book open in Ioria's kith pen"><br><sub>Books you can actually read</sub></td>
    <td width="50%" align="center"><img src="docs/screenshots/paperdoll.jpg" alt="The Avatar's stats, a backpack and two open chests"><br><sub>Upscaled sprites, with stats and containers open at once</sub></td>
  </tr>
</table>

## Getting started

1. **Download** the package for your system from [Releases](../../releases/latest) and unpack it.
2. **Point it at your game.** Any of these works:
   - copy the program into your Ultima 8 folder (the one with `STATIC`, `USECODE` and `SOUND` in it);
   - or put your game files in a folder called `U8` next to the program;
   - or just run it. If it can't find the game it asks you to pick the folder, and remembers it.
3. **Play.** It loads your current game; **Esc** opens the game's menu (new game, the
   diary to load and save, options); **F1** opens the settings.

Keep `U8.EXE` in the game folder: the weapon table is read out of it.

**On Linux**, run `./install-desktop.sh` in the unpacked folder to add Open Ultima8 to your app
menu (`--remove` takes it out again). **On macOS**, put the game folder (or `U8`) next to
`Open Ultima8.app`; the first time, right-click the app and choose Open (it isn't notarized).

**Music** needs a General MIDI SoundFont (`.sf2`, for example GeneralUser GS or FluidR3_GM).
Linux usually has one (Fedora: `sudo dnf install fluid-soundfont-gm`); on Windows and macOS put
the `.sf2` in the game folder or next to the program. `$U8_SOUNDFONT` points at one anywhere.
Without one the game plays without music (or with the
[orchestral soundtrack](#orchestral-soundtrack) only).

**Other languages.** A German, French or Spanish install plays in its own language, and the
languages of the fan-made U8 Multilingual Patch are found too: pick one in Settings → Game →
Language.

### Steam Deck and ROG Ally

**Steam Deck** (or any Linux handheld):

1. In Desktop Mode, unpack the **Linux** package next to your game.
2. In Steam, choose *Add a Non-Steam Game* and pick `u8view`.
3. In Game Mode, give it the **Gamepad** controller layout (Steam Input), so the built-in controls
   show up as an ordinary pad. The touch screen works too.

**ROG Ally** (Windows): use the **Windows** package. The built-in controller is already an Xbox
pad, so there's nothing to set up.

**Back paddles** (Deck L4/L5/R4/R5, Ally M1/M2) aren't used by the game, but Steam Input or
Armoury Crate can map them to any key.

## Controls

The original's controls: the mouse pointer is an arrow out from the Avatar, hold the right
button to walk that way (further out: faster), both buttons to jump, left click to look,
double-click to use, and in combat a double click swings. Keyboard (arrows or WASD, Space to
jump, C for the weapon, I and Z for the backpack and paperdoll), a controller and a touch screen
all work too. **F1 → Keys** lists every control.

**Esc** is the game's menu, **F1** the settings: graphics, sound, controls and game options,
remembered between runs (in `open-ultima8/settings.cfg` under `~/.config`, or `%APPDATA%` on
Windows).

<table>
  <tr>
    <td width="50%" align="center"><img src="docs/screenshots/settings-graphics.png" alt="The settings panel's Graphics tab: upscaler, sizes, brightness, enhanced lighting and its strength"><br><sub>Graphics</sub></td>
    <td width="50%" align="center"><img src="docs/screenshots/settings-sound.png" alt="The settings panel's Sound tab: music, soundtrack, volumes, footsteps, voices and ambient sounds"><br><sub>Sound</sub></td>
  </tr>
  <tr>
    <td width="50%" align="center"><img src="docs/screenshots/settings-controls.png" alt="The settings panel's Controls tab: mouse buttons, controller, pointer speed, deadzone, touch buttons"><br><sub>Controls</sub></td>
    <td width="50%" align="center"><img src="docs/screenshots/settings-game.png" alt="The settings panel's Game tab: dialogue, speech, buildings, camera, climbing, containers, cheats, restored content"><br><sub>Game</sub></td>
  </tr>
</table>

## Saves

Saves use the original's format in the game's own `SAVEGAME` folder, so they load in DOS too,
and the diary is the original's: **Read Diary** loads, **Write Diary** saves, F7 and F8 quick
save and load. The first time a save made by the original is overwritten, a `.bak` copy is kept.
The few things the original's format has no room for go in a small `.ou8` file beside the save.

## Enhanced lighting

Not in the original: turned on in Settings → Graphics (off by default), with a slider for how
strong it is. Nights darken by the game's clock, and street lamps, candles, fires and lava light
what's round them, the flames flickering. It works with every upscaler.

<table>
  <tr>
    <td width="50%" align="center"><img src="docs/screenshots/lighting-street.png" alt="A Tenebrae street at night: the cobbles dark, a street lamp casting pools of light on the grass"><br><sub>A street lamp at night</sub></td>
    <td width="50%" align="center"><img src="docs/screenshots/lighting-house.png" alt="A house at night: candles light the room's floor and walls warmly, the street outside dark"><br><sub>Candlelight indoors</sub></td>
  </tr>
</table>

## Restored content

<p align="center"><img src="docs/screenshots/settings-game.png" width="640" alt="The settings panel's Game tab with Restored content turned on"></p>

Ultima VIII shipped in a hurry, and its data files hold pieces that were written, drawn and
scripted but never connected: lines nobody ever gets to hear, a key that is never handed out,
items with scripts that are never put in the world. **Restored content** connects them.

**Turning it on:** press **F1** (or open the book menu and choose Options), go to the **Game**
tab and set **Restored content** to **on**. It is off by default, and with it off the game plays
exactly as the original. It can be turned on mid-game; pieces for the map you're on appear at once.

### How it was done

- **Nothing new is added.** Every word, picture and script used is already in your game files;
  we only supply the missing link (one of the game's own story flags, or one of its own items
  put somewhere). No dialogue was written.
- **Your saves stay ordinary**, and still load in the original under DOSBox.
- **Turning it off** stops anything new from happening; what already happened in that save stays.

### What was restored

| What | Where, and how it's triggered | What it brings back |
|---|---|---|
| **Key of the Necromancer** | Lies on the altar in the Birthplace of Moriens (the tomb in the Catacombs the Scion's key opens) | A reward for the pilgrimage. It works like the Caretaker's key: put reagents in a bag and use the key on it to make Necromancy spells |
| **Mordea's death** | Noted when Mordea dies | Lines Aramina, Gwillim, Kilandra, Torwin and Vividos have for it. Aramina will trade the key to Mordea's chest for the dagger |
| **The dead walk** | When you pick up the glowing Heart of Earth | The town guard posts raise the original's own ghouls instead of guards, 17 people have lines about the dead in the streets, and some (Tarna, Aramina, Shaana, Jenna, Darion, the city guards) are too frightened to talk. After one game day the dead go back and everyone talks again |
| **The ground shakes** | The first time you're in Tenebrae while the dead walk | The Mountain King's own quake, the one played at Lothian's burial: a short, mild shake with its rumble. Never in the middle of a conversation |
| **Trowel** | On the ground by the Necromancer's tomb door in the cemetery | Dig dirt (a Necromancy reagent) out of the ground |
| ***The Mysteries of Lithos*** | On the Necromancer's bookcase, beside the Grim Book | A whole book that was in the game but nowhere to be found |
| **Hand torch** | On Bentic's desk in the library | Only the torch: its script was meant to light wood into a campfire, but a bug in the original's own script stops it ever working |

The original never clears the "dead walk" flag once set, so the game day limit is ours: without it
those people would never speak again.

## Voice packs

Spoken lines for characters who only ever had text, in English, made with ElevenLabs:
**Devon, Queen Mordea, Salkind, Darion, Bentic, Mythran, Beren, Jenna, Tarna, Rhian, Shaana,
Toran, Vividos, Orlok, Korick, Kilandra, Xavier, Aramina, Stellos, Cyrrus, Torwin, Corinth,
Gwillim, Malchir, Vardion, Bane, Gorgrond, Arcadion, Lothian and the six Ancient Necromancers**,
every line they have.

- **Installing:** download `open-ultima8-voice-pack.zip` from the
  [latest release](../../releases/latest) (or itch.io) and unzip it next to the program (on
  macOS next to the app), so its `voice` folder sits beside it. The pack has its own version
  (shown on itch.io), going up as characters are added.
- **In the game:** a voiced line plays its clip and the text stays up until it ends; other sounds
  dip while someone speaks, two people can speak at once, and clicking the text moves each voice
  on with its own words. Lines that say your name are spoken without it. Settings → Sound →
  **Voices** turns them off.
- **Making one:** each character is one `.voice` file, an ordinary zip: `speaker.txt` (the NPC's
  number and a name, `7 mordea`; `s` and a shape for someone with no number, `s97 toran`; a
  shape and its quality for people who share a shape, `s623q4`; several with commas for one
  person who appears as different things, `s754,s572 lothian`) and an MP3 per line, named by a
  hash of the line. `u8tool voicepack <folder> <out>` builds them from a folder of clips per
  speaker; see [`voice-packs`](voice-packs).

## Orchestral soundtrack

[**Ultima VIII: Pagan - Orchestral Re-Arrangement**](https://dustinnaegel.bandcamp.com/album/ultima-viii-pagan-orchestral-re-arrangement)
by **Dustin Naegel** remakes the game's music for orchestra. The game can play it in place of the
MIDI music.

1. Get the album from [Bandcamp](https://dustinnaegel.bandcamp.com/album/ultima-viii-pagan-orchestral-re-arrangement)
   (MP3) and unzip it into a folder called `music` next to your game folder, next to the program
   (on macOS next to the app) or in the settings folder. Leave the file names as they are.
2. Play. Each area's song is the orchestral one; the few short cues the album has no version of
   (the victory fanfare and a handful of story stings) play from the game as before.
3. Settings → Sound → **Soundtrack** switches between it and the original.

Any other soundtrack works the same way with a `tracks.txt` in the `music` folder, one line per
song: the game's song name (as Settings → Sound → Song shows it) or its number, then the file
(`tenebrae My Tenebrae.mp3`).

## What works

Nearly the whole game: the world and everything in it, the scripts (conversations, quests,
doors, traps, cutscenes), schedules, the inventory, equipment, combat, all four schools of magic,
monsters, jumping and climbing, music, sound and voices, the intro and ending films, the credits.

<details>
<summary><b>The full list</b></summary>

| Stage | |
|---|---|
| Flex archives, palette, shapes, typeflags | ✅ |
| Map loading (FIXED.DAT + GLOB.FLX), isometric depth sort | ✅ |
| Upscaling (Settings → Graphics → Upscaler): off (crisp at any zoom) / smooth / xBRZ or MMPX per sprite (made on the CPU; MMPX keeps the art's own colours and lines) / xBR, ScaleFX and CRT scanlines on the GPU over the whole screen (ScaleFX: three times the size with only the picture's colours, then shown sharp at any zoom). In nearest, xBRZ and MMPX the world is drawn at the zoom, so walking glides by fractions of a game pixel when zoomed in | ✅ |
| Enhanced lighting (Settings → Graphics, ours, off by default): darker nights by the game's clock, soft pools of light round fires, candles, lava and lamps, flames flickering; over every look | ✅ |
| Zoom: mouse wheel or +/-, 1× to 8× in steps that pass every whole size (eases smoothly; about the pointer with a free camera; big screens don't zoom out past 1920×1200 of world); crisp pixels at in-between sizes (sharp bilinear on the GPU); windows, speech and menus keep their own size (Settings → Graphics → Menu and text size) | ✅ |
| Translucent effect pixels (xform palette), editor-only markers hidden | ✅ |
| wgpu viewer (scroll the world) | ✅ |
| NONFIXED items + NPCs from your save (GAMEDAT) | ✅ |
| Scenery animation (fire, waterfalls, the hourglass's script), TYPEFLAG types 1-6 as ScummVM runs them | ✅ |
| ANIM.DAT actor animations; the Avatar moved by his animations as the original does (pace, turning, careful steps and teetering, jumps, leaps, bumps, ledges, falls, their sounds) | ✅ |
| Usecode VM: look, use, doors, signs/books, conversations with choices | ✅ |
| Jumping (ANIM.DAT height arcs); climbing onto ledges 16-72 high from a standing jump (strength and dexterity grow with the height) | ✅ |
| Eggs: teleporters between maps, usecode triggers, NPC/egg "fast area" events; maps keep their state | ✅ |
| Game clock (continues from your save; a game hour is 15 real minutes, as in the DOS game) + NPC schedules | ✅ |
| Saved games: load and save (original format), the diary (J), quick save/load (F7/F8); new game with its opening scene | ✅ |
| Original controls (mouse arrow: step/walk/run/jump), game menu (Esc), a settings panel (F1) remembered between runs | ✅ |
| Game controllers (Steam Deck, ROG Ally, Xbox-style pads): sticks walk and point, buttons as the mouse and keys, menus and replies with the D-pad, plug in or out while playing; pointer speed, dead zone and which stick walks in Settings | ✅ |
| Cutscene camera (scenes hold the view, glide it and centre it on whoever's talking) | ✅ |
| Each map's own music (music objects in the world pick the song) | ✅ |
| NPCs walk where scripts send them, step by step with their walk animation, routing round walls, furniture and people | ✅ |
| Inventory windows: backpack (I), paperdoll with stats (Z), bags and chests (double-click); look/use things inside; the health and mana gauge (the paperdoll's stats button) | ✅ |
| Moving things: drag between bags, out onto the floor or a table, and back; saved. Coins dropped on coins (or a reagent on the same reagent) make one pile, up to 666; dropping part of a pile asks how many with the original's slider (arrows or its buttons, drag the knob, Enter/OK; Esc or right click: never mind) | ✅ |
| The world noticing: pressure plates go down underfoot (the Avatar's, monsters', anyone's in the fast area, or under something put on them) and spring back, lava, water (deep water drowns, as in the original) and webs react to what touches them; things on top of something picked up fall; taking what isn't the Avatar's in sight of people (640 units) and guards shout "Thief!"; once carried, things are the Avatar's; people scripts send to another map are there when you arrive | ✅ |
| Equipping: drag armour or a weapon onto the paperdoll to wear or wield it, off to take it off; weight limit (4 × STR, the patched game's) | ✅ |
| Combat stance: draw the weapon (C, double right-click on the Avatar), red arrows, advance / retreat / turn, swing, kick (harder in magic leggings; a kick that hurts stuns), block (a fifth of STR off a blow and harder to hit, no stagger); the wielded weapon drawn in hand (WPNOVLAY.DAT) | ✅ |
| Hitting, as the original's code has it: swings strike the person (or web, door, breakable...) in reach; damage from U8.EXE's weapon table and STR; defences, Slayer, fire (halves armour), 3% off per point of ARMR (worn armour + weapon bonus), a DEX roll to hit (the stunned always hit), enemies pausing 3 ticks per DEX under 25 between blows; STR and DEX grow with use; people stagger, die and stay down; scripts' hits (traps) hurt too; the Avatar can die (its tombstone, as the original's, then the game menu) | ✅ |
| People fighting back (ScummVM's reading of the original's combat): struck, they turn on the striker; scripts set targets and sides; fighters close in round furniture, turn, swing when in their weapon's reach and pause between swings by DEX; guards, monsters and townsfolk hit, defend and resist by kind (u8monsters numbers); playing dead | ✅ |
| Monster eggs: creatures hatch where the scripts say (into free NPC slots, as the original's saves have them), loiter or fight, and are put away when out of range; the dead leave loot (double-click a body to search it), skeletons rise again | ✅ |
| Seekers blow apart (pieces flung about), changelings wait in ambush as trees and spring out when you come close; the Avatar bleeds from real blows; combat music when fighting (the fanfare when an enemy falls, a lament when the Avatar dies) and the game's songs after; dropping something out of reach throws it (harder with STR, truer with DEX) | ✅ |
| Magic: Necromancy (the Key of the Necromancer makes spells from reagents in a bag), Theurgy's foci, Sorcery's charged foci, Thaumaturgy, spell scrolls, the recall item, all run by the game's own scripts; a tester's save and the original's cheat menu to try them (see Testing saves) | ✅ |
| Hanging from ledges (a jump that falls short catches the edge: towards it pulls up, away lets go); walking or jumping off an edge falls (not steered on the way down); a fall that hurts 6+ knocks the Avatar flat; it falls back, gets up and looks about, dazed | ✅ |
| The films (STATIC/EINTRO.SKF before a new game and from the menu, ENDGAME.SKF when the game is won and from the menu): pictures, fades, music, effects, the Guardian's lines with subtitles; any key or click skips | ✅ |
| Music: MUSIC.FLX XMIDI → MT-32→GM map → SoundFont synth | ✅ |
| Sound effects (SOUND.FLX, Sonarc) placed in the world; ambient loops (fires, wind) | ✅ |
| Things fly and fall (thrown, knocked over, dropped): bouncing off walls and floors, settling on tables; people falling far are hurt; explosions burst, bang and hurt what's near, oil flasks go up together | ✅ |
| Credits and quotes (main menu) scrolling to their music, as the original lays them out; the quit question | ✅ |
| Scripts making people and things (createActor, the ethereal stack), teleporting the Avatar, asking the player to pick a target, the Guardian's voice | ✅ |
| Scripted effects: fades to and from black and white, storm tints and lightning (the palette's colour matrix, applied when presenting), earthquakes, sprite effects; the Avatar heals slowly and food heals; scripts can set the clock | ✅ |
| Spoken lines for Titans and statues (SOUND/E*.FLX) | ✅ |

</details>

<details>
<summary><b>Where it deliberately differs from the original</b></summary>

- Upscaling, zoom, smooth movement and the modern interface options; the settings are our own
  panel (F1) rather than the book's options page.
- The smooth camera (Settings): the view eases up and down with the Avatar's footing instead of
  following every jump and step, and while he walks or runs it moves at the steady pace of his
  stride rather than with each uneven frame of it; zoomed in, both jolt the whole screen. Turn it
  off for the original's camera.
- Books and scrolls in a modern typeface (the page art and paging are the original's). Books
  get a leather cover round the original's open pages, and the page corners turn up where
  there are more pages; the left one turns back, which the original can't.
- Optional enhanced speech text (Settings → Game → Speech font, Speech text size): speech and replies in a
  clean modern typeface, small to huge, in each speaker's colour. Off by default: the
  original's fonts.
- Background sounds (fires, wind, drips, Mythran's sparks) well below other effects, with their
  own level. The original plays them as loud as everything else.
- Voice packs and the orchestral soundtrack, both optional.
- Speech and sound from another floor (the hall under the roof you're on) are hidden.
- The health and mana gauge is drawn twice as big.
- The Spell of Resurrection book shows its own text (some versions of the game show the wrong book).

Everything else aims to match the original; if something plays differently, that's a bug, so
please [report it](../../issues).
</details>

<details>
<summary><b>Testing and cheats</b></summary>

**Settings → Game → Cheats** turns on the cheat panel: **`** opens it, the original's own debugging window:
- **Avatar:** the Hackmover (move and use anything, at any distance), toughness (normal, can't die,
  can't be hurt), strength, dexterity, intelligence, restore, die, and the original developers' own
  menu (create items, cast any spell, set the time, jump ahead in the story).
- **Teleport:** to any NPC by number, to any place (X, Y, Z, map), to a map's teleport egg.
- **People:** set someone on someone, send someone somewhere (both picked with the pointer), make a
  monster, end every fight nearby, see and change anyone's stats (the Avatar's too), dead or alive.
  Named people show their name by their number, and a line under the rows says what each does.
- **Things:** drop every weapon, bombs, every armour; see a thing's stats and change its quality.
- **World:** the hour, any usecode flag by its bit number, footpads and egg bounds drawn on the map,
  play any sound effect or song.

`u8tool U8 kit 9 from=1` writes a tester's save in slot 9 from save 1: the Avatar at its best,
carrying every school's magic and the recall item (which takes you to Tenebrae, the Plateau, the
Catacombs, the Hall of the Mountain King, Argentrock Isle, Carthax Lake or Daemon's Crag).
`at=plateau` (or any of those) starts it there.
</details>

## Discord

Come talk about the project, report bugs or share screenshots on the
[Open Ultima8 Discord](https://discord.gg/zCP5wZm5VZ).

While Discord is running, your profile shows where you are ("In Tenebrae"), what you're doing
(exploring, in combat, talking, reading...), health and mana, and how long you've played. Turn it
off in Settings → Game → Show game in Discord status. It only talks to the Discord app on your own computer.

## Building from source

You need [Rust](https://rustup.rs) (stable). On Linux, also the ALSA headers for sound and
libudev's for controllers (`sudo dnf install alsa-lib-devel systemd-devel` /
`sudo apt install libasound2-dev libudev-dev`). Without them, build with
`--no-default-features` (and `--features audio` or `--features gamepad` for the one you have).

```sh
git clone <this repo> && cd open-ultima8
cargo run --release -p u8view                  # finds your game as described above
cargo run --release -p u8view -- ~/Games/U8    # or give it the game folder
cargo run --release -p u8view -- U8 --save 2   # play saved game 2 (0 = a new game)
```

Without sound: `cargo run --release -p u8view --no-default-features`.

**Packages.** Every push to `main` builds the Linux, Windows and macOS packages on GitHub Actions
(download them from the run's page), and pushing a tag like `v0.2.0` publishes them as a release.
A tag like `voice-pack-0.6.5` (matching `voice-packs/VERSION`) publishes only the voice pack,
onto the latest release and to itch.io, without building the game.
To make them on your own Linux machine:

```sh
./build-dist.sh        # dist/linux and dist/windows (Windows cross-compiled with MinGW)
./build-dist-osx.sh    # dist/macos: a universal Open Ultima8.app (needs zig, cargo-zigbuild, an SDK)
```

Each script says what it's missing.

**Tests.**

```sh
cargo test --workspace                                        # no game data needed
U8_DATA=/path/to/U8 cargo test --workspace -- --include-ignored  # plus tests against your copy
```

<details>
<summary><b>u8tool: inspecting the game's data</b></summary>

`u8tool` reads, exports and tests the game's files from the command line.

```sh
u8tool U8 info                          # what's in your install
u8tool U8 saves                         # saved games
u8tool U8 map 3 c c 640 480 3 map.png   # render part of a map (map 4 all 1 map4.png: the whole map)
u8tool U8 sheet 0 128 3 sheet.png       # shapes as a contact sheet
u8tool U8 anim 1 0 2 walk.png           # the Avatar's walk in 8 directions
u8tool U8 items 3 2400 2500             # what's under a screen point
u8tool U8 eggs 40                       # triggers on a map, and where teleporters lead
u8tool U8 uc list                       # scripted classes and their events
u8tool U8 uc dis 68 use                 # disassemble a door's "use" script
u8tool U8 uc run 40 s 68 use            # run it headless on the nearest door
u8tool U8 uc live 40 600 walk=3         # play headless for 600 ticks
u8tool U8 film intro 20,45 still        # stills of a film, with subtitles
u8tool U8 music tenebrae out.wav 60     # render a song (needs a SoundFont)
u8tool U8 sfx list                      # sound effects (sfx 7 out.wav exports one)
u8tool U8 speech 80 list                # recorded lines (speech 80 0 out.wav)
u8tool voicepack voice-packs/assets/sounds/voice voice-packs   # pack voice clips into .voice files
```
</details>

### Project layout

```
crates/u8data     the game's file formats
crates/u8engine   the game itself: world, rules, the script VM (no pixels, no window)
crates/u8render   pixels: sprites, upscalers, the isometric painter, text
crates/u8view     the game you play (winit + wgpu + cpal)
crates/u8tool     the command-line tool
```

How the pieces fit and where to add things: [ARCHITECTURE.md](ARCHITECTURE.md).

## Credits

- What's known about the game's file formats and engine comes from the **Pentagram** and
  **ScummVM** projects. Thank you!
- **Kitrinx**'s [Ultima 8 decompilation](https://github.com/Kitrinx/Ultima8_Decomp) of the
  original DOS game was our reference for how the original behaves, rule by rule. Our code is
  written from scratch; nothing from it is included.
- **MMPX** is by Morgan McGuire and Mara Gagiu ("MMPX Style-Preserving Pixel Art
  Magnification", 2021; MIT License, copyright 2020 Morgan McGuire & Mara Gagiu). **ScaleFX**
  is by Sp00kyFox (MIT License, copyright 2016 Sp00kyFox). Ours are our own Rust and WGSL
  versions of their algorithms.
- Book text is set in **EB Garamond** by Georg Duffner, and readable speech in **Atkinson
  Hyperlegible** by the Braille Institute (both SIL Open Font License;
  [crates/u8view/assets/OFL.txt](crates/u8view/assets/OFL.txt)).
- The voice packs' voices were made with **ElevenLabs**.
- The orchestral soundtrack is **Dustin Naegel**'s
  ([Bandcamp](https://dustinnaegel.bandcamp.com/album/ultima-viii-pagan-orchestral-re-arrangement));
  it isn't included, get it from him.
- Ultima VIII: Pagan was made by Origin Systems. Ultima is a trademark of Electronic Arts. This
  is an unofficial fan project, not affiliated with or endorsed by Electronic Arts.
- A big thank you to everyone who has tested Open Ultima 8, and above all to our main tester,
  **Rafael Losada**, whose many reports made this project what it is.

## License

[GPL-3.0-or-later](LICENSE).
