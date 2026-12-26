//! Tests on the real games. The ROMs are not distributed: set SMK_ROMS to a folder that holds
//! us.sfc, eu.sfc, dx_us.sfc and dx_eu.sfc. Without it these tests do nothing.
use smk_core::arena::{self, Arena};
use smk_core::coast;
use smk_core::level::{self, Item, Severity};
use smk_core::rom::{Kind, Rom, ips};
use smk_core::theme;

fn roms() -> Vec<(Kind, Vec<u8>)> {
    let Ok(dir) = std::env::var("SMK_ROMS") else {
        eprintln!("SMK_ROMS is not set: test skipped");
        return vec![];
    };
    [(Kind::OriginalUs, "us"), (Kind::OriginalEu, "eu"), (Kind::DeluxeUs, "dx_us"), (Kind::DeluxeEu, "dx_eu")]
        .map(|(k, n)| (k, std::fs::read(format!("{dir}/{n}.sfc")).unwrap()))
        .to_vec()
}

fn apply_ips(old: &[u8], patch: &[u8]) -> Vec<u8> {
    let mut out = old.to_vec();
    let mut p = &patch[5..];
    while &p[..3] != b"EOF" {
        let at = (p[0] as usize) << 16 | (p[1] as usize) << 8 | p[2] as usize;
        let n = (p[3] as usize) << 8 | p[4] as usize;
        assert!(n > 0);
        if out.len() < at + n {
            out.resize(at + n, 0);
        }
        out[at..at + n].copy_from_slice(&p[5..5 + n]);
        p = &p[5 + n..];
    }
    out
}

#[test]
fn every_track_is_readable() {
    for (kind, data) in roms() {
        let rom = Rom::parse(data).unwrap();
        assert_eq!(rom.kind, kind);
        for id in 0..rom.tables.tracks {
            let l = rom.track(id).unwrap();
            let th = theme::load(&rom, l.theme, l.theme).unwrap();
            assert_eq!(rom.is_battle(id), l.route.starts.karts().len() == 2);
            let errors: Vec<_> = level::check(&l, &rom, &th).into_iter().filter(|i| i.severity == Severity::Error).collect();
            assert!(errors.is_empty(), "{kind:?} {id}: {errors:?}");
        }
        let mut ids: Vec<usize> = level::track_list(kind).into_iter().flat_map(|g| g.1).map(|t| t.0).collect();
        ids.sort();
        assert_eq!(ids, (0..rom.tables.tracks).collect::<Vec<_>>(), "{kind:?}: track list");
    }
}

#[test]
fn export_without_change_is_identical() {
    for (kind, data) in roms() {
        let rom = Rom::parse(data.clone()).unwrap();
        let all: Vec<_> = (0..rom.tables.tracks).map(|i| (i, rom.track(i).unwrap())).collect();
        let refs: Vec<_> = all.iter().map(|(i, l)| (*i, l)).collect();
        let out = rom.export(&refs, None, &[]).unwrap();
        let diff: Vec<_> = (0..data.len()).filter(|&i| data[i] != out[i]).collect();
        // Only the checksum may be corrected.
        assert!(out.len() == data.len() && diff.iter().all(|i| (0xffd7..0xffe0).contains(i)), "{kind:?}: {diff:x?}");
        eprintln!("{kind:?}: header bytes changed {diff:x?}");
    }
}

#[test]
fn edited_tracks_survive_a_round_trip() {
    for (kind, data) in roms() {
        let rom = Rom::parse(data.clone()).unwrap();
        let mut edits = Vec::new();
        for id in 0..24 {
            let mut l = rom.track(id).unwrap();
            // Noise: packs badly, must be relocated.
            for i in 0..2000usize {
                l.map[5000 + i] = (i * 7919 % 251) as u8 & 0x3f;
            }
            l.items = vec![Item { code: 2, x: 10, y: id as u8 }];
            edits.push((id, l));
        }
        let refs: Vec<_> = edits.iter().map(|(i, l)| (*i, l)).collect();
        let out = rom.export(&refs, None, &[]).unwrap();
        let again = Rom::parse(out.clone()).unwrap();
        for id in 0..rom.tables.tracks {
            let want = edits.iter().find(|e| e.0 == id).map_or_else(|| rom.track(id).unwrap(), |e| e.1.clone());
            assert!(again.track(id).unwrap() == want, "{kind:?} {id}");
        }
        eprintln!("{kind:?}: {} -> {} bytes", data.len(), out.len());
        assert!(apply_ips(&data, &ips(&data, &out)) == out, "{kind:?}: ips");
        // Going back to the original tracks from the edited ROM
        let old: Vec<_> = (0..24).map(|i| (i, rom.track(i).unwrap())).collect();
        let back = again.export(&old.iter().map(|(i, l)| (*i, l)).collect::<Vec<_>>(), None, &[]).unwrap();
        let back = Rom::parse(back).unwrap();
        assert!((0..24).all(|i| back.track(i).unwrap() == rom.track(i).unwrap()));
    }
}

#[test]
fn arena_round_trip() {
    for (kind, data) in roms() {
        let rom = Rom::parse(data.clone()).unwrap();
        let mut a = Arena::koopa_island();
        if !kind.is_deluxe() {
            assert!(rom.export(&[], Some(&a), &[]).is_err());
            continue;
        }
        assert_eq!(rom.arena().unwrap(), None);
        let th = theme::load(&rom, a.level.theme, a.level.theme).unwrap();
        let issues = arena::check(&a, &a.level.route.starts.karts(), &rom, &th);
        assert!(issues.is_empty(), "{issues:?}");
        let one = Rom::parse(rom.export(&[], Some(&a), &[]).unwrap()).unwrap();
        assert!(one.arena().unwrap().as_ref() == Some(&a));
        // Replace
        a.name = "TEST 2".into();
        a.gates[1].truncate(8);
        a.zones.truncate(5);
        a.level.items.truncate(3);
        a.level.map[70 * 128 + 70] = 0x60;
        let two = Rom::parse(one.export(&[], Some(&a), &[]).unwrap()).unwrap();
        assert!(two.arena().unwrap().as_ref() == Some(&a));
        assert!(two.data == rom.export(&[], Some(&a), &[]).unwrap(), "{kind:?}: replacing differs from installing");
        // Remove
        let none = two.export(&[], None, &[]).unwrap();
        assert!(none == rom.export(&[], None, &[]).unwrap(), "{kind:?}: removal leaves something");
    }
}

#[test]
fn coast_is_natural() {
    for (kind, data) in roms().into_iter().filter(|r| r.0 == Kind::OriginalUs || r.0 == Kind::DeluxeEu) {
        let rom = Rom::parse(data).unwrap();
        let th = theme::load(&rom, theme::BEACH, theme::BEACH).unwrap();
        // An egg-shaped island painted with plain sand
        let mut map = vec![0x07u8; 128 * 128];
        for y in 0..128i32 {
            for x in 0..128i32 {
                let (dx, dy) = ((x - 62) as f32, (y - 66) as f32);
                if dx * dx / 1600.0 + dy * dy / 1100.0 + dx * dy / 6000.0 < 1.0 {
                    map[(y * 128 + x) as usize] = 0x17;
                }
            }
        }
        let t = std::time::Instant::now();
        let c = coast::solve(&rom, &th, &map).unwrap();
        assert!(!c.smoothed && c.failed.is_none());
        let out = c.map;
        eprintln!("{kind:?}: coast in {:?}", t.elapsed());
        let known: std::collections::HashSet<_> = [6, 13]
            .iter()
            .flat_map(|&id| {
                let m = rom.track(id).unwrap().map;
                (0..127 * 128).filter(|i| i % 128 < 127).map(move |i| [m[i], m[i + 1], m[i + 128], m[i + 129]]).collect::<Vec<_>>()
            })
            .collect();
        for i in (0..127 * 128).filter(|i| i % 128 < 127) {
            let p = [out[i], out[i + 1], out[i + 128], out[i + 129]];
            assert!(known.contains(&p) || p == [0x17; 4] || p == [7; 4], "{i}: {p:x?}");
        }
        // Nothing left to do on the result, nor on a map already finished.
        assert_eq!(coast::solve(&rom, &th, &out).unwrap().changed, 0);
        for map in [rom.track(6).unwrap().map, rom.track(13).unwrap().map, Arena::koopa_island().level.map] {
            assert_eq!(coast::solve(&rom, &th, &map).unwrap().changed, 0);
        }
    }
}

/// Shapes that no tile can draw: an answer must come in a reasonable time.
#[test]
fn hard_coasts_end() {
    for (_, data) in roms().into_iter().take(1) {
        let rom = Rom::parse(data).unwrap();
        let th = theme::load(&rom, theme::BEACH, theme::BEACH).unwrap();
        let base = Arena::koopa_island().level.map;
        std::thread::scope(|s| {
            for shape in 0..6 {
                let (rom, th, mut map) = (&rom, &th, base.clone());
                s.spawn(move || {
                    let mut set = |x: usize, y: usize, t| map[y * 128 + x] = t;
                    match shape {
                        0 => (6..24).for_each(|y| set(64, y, 0x17)),
                        1 => (6..40).for_each(|y| (50..78).for_each(|x| set(x, y, 0x17))),
                        2 => (5..45).for_each(|x| set(x, 64, 0x07)),
                        3 => (0..40).for_each(|i| (0..4).for_each(|j| set(4 + i, 4 + i + j, 0x17))),
                        4 => (4..124).for_each(|y| (4..124).for_each(|x| if !(12..116).contains(&x) || !(12..116).contains(&y) { set(x, y, 0x17) })),
                        _ => (0..60).for_each(|i| set(4 + i * 37 % 120, 4 + i * 53 % 14, 0x17)),
                    }
                    let t = std::time::Instant::now();
                    let r = coast::solve(rom, th, &map).unwrap();
                    eprintln!("shape {shape}: {} changed, smoothed {}, failed {:?} in {:?}", r.changed, r.smoothed, r.failed, t.elapsed());
                    assert!(t.elapsed().as_secs() < 30);
                    if let Ok(dir) = std::env::var("SMK_OUT") {
                        let l = smk_core::level::Level { theme: theme::BEACH, background: theme::BEACH, map: r.map, items: vec![], route: Arena::koopa_island().level.route };
                        let rgb = l.draw(rom, th, false).concat();
                        image::save_buffer(format!("{dir}/c{shape}.png"), &rgb, 1024, 1024, image::ColorType::Rgb8).unwrap();
                    }
                });
            }
        });
    }
}

/// "Vanilla Lake 2" must show Vanilla Lake.
#[test]
fn names_match_the_themes() {
    for (kind, data) in roms() {
        let rom = Rom::parse(data).unwrap();
        let wrong: Vec<_> = level::track_list(kind)
            .into_iter()
            .filter(|g| g.0.contains(" Cup"))
            .flat_map(|g| g.1)
            .map(|(id, name)| (theme::name(rom.track(id).unwrap().theme), id, name))
            .filter(|(t, _, name)| !name.starts_with(t))
            .collect();
        assert!(wrong.is_empty(), "{kind:?}: {wrong:?}");
    }
}

#[test]
fn backgrounds() {
    use smk_core::background;
    for (kind, data) in roms() {
        let rom = Rom::parse(data.clone()).unwrap();
        let themes = rom.tables.themes as u8;
        for t in 0..themes {
            assert!(background::Sky::load(&rom, 2 * t).unwrap().count() > 0);
        }
        // All tracks at once, and the arena
        let mut levels: Vec<_> = (0..rom.tables.tracks).map(|i| (i, rom.track(i).unwrap())).collect();
        levels.iter_mut().for_each(|(i, l)| l.background = (l.background + 2 + 2 * (*i % 5) as u8) % (2 * themes));
        let refs: Vec<_> = levels.iter().map(|(i, l)| (*i, l)).collect();
        let mut arena = kind.is_deluxe().then(Arena::koopa_island);
        if let Some(a) = &mut arena {
            a.level.background = 4;
        }
        let one = Rom::parse(rom.export(&refs, arena.as_ref(), &[]).unwrap()).unwrap();
        assert!(levels.iter().all(|(i, l)| one.track(*i).unwrap() == *l), "{kind:?}");
        assert!(one.arena().unwrap() == arena);
        // Kept by an export of something else, and stable
        assert!(one.export(&[], arena.as_ref(), &[]).unwrap() == one.data, "{kind:?}");
        // Back to normal: only the size and the mark of an enlarged ROM remain.
        let old: Vec<_> = (0..rom.tables.tracks).map(|i| (i, rom.track(i).unwrap())).collect();
        let back = one.export(&old.iter().map(|(i, l)| (*i, l)).collect::<Vec<_>>(), None, &[]).unwrap();
        let diff: Vec<_> = (0..data.len()).filter(|&i| data[i] != back[i] && !(0xffd7..0xffe0).contains(&i)).collect();
        assert!(diff.is_empty(), "{kind:?}: {diff:x?}");
        assert!(back[data.len()..].iter().skip(8).all(|&b| b == 0));
    }
}

#[test]
fn landscapes_are_edited() {
    use smk_core::background::{Layer, ROWS, Sky};
    for (kind, data) in roms() {
        let rom = Rom::parse(data).unwrap();
        let themes: Vec<u8> = (0..rom.tables.themes as u8).map(|t| 2 * t).collect();
        // Noise: packs badly, must be moved.
        let mut skies: Vec<_> = themes.iter().map(|&t| (t, Sky::load(&rom, t).unwrap())).collect();
        for (t, s) in &mut skies {
            for (i, (x, y)) in (0..64).flat_map(|x| (0..ROWS).map(move |y| (x, y))).enumerate() {
                let v = (i * 7919 % 251) as u8;
                s.set(Layer::Near, x, y, [v % 16 ^ *t, (v % 4) << 2 | (v & 0x40)]);
                s.set(Layer::Far, x, y, [v % 7, 4]);
            }
        }
        let refs: Vec<_> = skies.iter().map(|(t, s)| (*t, s)).collect();
        let one = Rom::parse(rom.export(&[], None, &refs).unwrap()).unwrap();
        for (t, s) in &skies {
            let n = Sky::load(&one, *t).unwrap();
            assert!(n.tiles == s.tiles, "{kind:?} {t}: tiles");
            assert!(n.palette == s.palette, "{kind:?} {t}: palette");
            assert!(n == *s, "{kind:?} {t}: layout");
        }
        assert!((0..rom.tables.tracks).all(|i| one.track(i).unwrap() == rom.track(i).unwrap()));
        let same: Vec<_> = themes.iter().map(|&t| (t, Sky::load(&rom, t).unwrap())).collect();
        let refs: Vec<_> = same.iter().map(|(t, s)| (*t, s)).collect();
        assert!(rom.export(&[], None, &refs).unwrap() == rom.export(&[], None, &[]).unwrap());
    }
}

/// The areas in the memory of the game are those of the editor.
fn same_areas(core: &smk_core::emulator::Core, route: &smk_core::route::Route, what: &str) {
    for (i, n) in route.cells().into_iter().enumerate() {
        let (x, y) = ((i % 64) as u8, (i / 64) as u8);
        let finish = route.finish.is_some_and(|f| (f.x..f.x + f.w).contains(&x) && (f.y..f.y + f.h).contains(&y));
        // Deluxe reads a finish line for some battle tracks: it has no effect there.
        let found = core.peek(0x1_5000 + i) & if route.finish.is_some() { 0xff } else { 0x7f };
        assert_eq!(found, n & 0x7f | (finish as u8) << 7, "{what}: cell {x}, {y}");
    }
}

/// Also needs an emulator core: SMK_CORE, or one of the usual folders.
static ONE_GAME: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn every_track_can_be_tested(wanted: Kind) {
    use smk_core::emulator::{self, Core};
    use smk_core::test_drive::{Place, cross_menus, launch, prepare};
    let _turn = ONE_GAME.lock().unwrap_or_else(|e| e.into_inner());
    let Some(library) = emulator::find() else {
        eprintln!("no emulator core: test skipped");
        return;
    };
    let go = &|| true;
    for (kind, data) in roms().into_iter().filter(|r| r.0 == wanted) {
        let rom = Rom::parse(data).unwrap();
        let (battles, races): (Vec<_>, Vec<_>) = level::track_list(kind).into_iter().partition(|g| g.0.starts_with("Battle"));
        let numbers = |groups: Vec<(String, Vec<(usize, String)>)>| groups.into_iter().flat_map(|g| g.1).map(|t| t.0);
        let races: Vec<_> = numbers(races).map(Place::Race).collect();
        let mut battles: Vec<_> = numbers(battles).map(Place::Battle).collect();
        let starts = |n: usize| rom.track(n).unwrap().route.starts;
        let mut edited = rom.data.clone();
        if kind.is_deluxe() {
            battles.push(Place::Arena);
            edited = rom.export(&[], Some(&Arena::koopa_island()), &[]).unwrap();
        }
        // The computer karts, on some races. The game must start again for each one.
        let prix = races.iter().skip(1).step_by(9).map(|p| if let Place::Race(n) = p { Place::GrandPrix(*n) } else { *p }).map(|p| vec![p]);
        for places in [races.clone(), battles].into_iter().chain(prix) {
            let mut data = edited.clone();
            prepare(&mut data, kind, places[0]);
            let mut core = Core::start(&library, data).unwrap();
            cross_menus(&mut core, kind, places[0], go).unwrap();
            let menu = core.save().unwrap();
            for place in places {
                assert!(core.restore(&menu));
                launch(&mut core, place, go).unwrap_or_else(|e| panic!("{kind:?} {place:?}: {e}"));
                let theme = match place {
                    Place::Race(n) | Place::GrandPrix(n) | Place::Battle(n) => rom.track(n).unwrap().theme,
                    Place::Arena => theme::BEACH,
                };
                assert_eq!(core.peek(0x126), theme, "{kind:?} {place:?}");
                core.run([0, 0], true);
                assert_eq!(core.frame().width, 256);
                // The karts really are where the editor shows them.
                let word = |a: usize| core.peek(a) as i32 | (core.peek(a + 1) as i32) << 8;
                let kart = |n: usize| (word(0x1018 + 0x100 * n), word(0x101c + 0x100 * n));
                let (wanted, found) = match place {
                    // Alone, the kart starts ahead of the first place, between the two columns.
                    Place::Race(n) => {
                        (vec![starts(n).alone().unwrap()], vec![kart(0)])
                    }
                    Place::GrandPrix(n) => {
                        let mut karts: Vec<_> = (0..8).map(kart).collect();
                        karts.sort_by_key(|k| k.1);
                        (starts(n).karts(), karts)
                    }
                    Place::Battle(n) => (starts(n).karts(), vec![kart(0), kart(1)]),
                    Place::Arena => (arena::STARTS.map(|s| (8 * s.0, 8 * s.1)).to_vec(), vec![kart(0), kart(1)]),
                };
                assert_eq!(found, wanted, "{kind:?} {place:?}");
                if let Place::Race(n) | Place::GrandPrix(n) | Place::Battle(n) = place {
                    same_areas(&core, &rom.track(n).unwrap().route, &format!("{kind:?} {place:?}"));
                }
            }
        }
    }
}
#[test]
fn drive_original_us() {
    every_track_can_be_tested(Kind::OriginalUs);
}
#[test]
fn drive_original_eu() {
    every_track_can_be_tested(Kind::OriginalEu);
}
#[test]
fn drive_deluxe_us() {
    every_track_can_be_tested(Kind::DeluxeUs);
}
#[test]
fn drive_deluxe_eu() {
    every_track_can_be_tested(Kind::DeluxeEu);
}

/// Every track gets another path, start and finish line; then everything goes back.
#[test]
fn routes() {
    use smk_core::route::{Shape, Starts};
    for (kind, data) in roms() {
        let rom = Rom::parse(data.clone()).unwrap();
        let mut warnings = 0;
        for id in 0..rom.tables.tracks {
            let l = rom.track(id).unwrap();
            let th = theme::load(&rom, l.theme, l.theme).unwrap();
            for i in smk_core::route::check(&l, &th) {
                eprintln!("{kind:?} {id}: {i:?}");
                warnings += 1;
            }
        }
        assert_eq!(warnings, 0, "the original tracks are right");
        let mut levels: Vec<_> = (0..rom.tables.tracks).map(|i| (i, rom.track(i).unwrap())).collect();
        for (id, l) in &mut levels {
            let r = &mut l.route;
            for (i, a) in r.areas.iter_mut().enumerate() {
                a.target.0 ^= 1;
                a.speed = (i % 4) as u8;
                if i % 7 == *id % 7 {
                    a.shape = Shape::ALL[i % 5].0;
                    a.w = a.w.min(a.h);
                    a.h = a.w;
                }
            }
            match &mut r.starts {
                Starts::Race { x, y, side } => (*x, *y, *side) = (*x + 3, *y + 8, -*side),
                Starts::Battle(p) => (p[0].0, p[1].1) = (p[0].0 + *id as i16, p[1].1 - 5),
            }
            if let Some(f) = &mut r.finish {
                (f.line, f.w, f.x) = (f.line - 8, f.w - 1, f.x + 1);
            }
        }
        let refs: Vec<_> = levels.iter().map(|(i, l)| (*i, l)).collect();
        let arena = kind.is_deluxe().then(Arena::koopa_island);
        let one = Rom::parse(rom.export(&refs, arena.as_ref(), &[]).unwrap()).unwrap();
        for (i, l) in &levels {
            assert!(one.track(*i).unwrap() == *l, "{kind:?} {i}");
        }
        assert!(one.arena().unwrap() == arena);
        // Kept, with the same bytes, by an export of something else
        assert!(one.export(&[], arena.as_ref(), &[]).unwrap() == one.data, "{kind:?}");
        // One track only goes back, then all
        let old: Vec<_> = (0..rom.tables.tracks).map(|i| (i, rom.track(i).unwrap())).collect();
        let refs: Vec<_> = old.iter().map(|(i, l)| (*i, l)).collect();
        let two = Rom::parse(one.export(&refs[22..23], None, &[]).unwrap()).unwrap();
        assert!((0..rom.tables.tracks).all(|i| two.track(i).unwrap() == if i == 22 { old[i].1.clone() } else { levels[i].1.clone() }));
        let back = two.export(&refs, None, &[]).unwrap();
        let diff: Vec<_> = (0..data.len()).filter(|&i| data[i] != back[i] && !(0xffd7..0xffe0).contains(&i)).collect();
        assert!(diff.is_empty(), "{kind:?}: {diff:x?}");
        assert!(back[data.len()..].iter().skip(8).all(|&b| b == 0), "{kind:?}: something left at the end");
    }
}

/// Edited starts and path, in the game: the computer karts follow them and their laps are counted.
fn edited_routes_are_followed(wanted: Kind) {
    use smk_core::emulator::{self, Core};
    use smk_core::route::{NOWHERE, Shape, Starts};
    use smk_core::test_drive::{Place, cross_menus, launch, prepare};
    let _turn = ONE_GAME.lock().unwrap_or_else(|e| e.into_inner());
    let Some(library) = emulator::find() else { return };
    let go = &|| true;
    for (kind, data) in roms().into_iter().filter(|r| r.0 == wanted) {
        let rom = Rom::parse(data).unwrap();
        // Mario Circuit 1, a Deluxe track, and the battle tracks that share their starts
        let races = if kind.is_deluxe() { vec![7, 31] } else { vec![7] };
        let mut levels: Vec<_> = races.iter().chain(&[21, 22, 23]).map(|&n| (n, rom.track(n).unwrap())).collect();
        for (n, l) in &mut levels {
            let r = &mut l.route;
            match &mut r.starts {
                Starts::Race { x, y, side } => (*x, *y, *side) = (*x - 16, *y + 40, *side / 2),
                Starts::Battle(p) => p[0].0 += 8 * *n as i16 - 100,
            }
            if let Some(f) = &mut r.finish {
                f.line += 16;
            }
            // Same path cut differently: each large rectangle in two, everything slow
            let mut areas = vec![];
            for a in &r.areas {
                let mut a = *a;
                if r.finish.is_some() {
                    a.speed = 0;
                    if a.shape == Shape::Rectangle && areas.len() > 1 && a.w == a.h && a.w >= 2 {
                        a.shape = Shape::TopLeft;
                        areas.push(a);
                        a.shape = Shape::BottomRight;
                    }
                }
                areas.push(a);
            }
            r.areas = areas;
        }
        let refs: Vec<_> = levels.iter().map(|(i, l)| (*i, l)).collect();
        let arena = kind.is_deluxe().then(Arena::koopa_island);
        let edited = rom.export(&refs, arena.as_ref(), &[]).unwrap();
        if let Ok(d) = std::env::var("SMK_OUT") { std::fs::write(format!("{d}/{kind:?}.sfc"), &edited).unwrap(); }
        // Tracks that were not edited too
        let others = [0, 20].map(|n| (n, rom.track(n).unwrap()));
        let (battles, races): (Vec<_>, Vec<_>) = levels.iter().chain(&others).partition(|l| rom.is_battle(l.0));
        for tracks in races.into_iter().map(|r| vec![r]).chain([battles]) {
            let battle = tracks.len() > 1;
            let place = |n: usize| if battle { Place::Battle(n) } else { Place::GrandPrix(n) };
            let mut data = edited.clone();
            prepare(&mut data, kind, place(tracks[0].0));
            let mut core = Core::start(&library, data).unwrap();
            cross_menus(&mut core, kind, place(tracks[0].0), go).unwrap();
            let menu = core.save().unwrap();
            for (n, l) in tracks {
                let what = format!("{kind:?} {n}");
                assert!(core.restore(&menu));
                launch(&mut core, place(*n), go).unwrap_or_else(|e| panic!("{what}: {e} state {:x} track {}", core.peek(0x36), core.peek(0x124)));
                let word = |core: &Core, a: usize| core.peek(a) as i32 | (core.peek(a + 1) as i32) << 8;
                let karts = if battle { 2 } else { 8 };
                let mut found: Vec<_> = (0..karts).map(|k| (word(&core, 0x1018 + 0x100 * k), word(&core, 0x101c + 0x100 * k))).collect();
                if !battle {
                    found.sort_by_key(|k| k.1);
                }
                assert_eq!(found, l.route.starts.karts(), "{what}");
                same_areas(&core, &l.route, &what);
                if battle {
                    continue;
                }
                // Areas crossed by the seven computer karts
                let cells = l.route.cells();
                let (mut last, mut laps, mut fastest, mut distance) = ([0usize; 8], [0; 8], [0; 8], [0.0f32; 8]);
                let mut before = [(0, 0); 8];
                for f in 0..4000 {
                    core.run([0, 0], false);
                    for k in 1..8 {
                        let at = (word(&core, 0x1018 + 0x100 * k), word(&core, 0x101c + 0x100 * k));
                        let (dx, dy) = (at.0 - before[k].0, at.1 - before[k].1);
                        let step = ((dx * dx + dy * dy) as f32).sqrt();
                        before[k] = at;
                        if f > 300 && step < 12.0 {
                            distance[k] += step;
                            fastest[k] = fastest[k].max(word(&core, 0x10ea + 0x100 * k));
                        }
                        let i = (at.1 / 16 * 64 + at.0 / 16) as usize;
                        let Some(&c) = cells.get(i).filter(|c| **c != NOWHERE) else { continue };
                        let (c, count) = (c as usize, l.route.areas.len());
                        laps[k] += (last[k] > count * 3 / 4 && c < count / 4) as i32;
                        last[k] = c;
                    }
                }
                core.take_sound();
                eprintln!("{what}: laps {:?}, speed {:?}, distance {:?}", &laps[1..], &fastest[1..], &distance[1..]);
                assert!(laps[1..].iter().all(|&n| n >= 2), "{what}: {laps:?}");
            }
        }
    }
}
#[test]
fn follow_original_us() {
    edited_routes_are_followed(Kind::OriginalUs);
}
#[test]
fn follow_original_eu() {
    edited_routes_are_followed(Kind::OriginalEu);
}
#[test]
fn follow_deluxe_us() {
    edited_routes_are_followed(Kind::DeluxeUs);
}
#[test]
fn follow_deluxe_eu() {
    edited_routes_are_followed(Kind::DeluxeEu);
}

#[test]
fn elements_of_every_theme() {
    use smk_core::elements::{self, Effect};
    for (kind, data) in roms() {
        let rom = Rom::parse(data).unwrap();
        for t in (0..rom.tables.themes as u8).map(|t| 2 * t) {
            let time = std::time::Instant::now();
            let kit = elements::load(&rom, t).unwrap();
            let time = time.elapsed();
            let n = Effect::ALL.map(|e| (e.0, kit.elements.iter().filter(|k| k.effect == e.0).count())).into_iter().filter(|n| n.1 > 0).collect::<Vec<_>>();
            eprintln!("elements {kind:?} {t}: plain {:x?} {n:?} in {time:?}", kit.plain);
            assert!(kit.elements.iter().any(|e| e.effect == Effect::Skid));
            let th = theme::load(&rom, t, t).unwrap();
            if let Ok(dir) = std::env::var("SMK_OUT") {
                // All of them on one picture
                let mut map = vec![kit.plain.first().copied().unwrap_or(0); 128 * 128];
                let (mut x, mut y, mut row) = (1, 1, 0);
                for e in &kit.elements {
                    if x + e.w + 2 > 128 {
                        (x, y, row) = (1, y + row + 1, 0);
                    }
                    if y + e.h + 2 > 128 { break }
                    for j in 0..e.h + 2 {
                        for i in 0..e.w + 2 {
                            let inside = (1..=e.w).contains(&i) && (1..=e.h).contains(&j);
                            let c = if inside { e.cells[(j - 1) * e.w + i - 1] } else { None };
                            if let Some(t) = c.or(e.ground) { map[(y + j) * 128 + x + i] = t; }
                        }
                    }
                    x += e.w + 3;
                    row = row.max(e.h + 2);
                }
                let l = smk_core::level::Level { theme: t, background: t, map, items: vec![], route: Arena::koopa_island().level.route };
                image::save_buffer(format!("{dir}/kit_{kind:?}_{t}.png"), &l.draw(&rom, &th, false).concat(), 1024, 1024, image::ColorType::Rgb8).unwrap();
            }
        }
    }
}

/// Each element is put ahead of a kart that drives straight on: what happens must be what the editor says.
fn elements_do_what_they_say(wanted: Kind, half: u8) {
    use smk_core::elements::{self, Effect};
    use smk_core::emulator::{self, Core, pad};
    use smk_core::test_drive::{Place, cross_menus, launch};
    let _turn = ONE_GAME.lock().unwrap_or_else(|e| e.into_inner());
    let Some(library) = emulator::find() else { return };
    let go = &|| true;
    for (kind, data) in roms().into_iter().filter(|r| r.0 == wanted) {
        let rom = Rom::parse(data).unwrap();
        let mut core = Core::start(&library, rom.data.clone()).unwrap();
        cross_menus(&mut core, kind, Place::Race(7), go).unwrap();
        let menu = core.save().unwrap();
        let (mut tried, mut wrong) = (0, vec![]);
        for t in (0..rom.tables.themes as u8).map(|t| 2 * t).filter(|t| t / 2 % 2 == half) {
            let races = (0..rom.tables.tracks).filter(|&n| !rom.is_battle(n));
            let Some(n) = races.map(|n| (n, rom.track(n).unwrap())).find(|l| l.1.theme == t).map(|l| l.0) else { continue };
            let kit = elements::load(&rom, t).unwrap();
            let level = rom.track(n).unwrap();
            let th = theme::load(&rom, t, t).unwrap();
            assert!(core.restore(&menu));
            launch(&mut core, Place::Race(n), go).unwrap();
            // Until the kart may go
            for _ in 0..420 { core.run([0, 0], false); }
            assert!(level.map.iter().zip(0..).filter(|(m, i)| core.peek(0x1_0000 + i) == **m).count() > 15000, "map in memory");
            let road = (0..=255u8).find(|&g| kit.plain.contains(&g) && theme::is_road(th.surface[g as usize])).or((0..=255u8).find(|&g| th.used[g as usize] && theme::is_road(th.surface[g as usize]))).unwrap();
            // In the middle of the map, a clear way to the top
            let x = 64;
            let start = core.save().unwrap();
            let mut run = |e: Option<&elements::Element>, ground: u8| {
                assert!(core.restore(&start));
                // Slow grounds: a shorter way
                let y = if theme::is_road(th.surface[ground as usize]) { 122 } else { 98 };
                for (at, v) in [(0x1018, 8 * x), (0x101c, 8 * y)] {
                    core.poke(at, v as u8);
                    core.poke(at + 1, (v >> 8) as u8);
                }
                for i in 0..128 * 128 {
                    core.poke(0x1_0000 + i, ground);
                }
                if let Some(e) = e {
                    let (left, bottom) = (x - e.w / 2, 80);
                    for (k, c) in e.cells.iter().enumerate() {
                        if let Some(c) = c {
                            core.poke(0x1_0000 + (bottom + 1 - e.h + k / e.w) * 128 + left + k % e.w, *c);
                        }
                    }
                }
                let mut out = vec![];
                for _ in 0..290 {
                    core.run([pad::B, 0], false);
                    out.push((0..256).map(|i| core.peek(0x1000 + i)).collect::<Vec<u8>>());
                }
                core.take_sound();
                out
            };
            let mut alone: Vec<(u8, Vec<Vec<u8>>)> = vec![];
            for (effect, ..) in Effect::ALL {
                // The kart is 2 tiles wide: it must really drive on it, from a ground where it can drive.
                let of = |t: u8| Effect::of(th.surface[t as usize]);
                // A small hole is crossed without falling.
                let least = if effect == Effect::Fall { 8 } else { 1 };
                let hit = |e: &&elements::Element| {
                    let middle = e.cells.iter().enumerate().filter(|(i, _)| i % e.w == e.w / 2 || i % e.w + 1 == e.w / 2);
                    e.effect == effect && (effect == Effect::Decoration || middle.filter_map(|c| *c.1).filter(|&t| of(t) == effect).count() >= least) && e.ground.is_none_or(|g| of(g) != Effect::Fall)
                };
                for e in kit.elements.iter().filter(hit).take(if kind.is_deluxe() { 4 } else { 12 }) {
                    let g = e.ground.unwrap_or(road);
                    if !alone.iter().any(|a| a.0 == g) {
                        alone.push((g, run(None, g)));
                    }
                    let without = &alone.iter().find(|a| a.0 == g).unwrap().1;
                    let with = run(Some(e), g);
                    let word = |k: &Vec<u8>, a: usize| i16::from_le_bytes([k[a], k[a + 1]]) as i32;
                    let speed = || with.iter().zip(without).map(|(a, b)| word(a, 0xea) - word(b, 0xea));
                    let (less, more) = (speed().min().unwrap(), speed().max().unwrap());
                    let height = with.iter().map(|a| word(a, 0x20)).max().unwrap();
                    // 0: on the ground, 2: in the air, 4 to 8: void, lava, water
                    let state = |n: std::ops::RangeInclusive<u8>| with.iter().any(|a| n.contains(&a[0xa0]));
                    let right = match effect {
                        Effect::Skid => less < -300 && !state(2..=12),
                        Effect::Boost => more > 500,
                        Effect::Jump => height >= 5 && state(2..=2),
                        Effect::Bump => state(2..=2) && !state(4..=8),
                        Effect::Fall => state(4..=8),
                        Effect::Water | Effect::Slow => less < -20 && !state(4..=8),
                        Effect::Wall => less < -100 && !state(4..=8),
                        Effect::Prize => less > -20 && !state(2..=12),
                        Effect::Decoration => less > -30 && !state(4..=8),
                    };
                    tried += 1;
                    if !right {
                        let mut s: Vec<_> = e.cells.iter().flatten().map(|&c| th.surface[c as usize]).collect();
                        s.sort();
                        s.dedup();
                        wrong.push(format!("theme {t} {effect:?} {}x{} {s:x?} on {:x}: speed {less}..{more} height {height}", e.w, e.h, th.surface[g as usize]));
                    }
                }
            }
        }
        eprintln!("fx {kind:?}: {tried} elements tried, {} wrong", wrong.len());
        assert!(wrong.is_empty(), "{}", wrong.join("\nfx "));
    }
}
#[test]
fn effects_original_us_0() {
    elements_do_what_they_say(Kind::OriginalUs, 0);
}
#[test]
fn effects_original_us_1() {
    elements_do_what_they_say(Kind::OriginalUs, 1);
}
#[test]
fn effects_original_eu_0() {
    elements_do_what_they_say(Kind::OriginalEu, 0);
}
#[test]
fn effects_original_eu_1() {
    elements_do_what_they_say(Kind::OriginalEu, 1);
}
#[test]
fn effects_deluxe_us_0() {
    elements_do_what_they_say(Kind::DeluxeUs, 0);
}
#[test]
fn effects_deluxe_us_1() {
    elements_do_what_they_say(Kind::DeluxeUs, 1);
}
#[test]
fn effects_deluxe_eu_0() {
    elements_do_what_they_say(Kind::DeluxeEu, 0);
}
#[test]
fn effects_deluxe_eu_1() {
    elements_do_what_they_say(Kind::DeluxeEu, 1);
}

/// From the click to the game: objects laid by the editor, a new start, the exported ROM.
#[test]
fn laid_objects_work_in_the_exported_game() {
    use smk_core::doc::{Doc, Symmetry};
    use smk_core::elements::{self, Effect};
    use smk_core::emulator::{self, Core, pad};
    use smk_core::route::Starts;
    use smk_core::test_drive::{Place, go_to, prepare};
    let _turn = ONE_GAME.lock().unwrap_or_else(|e| e.into_inner());
    let Some(library) = emulator::find() else { return };
    for (kind, data) in roms() {
        let rom = Rom::parse(data).unwrap();
        let drive = |effect: Option<Effect>| {
            let mut doc = Doc::track(rom.track(7).unwrap());
            let kit = elements::load(&rom, doc.now.level.theme).unwrap();
            doc.edit(|a| {
                a.level.items.clear();
                a.level.route.starts = Starts::Race { x: 920, y: 736, side: 32 };
            });
            if let Some(e) = effect {
                let e = kit.elements.iter().find(|k| k.effect == e).unwrap();
                let (x, y) = e.corner(116, 48);
                doc.add_element(e, x, y, Symmetry::None);
                // As an item: only in Grand Prix
                let mut edited = rom.export(&[(7, &doc.now.level)], None, &[]).unwrap();
                let place = Place::GrandPrix(7);
                prepare(&mut edited, kind, place);
                let mut core = Core::start(&library, edited).unwrap();
                go_to(&mut core, kind, place, &|| true).unwrap();
                assert_eq!(e.cells[0], Some(core.peek(0x1_0000 + (y * 128 + x) as usize)), "{kind:?}");
                // Drawn in the map: everywhere
                doc.undo();
                doc.add_element(&e.drawn(), x, y, Symmetry::None);
                assert!(doc.now.level.items.is_empty());
            }
            let edited = rom.export(&[(7, &doc.now.level)], None, &[]).unwrap();
            let mut core = Core::start(&library, edited).unwrap();
            go_to(&mut core, kind, Place::Race(7), &|| true).unwrap();
            let word = |core: &Core, a: usize| i16::from_le_bytes([core.peek(a), core.peek(a + 1)]) as i32;
            assert_eq!((word(&core, 0x1018), word(&core, 0x101c)), doc.now.level.route.starts.alone().unwrap());
            for _ in 0..420 {
                core.run([0, 0], false);
            }
            let mut out = vec![];
            for _ in 0..260 {
                core.run([pad::B, 0], false);
                out.push((word(&core, 0x1018), word(&core, 0x101c), word(&core, 0x10ea)));
            }
            core.take_sound();
            out
        };
        let (free, oil, zipper) = (drive(None), drive(Some(Effect::Skid)), drive(Some(Effect::Boost)));
        // Frame by frame: up to the object, the drives are the same
        let gap = |a: &[(i32, i32, i32)]| a.iter().zip(&free).map(|(a, b)| a.2 - b.2).collect::<Vec<_>>();
        let (less, more) = (*gap(&oil).iter().min().unwrap(), *gap(&zipper).iter().max().unwrap());
        eprintln!("laid {kind:?}: oil {less}, zipper {more}");
        assert!(less < -200 && more > 400, "{kind:?}: oil {less}, zipper {more}");
    }
}
