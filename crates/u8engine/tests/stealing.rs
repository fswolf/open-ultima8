//! Taking what isn't the Avatar's, as the original answers it (claude/steal-compare.md): when the
//! player lets go of it, everyone about is told (event 19), and their scripts decide.
mod common;
use common::*;
use u8engine::{DropKind, Place};

/// Slot 1 at 10:00 on `map`, the Avatar at `at`.
fn at(map: u16, at: (i32, i32, i32)) -> Option<Game> {
    let mut g = saved(1)?;
    g.put_avatar(map, (0, 0, 0));
    g.set_minutes(600);
    g.put_avatar(map, at);
    Some(g)
}

fn says(said: &[(u16, String)], who: u16, line: &str) -> bool {
    said.iter().any(|(i, t)| *i == who && t.contains(line))
}

/// Korick's hammer dragged onto the Avatar, whose pack (as slot 1 has it) is full: the drop is
/// refused, but letting go of it in front of him is theft all the same, as in DOS: "Stop!
/// Thief!" and Beren comes. The hammer stays where it was.
#[test]
#[ignore]
fn a_refused_take_is_still_theft() {
    let Some(mut g) = at(39, (12313, 16463, 48)) else { return };
    let hammer = 30506;
    let was = g.world.get(hammer).map(|it| (it.x, it.y, it.z));
    let pack = g.backpack().unwrap();
    assert_eq!(g.move_item(hammer, Place::Into { container: pack, at: (20, 20) }), Err("There's no room for that."));
    assert_eq!(g.world.get(hammer).map(|it| (it.x, it.y, it.z)), was, "left where it was");
    let said = play(&mut g, 8);
    assert!(says(&said, 9, "Stop! Thief!") && says(&said, 32, "What seems to be the problem?"), "{said:?}");
}

/// Things of no weight (Devon's table, beds, doors, thrones) can't be moved at all, so nobody
/// minds: DOS leaves the table where it is and Devon says nothing.
#[test]
#[ignore]
fn tables_cant_be_dragged() {
    let Some(mut g) = at(39, (10367, 8511, 48)) else { return };
    let table = 30098;
    assert_eq!(g.can_pick_up(table), Err("You can't move that."));
    assert_eq!(g.move_item(table, Place::Map((10303, 8511, 48))), Err("You can't move that."));
    assert!(!play(&mut g, 3).iter().any(|(i, _)| *i == 2), "Devon says nothing");
}

/// Beren's things moved about his house four times: three warnings, then the verdict. His script
/// passes the variable of a search that has just run out; the original leaves 0 there (DOS:
/// "guilty of assault"), and so does our VM now (it left the last thing looked at: "theft").
#[test]
#[ignore]
fn berens_fourth_warning_is_assault() {
    let Some(mut g) = at(41, (19199, 6351, 48)) else { return };
    let thing = 31934;
    let mut said = vec![];
    // (Back and forth on his table, or by the Avatar on the floor, wherever Beren, come up to
    // the Avatar, doesn't stand.)
    let spots = [(19119, 6447, 64), (19071, 6399, 64), (19263, 6351, 48), (19263, 6287, 48), (19199, 6287, 48)];
    for k in 0..4 {
        let here = g.world.get(thing).map(|i| (i.x, i.y, i.z));
        let to = spots.into_iter().find(|&s| Some(s) != here && g.drop_kind(thing, Place::Map(s)) == DropKind::Put);
        let to = to.unwrap_or_else(|| panic!("move {k}: nowhere to put it"));
        g.move_item(thing, Place::Map(to)).unwrap_or_else(|e| panic!("move {k}: {e}"));
        said.extend(play(&mut g, 10));
    }
    for line in [
        "I represent the entire Cabal here.",
        "Do you know who I am?",
        "I will kill you if you diturb my things again.",
    ] {
        assert!(says(&said, 32, line), "{line}: {said:?}");
    }
    assert!(says(&said, 32, "Knave, I find you guilty of assault."), "{said:?}");
    assert!(!says(&said, 32, "theft"), "{said:?}");
}

/// The accuser answers Beren "That person is a thief!", as DOS does every time; class 1419 says
/// "This person" only for an accuser whose last action is standing. Korick (his hammer put in
/// the pack) talked last: the talk stays his last action, as the original's saves keep 53.
/// Corinth (a candle brought into his house and taken) was walking his round: the walk stays.
#[test]
#[ignore]
fn the_accuser_says_that_person() {
    let cases = [(39, 9, (12313, 16463, 48), 30506, None), (7, 15, (12709, 21721, 8), 24484, Some((12799, 21631, 32)))];
    for (map, who, stand, thing, bring) in cases {
        let Some(mut g) = at(map, stand) else { return };
        if let Some(p) = bring {
            g.world.move_to_map(&g.data, thing, p);
        }
        make_room(&mut g);
        let pack = g.backpack().unwrap();
        g.move_item(thing, Place::Into { container: pack, at: (20, 20) }).unwrap();
        let said = play(&mut g, 16);
        assert!(says(&said, who, "Stop! Thief!") && says(&said, 32, "What seems to be the problem?"), "{said:?}");
        assert!(says(&said, who, "That person is a thief!") && !says(&said, who, "This person"), "{said:?}");
    }
}

/// Part of a pile: who saw is told as the player lets go, before the count is asked (ScummVM
/// tells them before the slider opens), so taking none is noticed all the same; the take itself
/// doesn't tell them again. Coins put among Beren's things.
#[test]
#[ignore]
fn a_pile_is_noticed_before_the_count() {
    let Some(mut g) = at(41, (19199, 6351, 48)) else { return };
    let coins =
        (1..1024u32).find(|&s| g.data.typeflags.get(s).family == 2 && g.data.typeflags.get(s).weight > 0).unwrap();
    let it = u8data::map::Item { shape: coins, quality: 10, x: 19119, y: 6447, z: 64, ..Default::default() };
    let pile = g.world.add(&g.data, it, true);
    g.let_go(pile);
    assert_eq!(g.split_to(pile, 0, Place::Map((19071, 6399, 64))), Ok(()));
    let said = play(&mut g, 10);
    assert!(says(&said, 32, "I represent the entire Cabal here."), "{said:?}");
    let spot = [(19071, 6399, 64), (19087, 6447, 64), (19119, 6415, 64), (19151, 6447, 64), (19119, 6479, 64)]
        .into_iter()
        .find(|&p| g.world.fits(&g.data, pile, p))
        .expect("room by the pile");
    assert_eq!(g.split_to(pile, 5, Place::Map(spot)), Ok(()));
    let said = play(&mut g, 10);
    assert!(!said.iter().any(|(i, _)| *i == 32), "told once: {said:?}");
}

/// Beren called to a theft on another map (Corinth's, map 7) comes there and is seen: the
/// scripts hide him on his own map before teleporting him (ScummVM keeps everyone in one world,
/// so they can), and show him once he's walked up. He wasn't brought at all, so his questions
/// came from nowhere; then brought without the hiding, the showing hid him for good.
#[test]
#[ignore]
fn beren_comes_to_another_map_and_is_seen() {
    let Some(mut g) = at(7, (12709, 21721, 8)) else { return };
    g.world.move_to_map(&g.data, 24484, (12799, 21631, 32));
    make_room(&mut g);
    let pack = g.backpack().unwrap();
    g.move_item(24484, Place::Into { container: pack, at: (20, 20) }).unwrap();
    let said = play(&mut g, 22);
    assert!(says(&said, 32, "This one?"), "{said:?}");
    let shown = g.world.index(32).is_some_and(|i| g.world.entry(i).shown());
    assert!(shown, "Beren on map 7, in sight: {:?}", g.world.get(32));
}

/// While Beren passes sentence the Avatar is held still (his script's setAvatarInStasis), so the
/// player can't start another talk with him and end it to walk away (the client lets world
/// clicks through only out of stasis, as WORLD.C).
#[test]
#[ignore]
fn beren_holds_the_thief_still_while_he_speaks() {
    let Some(mut g) = at(39, (12313, 16463, 48)) else { return };
    make_room(&mut g);
    let pack = g.backpack().unwrap();
    g.move_item(30506, Place::Into { container: pack, at: (20, 20) }).unwrap();
    let mut held = vec![];
    let said = play_with(&mut g, 20, |g| held.push(g.in_stasis()));
    assert!(says(&said, 32, "What seems to be the problem?"), "{said:?}");
    assert!(held.iter().any(|&h| h), "held still at some point");
}

/// Beren called off his own map (Korick robbed, map 39) stays where he appears for the whole
/// scene (DOS, steal-compare D02): his arriving starts his walk to his post, which the script
/// stops straight after. Brought from another map, his arriving ran a tick late, after the
/// stop, and he walked off as he spoke.
#[test]
#[ignore]
fn beren_called_from_his_map_stays_put() {
    let Some(mut g) = at(39, (12313, 16463, 48)) else { return };
    make_room(&mut g);
    let pack = g.backpack().unwrap();
    g.move_item(30506, Place::Into { container: pack, at: (20, 20) }).unwrap();
    let mut was = None;
    let said = play_with(&mut g, 40, |g| {
        let shown = g.world.index(32).is_some_and(|i| g.world.entry(i).shown());
        if let Some(b) = g.world.get(32).filter(|_| shown && !g.avatar_dead()) {
            let w = *was.get_or_insert((b.x, b.y));
            assert!((b.x - w.0).abs().max((b.y - w.1).abs()) < 16, "Beren walked off from {w:?} to {:?}", (b.x, b.y));
        }
    });
    assert!(was.is_some() && says(&said, 32, "What seems to be the problem?"), "{said:?}");
}
