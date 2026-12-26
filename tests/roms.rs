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
                    Place::Added { .. } | Place::AddedArena { .. } => unreachable!(),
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
                    Place::Added { .. } | Place::AddedArena { .. } => unreachable!(),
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

/// Tracks added to the game: themes, places in the menu and data that differ from their base.
fn added_tracks(rom: &Rom, bases: &[usize]) -> Vec<smk_core::extra::Extra> {
    use smk_core::route::Starts;
    let one = |(i, &base): (usize, &usize)| {
        let mut level = rom.track(base).unwrap();
        level.items = level.items[..level.items.len().min(5)].to_vec();
        level.map[5 + i] ^= 1;
        level.background = 2 * i as u8;
        if let Starts::Race { x, y, .. } = &mut level.route.starts {
            *y += 8;
            *x += if i % 2 == 0 { 4 } else { -4 };
        }
        level.route.finish.as_mut().unwrap().line += 8;
        level.route.areas.iter_mut().for_each(|a| a.speed = 1);
        smk_core::extra::Extra { name: format!("NEW TRACK {i}"), slot: 3 * i + 1, base, obstacles: i % 2 == 0, level, gates: Default::default() }
    };
    bases.iter().enumerate().map(one).collect()
}

/// Race tracks of the game, one per theme
fn one_per_theme(rom: &Rom) -> Vec<usize> {
    let mut seen = vec![];
    (0..rom.tables.tracks).filter(|&i| !rom.is_battle(i)).filter(|&i| { let t = rom.track(i).unwrap().theme; !seen.contains(&t) && { seen.push(t); true } }).collect()
}

fn contents<'a>(extras: &'a [smk_core::extra::Extra], arena: Option<&'a Arena>, landscapes: &'a [smk_core::background::Sky]) -> smk_core::rom::Contents<'a> {
    smk_core::rom::Contents { tracks: &[], arena, skies: &[], extras, moved: &[], landscapes }
}

#[test]
fn added_tracks_round_trip() {
    use smk_core::background::{self, Layer, Sky};
    for (kind, data) in roms() {
        let rom = Rom::parse(data.clone()).unwrap();
        let bases = one_per_theme(&rom);
        assert_eq!(bases.len(), rom.tables.themes, "{kind:?}");
        let bases = &bases[..bases.len().min(7)];
        let mut extras = added_tracks(&rom, bases);
        let mut sky = Sky::load(&rom, 6).unwrap();
        sky.set(Layer::Near, 3, 1, [2, 4]);
        sky.tiles.resize(16 * background::TILES_MAX, 0);
        (0..256).filter(|c| *c != 0 && !(64..128).contains(c)).for_each(|c| sky.palette[c] = 0);
        sky.palette[65] = 0x1234;
        let mut other = sky.clone();
        other.palette[0] = 0x7fff;
        extras[2].level.background = background::custom(1);
        let landscapes = [sky, other];
        let arena = kind.is_deluxe().then(Arena::koopa_island);
        let mut edited = rom.track(9).unwrap();
        edited.background = background::custom(0);
        edited.route.areas[0].speed ^= 1;
        let tracks = [(9, &edited)];
        let new = rom.build(smk_core::rom::Contents { tracks: &tracks, ..contents(&extras, arena.as_ref(), &landscapes) }).unwrap();
        let one = Rom::parse(new.clone()).unwrap();
        assert!(one.extras == extras, "{kind:?}");
        assert!(one.landscapes == landscapes);
        assert!(one.arena().unwrap() == arena);
        assert!(one.track(9).unwrap() == edited);
        assert!((0..rom.tables.tracks).filter(|&i| i != 9).all(|i| one.track(i).unwrap() == rom.track(i).unwrap()));
        assert!(one.track(rom.tables.tracks + 1).unwrap() == extras[1].level);
        assert!(one.export(&[], arena.as_ref(), &[]).unwrap() == new, "{kind:?}: not stable");
        // An added track edited like the others
        let mut l = extras[1].level.clone();
        l.map[700] ^= 1;
        let two = Rom::parse(one.export(&[(rom.tables.tracks + 1, &l)], arena.as_ref(), &[]).unwrap()).unwrap();
        assert!(two.extras[1].level == l && two.extras[0] == extras[0]);
        // Back to the original
        let old = rom.track(9).unwrap();
        let back = one.build(smk_core::rom::Contents { tracks: &[(9, &old)], ..contents(&[], None, &[]) }).unwrap();
        let diff: Vec<_> = (0..data.len()).filter(|&i| data[i] != back[i] && !(0xffd7..0xffe0).contains(&i)).collect();
        assert!(diff.is_empty(), "{kind:?}: {diff:x?}");
        assert!(back[data.len()..].iter().skip(8).all(|&b| b == 0));
        // As many as the menu holds
        let full: Vec<_> = (0..smk_core::extra::places(kind)).map(|i| {
            let base = bases[i % bases.len()];
            smk_core::extra::Extra { name: format!("T{i}"), slot: i, base, obstacles: true, level: rom.track(base).unwrap(), gates: Default::default() }
        }).collect();
        let full_rom = rom.build(contents(&full, arena.as_ref(), &landscapes)).unwrap();
        eprintln!("{kind:?}: {} KiB with all the places used", full_rom.len() / 1024);
        assert!(Rom::parse(full_rom).unwrap().extras == full);
        let mut bad = extras.clone();
        bad[0].slot = bad[1].slot;
        assert!(rom.build(contents(&bad, None, &[])).is_err());
    }
}

/// The added tracks in the emulator: their own data is loaded, the computer karts run on them, and the tracks of the game stay as they are.
fn added_tracks_are_driven(wanted: Kind) {
    use smk_core::emulator::{self, Core};
    use smk_core::test_drive::{Place, cross_menus, launch, prepare};
    let _turn = ONE_GAME.lock().unwrap_or_else(|e| e.into_inner());
    let Some(library) = emulator::find() else { return };
    let go = &|| true;
    for (kind, data) in roms().into_iter().filter(|r| r.0 == wanted) {
        let rom = Rom::parse(data).unwrap();
        let bases = one_per_theme(&rom);
        let extras = added_tracks(&rom, &bases);
        let extras: Vec<_> = extras.into_iter().enumerate().map(|(i, e)| smk_core::extra::Extra { slot: i, ..e }).collect();
        let arena = kind.is_deluxe().then(Arena::koopa_island);
        let new = rom.build(contents(&extras, arena.as_ref(), &[])).unwrap();
        if let Ok(d) = std::env::var("SMK_OUT") { std::fs::write(format!("{d}/added_{kind:?}.sfc"), &new).unwrap(); }
        let check = |core: &Core, level: &level::Level, prix: bool, what: &str| {
            assert_eq!(core.peek(0x126), level.theme, "{what}");
            let word = |a: usize| core.peek(a) as i32 | (core.peek(a + 1) as i32) << 8;
            let mut karts: Vec<_> = (0..if prix { 8 } else { 1 }).map(|n| (word(0x1018 + 0x100 * n), word(0x101c + 0x100 * n))).collect();
            karts.sort_by_key(|k| k.1);
            assert_eq!(karts, if prix { level.route.starts.karts() } else { vec![level.route.starts.alone().unwrap()] }, "{what}");
            same_areas(core, &level.route, what);
            let map = if prix { level.with_items(&rom) } else { level.map.clone() };
            let wrong = map.iter().enumerate().filter(|(i, t)| core.peek(0x1_0000 + i) != **t).count();
            assert!(wrong < 64, "{what}: {wrong} tiles differ");
        };
        let mut data = new.clone();
        let place = |index: usize, prix: bool| Place::Added { index, base: extras[index].base, prix };
        prepare(&mut data, kind, place(0, false));
        let mut core = Core::start(&library, data).unwrap();
        cross_menus(&mut core, kind, place(0, false), go).unwrap();
        let menu = core.save().unwrap();
        for (i, e) in extras.iter().enumerate() {
            let what = format!("{kind:?} added {i}");
            assert!(core.restore(&menu));
            launch(&mut core, place(i, false), go).unwrap_or_else(|e| panic!("{what}: {e}"));
            check(&core, &e.level, false, &what);
            assert!(core.restore(&menu));
            launch(&mut core, Place::Race(e.base), go).unwrap_or_else(|e| panic!("{what}, base: {e}"));
        }
        drop(core);
        for i in (0..extras.len()).step_by(if kind.is_deluxe() { 5 } else { 3 }) {
            let what = format!("{kind:?} added {i}, Grand Prix");
            let mut data = new.clone();
            prepare(&mut data, kind, place(i, true));
            let mut core = Core::start(&library, data).unwrap();
            cross_menus(&mut core, kind, place(i, true), go).unwrap();
            launch(&mut core, place(i, true), go).unwrap_or_else(|e| panic!("{what}: {e}"));
            check(&core, &extras[i].level, true, &what);
            let mut best = 0;
            for _ in 0..3000 {
                core.run([0, 0], false);
                best = best.max((1..8).map(|k| core.peek(0x10c1 + 0x100 * k) & 0x7f).min().unwrap());
            }
            core.take_sound();
            eprintln!("{what}: lap counters {:?}", (0..8).map(|k| core.peek(0x10c1 + 0x100 * k)).collect::<Vec<_>>());
        }
    }
}
#[test]
fn added_original_us() {
    added_tracks_are_driven(Kind::OriginalUs);
}
#[test]
fn added_original_eu() {
    added_tracks_are_driven(Kind::OriginalEu);
}
#[test]
fn added_deluxe_us() {
    added_tracks_are_driven(Kind::DeluxeUs);
}
#[test]
fn added_deluxe_eu() {
    added_tracks_are_driven(Kind::DeluxeEu);
}

/// The ready-made tracks: they are drawn without a defect, and the computer karts go round them, on the road.
fn gallery_is_driven(wanted: Kind, half: usize) {
    use smk_core::gallery;
    let _turn = ONE_GAME.lock().unwrap_or_else(|e| e.into_inner());
    for (kind, data) in roms().into_iter().filter(|r| r.0 == wanted) {
        let rom = Rom::parse(data).unwrap();
        let mut sky = vec![];
        let levels: Vec<_> = std::thread::scope(|s| {
            let work: Vec<_> = gallery::TRACKS.iter().skip(half * 5).take(5).map(|m| { let rom = &rom; s.spawn(move || gallery::draw(rom, m).unwrap_or_else(|e| panic!("{}: {e}", m.name))) }).collect();
            work.into_iter().map(|w| w.join().unwrap()).collect()
        });
        (0..gallery::SKIES.len()).for_each(|k| sky.push(gallery::sky(&rom, k).unwrap()));
        let extras: Vec<_> = gallery::TRACKS.iter().skip(half * 5).zip(levels).enumerate().map(|(slot, (m, mut level))| {
            m.sky.iter().for_each(|k| level.background = smk_core::background::custom(*k));
            smk_core::extra::Extra { name: m.name.into(), slot, base: gallery::base(&rom, m.theme).unwrap(), obstacles: false, level, gates: Default::default() }
        }).collect();
        let new = rom.build(contents(&extras, None, &sky)).unwrap();
        added_are_driven(&rom, kind, new, &extras, 90);
    }
}

/// The computer karts go round the added tracks of a ROM, on the road.
fn added_are_driven(rom: &Rom, kind: Kind, new: Vec<u8>, extras: &[smk_core::extra::Extra], on_road: i32) {
    use smk_core::emulator::{self, Core};
    use smk_core::test_drive::{Place, cross_menus, launch, prepare};
    use smk_core::theme;
    let Some(library) = emulator::find() else { return };
    for (index, e) in extras.iter().enumerate() {
        let th = theme::load(rom, e.level.theme, e.level.theme).unwrap();
        let errors: Vec<_> = level::check(&e.level, rom, &th).into_iter().filter(|i| i.severity == level::Severity::Error).map(|i| i.text).collect();
        assert!(errors.is_empty(), "{}: {errors:?}", e.name);
        let place = Place::Added { index, base: e.base, prix: true };
        let mut data = new.clone();
        prepare(&mut data, kind, place);
        let mut core = Core::start(&library, data).unwrap();
        cross_menus(&mut core, kind, place, &|| true).unwrap();
        launch(&mut core, place, &|| true).unwrap();
        let word = |core: &Core, a: usize| core.peek(a) as i32 | (core.peek(a + 1) as i32) << 8;
        let (mut on, mut all) = (0, 0);
        let first: Vec<u8> = (1..8).map(|k| core.peek(0x10c1 + 0x100 * k) & 0x7f).collect();
        for f in 0..5400 {
            core.run([0, 0], false);
            if f % 10 == 0 && f > 600 {
                for k in 1..8 {
                    let s = e.level.tile(word(&core, 0x1018 + 0x100 * k) / 8, word(&core, 0x101c + 0x100 * k) / 8).map(|t| th.surface[t as usize]);
                    all += 1;
                    if !s.is_some_and(|s| theme::is_road(s) || (0x10..0x20).contains(&s)) && std::env::var("SMK_DEBUG").is_ok() { eprintln!("off {f} kart {k} at {} {}", word(&core, 0x1018 + 0x100 * k) / 8, word(&core, 0x101c + 0x100 * k) / 8); }
                    on += s.is_some_and(|s| theme::is_road(s) || (0x10..0x20).contains(&s)) as i32;
                }
            }
            if f % 600 == 0 { core.take_sound(); }
        }
        let laps: Vec<u8> = (1..8).map(|k| core.peek(0x10c1 + 0x100 * k) & 0x7f).collect();
        eprintln!("{kind:?} {}: laps {first:?} -> {laps:?} in 90 s, {} % on the road", e.name, 100 * on / all);
        assert!(laps.iter().all(|&l| (2..100).contains(&l)) && 100 * on > on_road * all, "{kind:?} {}", e.name);
    }
}

/// A star with sharp points, where the two sides of a bend touch: it can be drawn and driven. Real shortcuts are refused, with their place.
#[test]
fn sharp_bends() {
    use smk_core::{borders::Lessons, circuit::{self, Plan}, elements, theme};
    let _turn = ONE_GAME.lock().unwrap_or_else(|e| e.into_inner());
    let star = [(47.3, 13.7), (60.5, 47.6), (112.7, 14.8), (102.5, 66.9), (102.9, 116.3), (71.5, 74.9), (40.0, 110.0), (32.6, 63.4), (20.1, 40.0)];
    for (kind, data) in roms().into_iter().filter(|r| matches!(r.0, Kind::OriginalUs | Kind::DeluxeEu)) {
        let rom = Rom::parse(data).unwrap();
        let extras: Vec<_> = std::thread::scope(|s| {
            let work: Vec<_> = [0x02u8, 0x04, 0x06, 0x0a].into_iter().enumerate().map(|(slot, t)| { let rom = &rom; s.spawn(move || {
                let th = theme::load(rom, t, t).unwrap();
                let (roads, grounds) = circuit::grounds(rom, t, &Lessons::load(rom, t, &th).unwrap()).unwrap();
                let plan = Plan { points: star.to_vec(), round: true, width: 11.0, ..Plan::simple(t, roads[0], grounds[0]) };
                let (level, failed) = circuit::draw(rom, &elements::load(rom, t).unwrap(), &circuit::base_of(rom, t).unwrap(), &plan).unwrap();
                eprintln!("{kind:?} star {t}: {failed:?}");
                if let Ok(d) = std::env::var("SMK_OUT") {
                    image::save_buffer(format!("{d}/star_{kind:?}_{t}.png"), &level.draw(rom, &th, true).concat(), 1024, 1024, image::ColorType::Rgb8).unwrap();
                }
                assert!(failed.len() < 2);
                smk_core::extra::Extra { name: format!("STAR {t}"), slot, base: smk_core::gallery::base(rom, t).unwrap(), obstacles: false, level, gates: Default::default() }
            }) }).collect();
            work.into_iter().map(|w| w.join().unwrap()).collect()
        });
        let new = rom.build(contents(&extras, None, &[])).unwrap();
        // So sharp that the karts cut the corners a little
        added_are_driven(&rom, kind, new, &extras, 80);
    }
    let plan = |points: &[(f32, f32)]| Plan { points: points.to_vec(), round: true, width: 11.0, ..Plan::simple(2, 0, 1) };
    let pinched = plan(&[(20.0, 20.0), (64.0, 58.0), (108.0, 20.0), (108.0, 108.0), (64.0, 66.0), (20.0, 108.0)]);
    let place = circuit::check(&pinched).unwrap_err().place.unwrap();
    assert!((place.0 - 64.0).abs() < 8.0 && (place.1 - 62.0).abs() < 8.0, "{place:?}");
    assert!(circuit::check(&plan(&[(3.0, 20.0), (108.0, 20.0), (108.0, 108.0), (3.0, 108.0)])).unwrap_err().place.is_some());
}

#[test]
fn gallery_original_us_0() {
    gallery_is_driven(Kind::OriginalUs, 0);
}
#[test]
fn gallery_original_us_1() {
    gallery_is_driven(Kind::OriginalUs, 1);
}
#[test]
fn gallery_original_eu_0() {
    gallery_is_driven(Kind::OriginalEu, 0);
}
#[test]
fn gallery_original_eu_1() {
    gallery_is_driven(Kind::OriginalEu, 1);
}
#[test]
fn gallery_deluxe_us_0() {
    gallery_is_driven(Kind::DeluxeUs, 0);
}
#[test]
fn gallery_deluxe_us_1() {
    gallery_is_driven(Kind::DeluxeUs, 1);
}
#[test]
fn gallery_deluxe_eu_0() {
    gallery_is_driven(Kind::DeluxeEu, 0);
}
#[test]
fn gallery_deluxe_eu_1() {
    gallery_is_driven(Kind::DeluxeEu, 1);
}

/// A picture becomes a layer: right size, alike to the picture, and within what the game can load.
#[test]
fn pictures_become_landscapes() {
    use smk_core::background::{self, HEIGHT, Layer, Sky, TILES_MAX};
    for (kind, data) in roms() {
        let rom = Rom::parse(data).unwrap();
        let sky = Sky::load(&rom, 4).unwrap();
        for layer in [Layer::Near, Layer::Far] {
            let wide = 8 * layer.width();
            // Hills of several colours under a transparent sky, never twice the same
            let picture: Vec<[u8; 4]> = (0..wide * HEIGHT).map(|i| {
                let (x, y) = ((i % wide) as f32, (i / wide) as f32);
                let hill = 12.0 + 6.0 * (x / 21.0).sin() + 4.0 * (x / 57.0).cos();
                if y < hill { [0; 4] } else { [(60.0 + x / 8.0) as u8, (y * 9.0) as u8, 40, 255] }
            }).collect();
            let new = sky.import(layer, &picture).unwrap();
            assert_eq!(new.count(), TILES_MAX);
            let used = new.uses();
            assert!(used[TILES_MAX..].iter().all(|&n| n == 0));
            let (mut gap, mut solid, mut edge) = (0i64, 0i64, 0);
            for i in 0..wide * HEIGHT {
                let (x, y) = (i % wide, i / wide);
                let c = new.pixels(layer, new.cell(layer, x / 8, y / 8))[y % 8 * 8 + x % 8];
                edge += ((c != 0) != (picture[i][3] != 0)) as usize;
                if c != 0 && picture[i][3] != 0 {
                    let rgb = new.rgb(c);
                    gap += (0..3).map(|k| (rgb[k] as i64 - picture[i][k] as i64).abs()).sum::<i64>();
                    solid += 3;
                }
            }
            eprintln!("{kind:?} {layer:?}: mean gap {}, {edge} pixels of {} on the wrong side", gap / solid, wide * HEIGHT);
            assert!(gap / solid < 24 && edge * 12 < wide * HEIGHT);
            // The other layer looks the same.
            let other = if layer == Layer::Near { Layer::Far } else { Layer::Near };
            assert!(new.draw_over(vec![[0; 3]; 1024 * HEIGHT], &[other]) == sky.draw_over(vec![[0; 3]; 1024 * HEIGHT], &[other]));
            let mut level = rom.track(7).unwrap();
            level.background = background::custom(0);
            let out = rom.build(smk_core::rom::Contents { tracks: &[(7, &level)], ..contents(&[], None, std::slice::from_ref(&new)) }).unwrap();
            assert!(Rom::parse(out).unwrap().landscapes == [new]);
        }
        assert!(sky.import(Layer::Near, &[[0; 4]; 10]).is_err());
    }
}

/// An added landscape in the emulator: its tiles and its colours are those that the game shows.
fn own_landscape_is_shown(wanted: Kind) {
    use smk_core::background::{self, HEIGHT, Layer, Sky, WIDTH};
    use smk_core::emulator::{self, Core};
    use smk_core::test_drive::{Place, go_to};
    let _turn = ONE_GAME.lock().unwrap_or_else(|e| e.into_inner());
    let Some(library) = emulator::find() else { return };
    for (kind, data) in roms().into_iter().filter(|r| r.0 == wanted) {
        let rom = Rom::parse(data).unwrap();
        let wide = WIDTH;
        let picture: Vec<[u8; 4]> = (0..wide * HEIGHT).map(|i| match (i % wide / 32 % 2, i / wide) { (_, 0..8) => [0; 4], (0, _) => [248, 0, 248, 255], _ => [0, 248, 0, 255] }).collect();
        let mut sky = Sky::load(&rom, 2).unwrap().import(Layer::Near, &picture).unwrap();
        sky.palette[0] = background::snes([248, 248, 0]);
        // On a ground that has another landscape
        let mut level = rom.track(19).unwrap();
        level.background = background::custom(0);
        let new = rom.build(smk_core::rom::Contents { tracks: &[(19, &level)], ..contents(&[], None, &[sky]) }).unwrap();
        let mut core = Core::start(&library, new).unwrap();
        go_to(&mut core, kind, Place::Race(19), &|| true).unwrap();
        for f in 0..400 { core.run([0, 0], f == 399); }
        core.take_sound();
        let f = core.frame();
        let count = |c: [bool; 3]| f.pixels.iter().filter(|p| (0..3).all(|k| (p[k] > 200) == c[k] && (p[k] > 200 || p[k] < 60))).count();
        let (pink, yellow) = (count([true, false, true]), count([true, true, false]));
        eprintln!("{kind:?}: {pink} pink, {yellow} yellow of {}", f.pixels.len());
        assert!(20 * pink > f.pixels.len() / 10 && yellow > 200, "{kind:?}");
    }
}
#[test]
fn landscape_original_us() {
    own_landscape_is_shown(Kind::OriginalUs);
}
#[test]
fn landscape_original_eu() {
    own_landscape_is_shown(Kind::OriginalEu);
}
#[test]
fn landscape_deluxe_us() {
    own_landscape_is_shown(Kind::DeluxeUs);
}
#[test]
fn landscape_deluxe_eu() {
    own_landscape_is_shown(Kind::DeluxeEu);
}

/// "Draw natural borders": nothing changes on the tracks of the game; a square painted by hand gets borders.
#[test]
fn borders_painted_by_hand() {
    use smk_core::{borders::Lessons, circuit, level::SIZE, theme};
    for (kind, data) in roms().into_iter().filter(|r| matches!(r.0, Kind::OriginalUs | Kind::DeluxeUs)) {
        let rom = Rom::parse(data).unwrap();
        let bases: Vec<_> = one_per_theme(&rom).into_iter().filter(|&b| ![theme::BEACH, circuit::RAINBOW].contains(&rom.data[rom.tables.track_themes + b])).take(7).collect();
        std::thread::scope(|s| bases.iter().for_each(|&b| { let rom = &rom; s.spawn(move || {
            let level = rom.track(b).unwrap();
            let th = theme::load(rom, level.theme, level.theme).unwrap();
            let les = Lessons::load(rom, level.theme, &th).unwrap();
            let same = les.finish(&level.map, &th);
            assert!(same.changed == 0 && same.failed.is_empty(), "{kind:?} track {b}: {} {:?}", same.changed, same.failed);
            let (roads, grounds) = circuit::grounds(rom, level.theme, &les).unwrap();
            let map: Vec<u8> = (0..SIZE * SIZE).map(|i| {
                let (x, y) = (i % SIZE, i / SIZE);
                les.texture(if (32..64).contains(&x) && (40..72).contains(&y) { roads[0] } else { grounds[0] }, x, y).unwrap()
            }).collect();
            let out = les.finish(&map, &th);
            eprintln!("{kind:?} {}: {} tiles changed, failed {:?}", theme::name(level.theme), out.changed, out.failed);
            assert!(out.changed > 60 && out.failed.len() < 2);
            // Painted ground stays, away from the border
            assert!((44..60).all(|y| (36..60).all(|x| les.kind(out.map[y * SIZE + x]) == les.kind(map[y * SIZE + x]))));
            // A track with its finish line has nothing left to finish.
            let (l, failed) = circuit::draw(rom, &smk_core::elements::load(rom, level.theme).unwrap(), &circuit::base_of(rom, level.theme).unwrap(), &circuit::Plan::simple(level.theme, roads[0], grounds[0])).unwrap();
            let again = les.finish(&l.map, &th);
            assert!(!failed.is_empty() || again.failed.is_empty(), "{kind:?} {}: {:?}", theme::name(level.theme), again.failed);
        }); }));
    }
}

/// The loop that a new track begins with, in every theme
#[test]
fn a_loop_in_every_theme() {
    use smk_core::{borders::Lessons, circuit::{self, Plan}, elements, theme};
    for (kind, data) in roms().into_iter().filter(|r| matches!(r.0, Kind::DeluxeUs)) {
        let rom = Rom::parse(data).unwrap();
        std::thread::scope(|s| (0..rom.tables.themes as u8).map(|n| 2 * n).filter(|&t| t != circuit::RAINBOW).for_each(|t| { let rom = &rom; s.spawn(move || {
            let from = std::time::Instant::now();
            let th = theme::load(rom, t, t).unwrap();
            let (roads, grounds) = circuit::grounds(rom, t, &Lessons::load(rom, t, &th).unwrap()).unwrap();
            assert!(!roads.is_empty() && !grounds.is_empty(), "{kind:?} {t}: {roads:x?} {grounds:x?}");
            let (l, failed) = circuit::draw(rom, &elements::load(rom, t).unwrap(), &circuit::base_of(rom, t).unwrap(), &Plan::simple(t, roads[0], grounds[0])).unwrap();
            eprintln!("loop {t}: roads {roads:x?}, around {grounds:x?}, failed {failed:?}, {:.1} s", from.elapsed().as_secs_f32());
            // Some themes of Deluxe only have walls for a few shapes: the rest is left to the user.
            assert!(failed.is_empty() || t >= 0x10, "{t}: {failed:?}");
            let wrong: Vec<_> = level::check(&l, rom, &th).into_iter().chain(smk_core::route::check(&l, &th)).filter(|i| i.severity == Severity::Error).map(|i| i.text).collect();
            assert!(wrong.is_empty(), "{t}: {wrong:?}");
            if let Ok(d) = std::env::var("SMK_OUT") {
                image::save_buffer(format!("{d}/loop_{t}.png"), &l.draw(rom, &th, true).concat(), 1024, 1024, image::ColorType::Rgb8).unwrap();
            }
        }); }));
    }
}

/// Arenas in the pages added to the battle menu: one per theme, on the ground of a race track.
fn new_arenas(rom: &Rom) -> Vec<smk_core::extra::Extra> {
    use smk_core::arena::Gate;
    use smk_core::route::Starts;
    let bases: Vec<usize> = (0..rom.tables.tracks).filter(|&n| rom.is_battle(n)).collect();
    one_per_theme(rom).into_iter().take(smk_core::extra::arena_places(rom.kind) - 1).enumerate().map(|(i, from)| {
        let mut level = rom.track(from).unwrap();
        let karts = level.route.starts.karts();
        level.route.starts = Starts::Battle([karts[7], karts[0]].map(|(x, y)| (x as i16, y as i16)));
        level.route.finish = None;
        level.route.areas.truncate(9);
        level.items = (0..5 + i as u8).map(|k| Item { code: k % 4, x: 10 + 3 * k, y: 20 + i as u8 }).collect();
        let gate = |k: u16| Gate { x: 100 + 38 * k + i as u16, y: 300 + 8 * k, angle: 0x1000 * k };
        let gates = if rom.kind.is_deluxe() { [(0..8 + i as u16 % 7).map(gate).collect(), (12..21).map(gate).collect()] } else { Default::default() };
        // The first place of the first page, and the last one of the last page, stay empty.
        smk_core::extra::Extra { name: format!("ARENA {}", (b'A' + i as u8) as char), slot: i + 1, base: bases[i % bases.len()], obstacles: false, level, gates }
    }).collect()
}

#[test]
fn new_arenas_round_trip() {
    for (kind, data) in roms() {
        let rom = Rom::parse(data.clone()).unwrap();
        let mut extras = new_arenas(&rom);
        let races = added_tracks(&rom, &one_per_theme(&rom)[..6]);
        for with_races in [false, true] {
            if with_races {
                // In any order
                extras.splice(1..1, races.iter().cloned());
            }
            let deluxe = kind.is_deluxe().then(Arena::koopa_island);
            let new = rom.build(contents(&extras, deluxe.as_ref(), &[])).unwrap();
            if let Ok(d) = std::env::var("SMK_OUT") {
                std::fs::write(format!("{d}/arenas_{kind:?}_{with_races}.sfc"), &new).unwrap();
            }
            let again = Rom::parse(new.clone()).unwrap();
            assert!(again.extras == extras, "{kind:?}");
            assert!(again.arena().unwrap() == deluxe);
            assert!(again.build(contents(&extras, deluxe.as_ref(), &[])).unwrap() == new, "{kind:?}: not stable");
            for id in 0..rom.tables.tracks {
                assert!(again.track(id).unwrap() == rom.track(id).unwrap());
            }
            let back = Rom::parse(again.build(contents(&[], None, &[])).unwrap()).unwrap();
            let before = rom.build(contents(&[], None, &[])).unwrap();
            let left = (0..before.len()).filter(|&i| back.data[i] != before[i] && !(0xffd7..0xffe0).contains(&i)).count();
            assert_eq!(left, 0, "{kind:?}: something is left in the ROM");
        }
    }
}

/// Every added arena is chosen in the menu with the pad, then played: everything in memory is its own.
fn new_arenas_are_played(wanted: Kind) {
    use smk_core::emulator::{self, Core, pad};
    use smk_core::extra::{arena_places, places};
    use smk_core::test_drive::{Place, cross_menus, launch};
    let _turn = ONE_GAME.lock().unwrap_or_else(|e| e.into_inner());
    let Some(library) = emulator::find() else { return };
    for (kind, data) in roms().into_iter().filter(|r| r.0 == wanted) {
        let rom = Rom::parse(data).unwrap();
        let deluxe = kind.is_deluxe();
        let rows = if deluxe { 10 } else { 4 };
        assert!(arena_places(kind) % rows == 0 && places(kind) > 0);
        let mut extras = new_arenas(&rom);
        extras.extend(added_tracks(&rom, &one_per_theme(&rom)[..3]));
        let arena = deluxe.then(Arena::koopa_island);
        let new = rom.build(contents(&extras, arena.as_ref(), &[])).unwrap();
        let word = |core: &Core, a: usize| core.peek(a) as i32 | (core.peek(a + 1) as i32) << 8;
        let check = |core: &Core, level: &level::Level, what: &str| {
            assert_eq!(core.peek(0x126), level.theme, "{what}: theme");
            let kart = |n: usize| (word(core, 0x1018 + 0x100 * n), word(core, 0x101c + 0x100 * n));
            assert_eq!(vec![kart(0), kart(1)], level.route.starts.karts(), "{what}: starts");
            same_areas(core, &level.route, what);
            let wrong = level.with_items(&rom).iter().enumerate().filter(|(i, t)| core.peek(0x1_0000 + i) != **t).count();
            assert!(wrong < 64, "{what}: {wrong} tiles differ");
        };
        let run = |core: &mut Core, pads: [u16; 2], n: usize| (0..n).for_each(|_| core.run(pads, false));
        let press = |core: &mut Core, key: u16| {
            run(core, [key, 0], 4);
            run(core, [0, 0], 60);
            core.take_sound();
        };
        // Answer yes, and wait for the battle.
        let enter = |core: &mut Core| {
            press(core, pad::B);
            for i in 0..900 {
                core.run([0, 0], false);
                if i > 100 && core.peek(0x36) == 14 { break; }
            }
        };
        // Modes of Deluxe: Balloon Battle, Gate Rush, Shine Thief
        for mode in 0..if deluxe { 3 } else { 1 } {
            let mut core = Core::start(&library, new.clone()).unwrap();
            run(&mut core, [0, 0], 702);
            let start = if !deluxe { "BDBDDBB..BbBb..." } else { ["BDBDDBBDDBB..BbBb...", "BDBDDBDBDDBB..BbBb...", "BDBDDBDDBDDBB..BbBb..."][mode] };
            for k in start.chars() {
                let pads = match k { 'B' => [pad::B, 0], 'b' => [0, pad::B], 'D' => [pad::DOWN, 0], _ => [0, 0] };
                run(&mut core, pads, 4);
                run(&mut core, [0, 0], if k == '.' { 96 } else { 70 });
            }
            let what = format!("{kind:?} mode {mode}");
            assert_eq!(core.peek(0x36), 22, "{what}: battle menu");
            let menu = core.save().unwrap();
            let page = |core: &Core| core.peek(0x9db) >> 4;
            let arenas: Vec<_> = extras.iter().filter(|e| rom.is_battle(e.base)).collect();
            let last = arenas.iter().map(|e| e.slot / rows + 1).max().unwrap() as u8;
            // The pages have an end on both sides.
            press(&mut core, pad::L);
            assert_eq!(page(&core), 0);
            (0..last + 2).for_each(|_| press(&mut core, pad::R));
            assert_eq!(page(&core), last, "{what}");
            press(&mut core, pad::L);
            assert_eq!(page(&core), last - 1);
            if deluxe {
                // With the second page of the game
                assert!(core.restore(&menu));
                core.poke(0xb58, 1);
                let seen: Vec<_> = [pad::R, pad::R, pad::R, pad::L, pad::L, pad::L].into_iter().map(|k| { press(&mut core, k); (core.peek(0xb25), page(&core)) }).collect();
                let end = if last > 1 { [(0, 2), (0, 1), (1, 0), (0, 0)] } else { [(0, 1), (1, 0), (0, 0), (0, 0)] };
                assert_eq!(seen[2..], end, "{what}");
                assert_eq!(seen[..2], [(1, 0), (0, 1)], "{what}");
            }
            let step = if mode == 0 { 1 } else { 5 };
            for e in arenas.iter().step_by(step) {
                let what = format!("{what}, {}", e.name);
                assert!(core.restore(&menu));
                (0..e.slot / rows + 1).for_each(|_| press(&mut core, pad::R));
                let row = e.slot % rows;
                (0..if deluxe { row % 5 } else { row }).for_each(|_| press(&mut core, pad::DOWN));
                if deluxe && row >= 5 { press(&mut core, pad::RIGHT); }
                press(&mut core, pad::B);
                run(&mut core, [0, 0], 120);
                assert_eq!(core.peek(0x124) as usize, e.base, "{what}: base");
                enter(&mut core);
                assert_eq!(core.peek(0x36), 14, "{what}: in battle");
                assert!(!core.save().unwrap().is_empty());
                check(&core, &e.level, &what);
                if let Ok(d) = std::env::var("SMK_OUT") {
                    core.run([0, 0], true);
                    let f = core.frame();
                    image::save_buffer(format!("{d}/arena_{kind:?}_{mode}_{}.png", e.level.theme), &f.pixels.iter().flat_map(|p| p.to_vec()).collect::<Vec<u8>>(), f.width as u32, f.height as u32, image::ColorType::Rgb8).unwrap();
                }
                if mode == 1 {
                    // Gate Rush: a kart that crosses the gate brings another one of the same set.
                    let gate = |core: &Core| (word(core, 0xa00), word(core, 0xa02));
                    let place = |g: &smk_core::arena::Gate| (g.x as i32, g.y as i32);
                    let set = e.gates.iter().position(|s| s.iter().any(|g| gate(&core) == place(g)));
                    let set = &e.gates[set.unwrap_or_else(|| panic!("{what}: gate {:?}", gate(&core)))];
                    let mut seen = std::collections::BTreeSet::new();
                    run(&mut core, [0, 0], 500);
                    for _ in 0..12 {
                        let at = gate(&core);
                        let g = set.iter().find(|g| place(g) == at).unwrap_or_else(|| panic!("{what}: gate {at:?}"));
                        seen.insert(at);
                        let angle = g.angle as f32 / 65536.0 * std::f32::consts::TAU;
                        for d in (-40..=40).step_by(4) {
                            let to = [at.0 as f32 + d as f32 * angle.sin(), at.1 as f32 - d as f32 * angle.cos()];
                            (0..2).for_each(|k| (0..2).for_each(|b| core.poke(0x1018 + 4 * k + b, (to[k] as i32 >> (8 * b)) as u8)));
                            run(&mut core, [0, 0], 1);
                        }
                        run(&mut core, [0, 0], 200);
                    }
                    eprintln!("{what}: {} gates seen of {}", seen.len(), set.len());
                }
            }
            // An arena of the game after an added one
            if mode == 0 {
                assert!(core.restore(&menu));
                press(&mut core, pad::R);
                press(&mut core, pad::DOWN);
                press(&mut core, pad::B);
                run(&mut core, [0, 0], 120);
                // "Is this OK?" No.
                press(&mut core, pad::RIGHT);
                press(&mut core, pad::B);
                run(&mut core, [0, 0], 120);
                press(&mut core, pad::L);
                press(&mut core, pad::B);
                run(&mut core, [0, 0], 120);
                enter(&mut core);
                let second = 23;
                assert_eq!((core.peek(0x36), core.peek(0x124), core.peek(0x9da)), (14, second, 0), "{what}: back to the game");
                check(&core, &rom.track(second as usize).unwrap(), &format!("{what}, second arena of the game"));
            }
        }
        // As the editor tests them
        let first = Place::AddedArena { index: 0, base: extras[0].base };
        let mut core = Core::start(&library, new).unwrap();
        cross_menus(&mut core, kind, first, &|| true).unwrap();
        let menu = core.save().unwrap();
        for (index, e) in extras.iter().enumerate().filter(|e| rom.is_battle(e.1.base)) {
            assert!(core.restore(&menu));
            launch(&mut core, Place::AddedArena { index, base: e.base }, &|| true).unwrap();
            check(&core, &e.level, &format!("{kind:?} test of {}", e.name));
        }
        assert!(core.restore(&menu));
        launch(&mut core, Place::Battle(22), &|| true).unwrap();
        check(&core, &rom.track(22).unwrap(), &format!("{kind:?} track 22"));
    }
}
#[test]
fn new_arenas_original_us() {
    new_arenas_are_played(Kind::OriginalUs);
}
#[test]
fn new_arenas_original_eu() {
    new_arenas_are_played(Kind::OriginalEu);
}
#[test]
fn new_arenas_deluxe_us() {
    new_arenas_are_played(Kind::DeluxeUs);
}
#[test]
fn new_arenas_deluxe_eu() {
    new_arenas_are_played(Kind::DeluxeEu);
}

/// The ready-made arenas are whole, nothing is wrong in them, and a kart that falls comes back to the ground.
fn arenas_of_the_gallery(wanted: Kind) {
    use smk_core::battle;
    use smk_core::emulator::{self, Core, pad};
    use smk_core::test_drive::{Place, cross_menus, launch};
    let _turn = ONE_GAME.lock().unwrap_or_else(|e| e.into_inner());
    for (kind, data) in roms().into_iter().filter(|r| r.0 == wanted) {
        let rom = Rom::parse(data).unwrap();
        let (extras, skies) = battle::all(&rom).unwrap();
        for (i, (e, m)) in extras.iter().zip(&battle::ARENAS).enumerate() {
            let th = theme::load(&rom, m.theme, m.theme).unwrap();
            if let Ok(d) = std::env::var("SMK_OUT") {
                image::save_buffer(format!("{d}/battle_{kind:?}_{i}.png"), &e.level.draw(&rom, &th, true).concat(), 1024, 1024, image::ColorType::Rgb8).unwrap();
            }
            let issues: Vec<_> = battle::check(&e.level, &e.gates, &rom, &th).into_iter().map(|i| i.text).collect();
            assert!(issues.is_empty(), "{kind:?} {}: {issues:?}", e.name);
        }
        let new = rom.build(contents(&extras, None, &skies)).unwrap();
        let again = Rom::parse(new.clone()).unwrap();
        assert!(again.extras == extras && again.landscapes == skies);
        if let Ok(d) = std::env::var("SMK_OUT") { std::fs::write(format!("{d}/battle_{kind:?}.sfc"), &new).unwrap(); }
        let Some(library) = emulator::find() else { return };
        let place = |index: usize| Place::AddedArena { index, base: extras[index].base };
        let mut core = Core::start(&library, new).unwrap();
        cross_menus(&mut core, kind, place(0), &|| true).unwrap();
        let menu = core.save().unwrap();
        for (index, e) in extras.iter().enumerate() {
            let th = theme::load(&rom, e.level.theme, e.level.theme).unwrap();
            assert!(core.restore(&menu));
            launch(&mut core, place(index), &|| true).unwrap();
            let surface = |x: i32, y: i32| e.level.tile(x, y).map(|t| th.surface[t as usize]);
            let kart = |core: &Core| { let w = |a: usize| (core.peek(a) as i32 | (core.peek(a + 1) as i32) << 8) / 8; (w(0x1018), w(0x101c)) };
            (0..500).for_each(|_| core.run([0, 0], false));
            // Three falls far from each other
            let falls: Vec<(i32, i32)> = (0..128 * 128).map(|i| (i % 128, i / 128)).filter(|&(x, y)| (-1..=1).all(|b| (-1..=1).all(|a| surface(x + a, y + b).is_some_and(theme::is_fall)))).collect();
            for k in 0..if falls.is_empty() { 0 } else { 3 } {
                let from = falls[(2 * k + 1) * falls.len() / 6];
                for (a, v) in [(0x1018, 8 * from.0), (0x101c, 8 * from.1)] { (0..2).for_each(|b| core.poke(a + b, (v >> (8 * b)) as u8)); }
                (0..700).for_each(|_| core.run([0, 0], false));
                core.take_sound();
                let (x, y) = kart(&core);
                let to = e.level.route.areas[e.level.route.area_at((8 * from.0, 8 * from.1)).unwrap()].target;
                eprintln!("{kind:?} {}: {from:?} -> {:?}, wanted {to:?}", e.name, (x, y));
                assert!(surface(x, y).is_some_and(theme::is_road) && (x - to.0 as i32).abs() + (y - to.1 as i32).abs() < 8, "{kind:?} {}: {from:?} -> {:?}, wanted {to:?}", e.name, (x, y));
            }
            // At full speed in all directions, nobody leaves the map. In deep water, the game lets a kart drift for some seconds.
            let mut ground = 0;
            for f in 0..1500 {
                core.run([pad::B | if f / 90 % 3 == 0 { pad::LEFT } else { 0 }, pad::B | if f / 70 % 4 == 0 { pad::RIGHT } else { 0 }], false);
                let (x, y) = kart(&core);
                assert!((1..127).contains(&x) && (1..127).contains(&y), "{kind:?} {}: at {x}, {y}", e.name);
                ground += surface(x, y).is_some_and(theme::is_road) as i32;
                if f % 500 == 0 { core.take_sound(); }
            }
            eprintln!("{kind:?} {}: {} % on the ground", e.name, ground / 15);
            assert!(ground > 450, "{kind:?} {}: {ground} frames on the ground", e.name);
        }
    }
}
#[test]
fn arenas_original_us() {
    arenas_of_the_gallery(Kind::OriginalUs);
}
#[test]
fn arenas_original_eu() {
    arenas_of_the_gallery(Kind::OriginalEu);
}
#[test]
fn arenas_deluxe_us() {
    arenas_of_the_gallery(Kind::DeluxeUs);
}
#[test]
fn arenas_deluxe_eu() {
    arenas_of_the_gallery(Kind::DeluxeEu);
}

/// The ground that a new arena begins with, in every theme
#[test]
fn empty_arenas() {
    use smk_core::{battle, circuit};
    for (kind, data) in roms().into_iter().filter(|r| matches!(r.0, Kind::DeluxeUs)) {
        let rom = Rom::parse(data).unwrap();
        std::thread::scope(|s| (0..rom.tables.themes as u8).map(|n| 2 * n).filter(|&t| t != circuit::RAINBOW).for_each(|t| { let rom = &rom; s.spawn(move || {
            let e = battle::extra(rom, &battle::plain(t), 0).unwrap();
            let th = theme::load(rom, t, t).unwrap();
            let issues: Vec<_> = battle::check(&e.level, &e.gates, rom, &th).into_iter().map(|i| i.text).collect();
            eprintln!("{kind:?} empty {}: {issues:?}", theme::name(t));
            if let Ok(d) = std::env::var("SMK_OUT") {
                image::save_buffer(format!("{d}/empty_{t:02}.png"), &e.level.draw(rom, &th, true).concat(), 1024, 1024, image::ColorType::Rgb8).unwrap();
            }
            assert!(issues.is_empty(), "{}", theme::name(t));
        }); }));
    }
}

/// ROMs written before the arenas could be added: the older blocks are still read, and leave nothing behind.
#[test]
fn older_roms_are_read() {
    let Ok(dir) = std::env::var("SMK_ROMS") else { return };
    for (kind, data) in roms() {
        let name = format!("{dir}/old_{kind:?}.sfc");
        let Ok(old) = std::fs::read(&name) else { eprintln!("{name}: none"); continue };
        let old = Rom::parse(old).unwrap();
        eprintln!("{kind:?}: {} old tracks, {} landscapes", old.extras.len(), old.landscapes.len());
        assert!(old.extras.len() == 10 && old.landscapes.len() == 3 && old.extras.iter().any(|e| e.level.background != e.level.theme));
        let new = Rom::parse(old.export(&[], None, &[]).unwrap()).unwrap();
        assert!(new.extras == old.extras && new.landscapes == old.landscapes);
        let back = old.build(contents(&[], None, &[])).unwrap();
        let before = Rom::parse(data).unwrap().build(contents(&[], None, &[])).unwrap();
        assert!((0..before.len()).all(|i| back[i] == before[i] || (0xffd7..0xffe0).contains(&i)), "{kind:?}");
        assert!(back[before.len()..].iter().skip(8).all(|&b| b == 0), "{kind:?}: something is left");
    }
}

/// Tracks and arenas moved in the menus, those of the game included
fn moved_tracks(rom: &Rom) -> (Vec<smk_core::extra::Extra>, Vec<smk_core::extra::Moved>) {
    use smk_core::extra::{Moved, added_places, own};
    let kind = rom.kind;
    let races = added_places(kind, false);
    let arenas = added_places(kind, true);
    let mut extras = added_tracks(rom, &one_per_theme(rom)[..3]);
    extras.extend(new_arenas(rom).into_iter().take(3));
    let (tracks, fields) = (own(kind, false), own(kind, true));
    // Races: an exchange, an added track in the place of a track that goes to the additional page, another one that leaves.
    for (e, slot) in extras.iter_mut().zip([races + 2, races + 7, 4, arenas + 1, arenas + 2, 2]) {
        e.slot = slot;
    }
    let last = tracks.len() - 1;
    let mut moved = vec![(races, tracks[last]), (races + last, tracks[0]), (6, tracks[2])];
    // Arenas: the same
    let last = fields.len() - 1;
    moved.extend([(arenas, fields[last]), (arenas + last, fields[0]), (1, fields[1])]);
    (extras, moved.into_iter().map(|(slot, track)| Moved { slot, track }).collect())
}

#[test]
fn moved_round_trip() {
    use smk_core::extra::{Moved, home, own, added_places};
    for (kind, data) in roms() {
        let rom = Rom::parse(data).unwrap();
        for battle in [false, true] {
            let list = own(kind, battle);
            assert!(list.iter().all(|&t| rom.is_battle(t) == battle));
            assert_eq!(home(kind, list[1]), Some(added_places(kind, battle) + 1));
        }
        assert_eq!((own(kind, false).len(), own(kind, true).len()), if kind.is_deluxe() { (50, 20) } else { (20, 4) });
        let (extras, moved) = moved_tracks(&rom);
        let arena = kind.is_deluxe().then(Arena::koopa_island);
        let sorted = |mut m: Vec<Moved>| { m.sort_by_key(|m| (m.slot, m.track)); m };
        for some in [&extras[..], &[]] {
            // Without the added tracks, what they replaced must not leave a hole. An arena at its place and at the free place
            // that shows this one is there once.
            let moved: Vec<Moved> = moved.iter().copied().filter(|m| !some.is_empty() || m.slot != 1).collect();
            let new = rom.build(smk_core::rom::Contents { moved: &moved, ..contents(some, arena.as_ref(), &[]) }).unwrap();
            if let Ok(d) = std::env::var("SMK_OUT") { std::fs::write(format!("{d}/moved_{kind:?}_{}.sfc", some.len()), &new).unwrap(); }
            let again = Rom::parse(new.clone()).unwrap();
            assert!(again.extras == some);
            assert_eq!(sorted(again.moved.clone()), sorted(moved.clone()), "{kind:?}");
            assert!((0..rom.tables.tracks).all(|i| again.track(i).unwrap() == rom.track(i).unwrap()));
            assert!(again.export(&[], arena.as_ref(), &[]).unwrap() == new, "{kind:?}: not stable");
            let back = again.build(contents(&[], None, &[])).unwrap();
            let before = rom.build(contents(&[], None, &[])).unwrap();
            assert!((0..before.len()).all(|i| back[i] == before[i] || (0xffd7..0xffe0).contains(&i)), "{kind:?}");
        }
        // At its own place: nothing to write
        let still: Vec<_> = own(kind, false).iter().map(|&track| Moved { slot: home(kind, track).unwrap(), track }).collect();
        assert!(rom.build(smk_core::rom::Contents { moved: &still, ..contents(&[], None, &[]) }).unwrap() == rom.build(contents(&[], None, &[])).unwrap());
        let twice = [Moved { slot: 3, track: 7 }, Moved { slot: 3, track: 8 }];
        assert!(rom.build(smk_core::rom::Contents { moved: &twice, ..contents(&[], None, &[]) }).is_err());
    }
}

/// Every place is chosen as a player does: the right track is loaded, wherever it was put.
fn moved_are_played(wanted: Kind) {
    use smk_core::emulator::{self, Core, pad};
    use smk_core::extra::{self, Moved, added_places, all_places, own};
    use smk_core::test_drive::{Place, cross_menus};
    let _turn = ONE_GAME.lock().unwrap_or_else(|e| e.into_inner());
    let Some(library) = emulator::find() else { return };
    for (kind, data) in roms().into_iter().filter(|r| r.0 == wanted) {
        let rom = Rom::parse(data).unwrap();
        let (extras, moved) = moved_tracks(&rom);
        let island = kind.is_deluxe().then(Arena::koopa_island);
        let new = rom.build(smk_core::rom::Contents { moved: &moved, ..contents(&extras, island.as_ref(), &[]) }).unwrap();
        // Track of the game or added one (from 1) expected at a place
        let at = |battle: bool, slot: usize| -> (usize, usize) {
            let first = added_places(kind, battle);
            let find = |slot: usize| {
                let added = extras.iter().position(|e| e.slot == slot && rom.is_battle(e.base) == battle).map(|i| (extras[i].base, i + 1));
                added.or_else(|| moved.iter().find(|m: &&Moved| m.slot == slot && rom.is_battle(m.track) == battle).map(|m| (m.track, 0)))
            };
            let page = if battle { extra::arena_rows(kind) } else { first };
            let shown = if slot < first { first + slot % page } else { slot };
            find(slot).or_else(|| find(shown)).unwrap_or_else(|| (own(kind, battle)[shown - first], 0))
        };
        let level = |t: (usize, usize)| if t.1 > 0 { extras[t.1 - 1].level.clone() } else { rom.track(t.0).unwrap() };
        let now = |core: &Core| (core.peek(0x124) as usize, core.peek(0x9da) as usize);
        let map_is = |core: &Core, l: &level::Level, what: &str| {
            assert_eq!(core.peek(0x126), l.theme, "{what}: theme");
            let wrong = l.with_items(&rom).iter().enumerate().filter(|(i, t)| core.peek(0x1_0000 + i) != **t).count();
            assert!(wrong < 64, "{what}: {wrong} tiles differ");
        };
        // Races, in a Grand Prix: the cup and the race are put in memory, the game does the rest.
        let place = Place::GrandPrix(7);
        let mut core = Core::start(&library, new.clone()).unwrap();
        cross_menus(&mut core, kind, place, &|| true).unwrap();
        let menu = core.save().unwrap();
        let first = added_places(kind, false);
        for slot in 0..all_places(kind, false) {
            let (page, cell) = if slot < first { (1, slot) } else { (0, slot - first) };
            for mirror in [false, true].into_iter().take(if kind.is_deluxe() { 2 } else { 1 }) {
                let changed = extras.iter().any(|e| e.slot == slot) || moved.iter().any(|m| m.slot == slot);
                if mirror && !changed && slot % 7 != 0 { continue; }
                let what = format!("{kind:?} {}{}", extra::place_name(kind, slot), if mirror { ", mirror" } else { "" });
                assert!(core.restore(&menu));
                (0..4).for_each(|_| core.run([pad::B, 0], false));
                let mut done = false;
                for i in 0..700 {
                    if i < 150 {
                        core.poke(0x150, (cell / 5) as u8);
                        core.poke(0x152, (cell % 5) as u8);
                        core.poke(0x9db, page);
                        if kind.is_deluxe() { core.poke(0xb22, mirror as u8); }
                    }
                    core.run([0, 0], false);
                    if i > 150 && core.peek(0x36) == 2 { done = true; break; }
                }
                assert!(done, "{what}: no race");
                let mut t = at(false, slot);
                if mirror && t.1 == 0 { t.0 = rom.data[0xc_02a9 + 50 + own(kind, false).iter().position(|o| *o == t.0).unwrap()] as usize; }
                assert_eq!(now(&core), t, "{what}");
                if changed { map_is(&core, &level(t), &what); }
            }
        }
        core.take_sound();
        drop(core);
        // Arenas, with the pad
        let run = |core: &mut Core, pads: [u16; 2], n: usize| (0..n).for_each(|_| core.run(pads, false));
        let press = |core: &mut Core, key: u16| { run(core, [key, 0], 4); run(core, [0, 0], 60); core.take_sound(); };
        let mut core = Core::start(&library, new).unwrap();
        run(&mut core, [0, 0], 702);
        for k in if kind.is_deluxe() { "BDBDDBBDDBB..BbBb..." } else { "BDBDDBB..BbBb..." }.chars() {
            let pads = match k { 'B' => [pad::B, 0], 'b' => [0, pad::B], 'D' => [pad::DOWN, 0], _ => [0, 0] };
            run(&mut core, pads, 4);
            run(&mut core, [0, 0], if k == '.' { 96 } else { 70 });
        }
        assert_eq!(core.peek(0x36), 22);
        // The second page of the game and all its arenas
        if kind.is_deluxe() { core.poke(0xb58, 0xff); core.poke(0xb59, 0xff); }
        let menu = core.save().unwrap();
        let (first, rows) = (added_places(kind, true), extra::arena_rows(kind));
        let own_pages = own(kind, true).len() / rows;
        for slot in (first..all_places(kind, true)).chain(0..2 * rows.min(4)) {
            let what = format!("{kind:?} {}", extra::arena_place_name(kind, slot));
            let turns = if slot < first { own_pages + slot / rows } else { (slot - first) / rows };
            let row = if slot < first { slot % rows } else { (slot - first) % rows };
            if slot < first && slot / rows > extras.iter().chain([]).filter(|e| rom.is_battle(e.base) && e.slot < first).map(|e| e.slot / rows).max().unwrap() { continue; }
            assert!(core.restore(&menu));
            (0..turns).for_each(|_| press(&mut core, pad::R));
            (0..if kind.is_deluxe() { row % 5 } else { row }).for_each(|_| press(&mut core, pad::DOWN));
            if kind.is_deluxe() && row >= 5 { press(&mut core, pad::RIGHT); }
            press(&mut core, pad::B);
            run(&mut core, [0, 0], 120);
            let t = at(true, slot);
            assert_eq!(now(&core), t, "{what}");
            // Yes, then the battle
            press(&mut core, pad::B);
            for i in 0..900 {
                core.run([0, 0], false);
                if i > 100 && core.peek(0x36) == 14 { break; }
            }
            assert_eq!((core.peek(0x36), now(&core)), (14, t), "{what}: in battle");
            map_is(&core, &level(t), &what);
        }
        if island.is_some() {
            // Koopa Island is still the eleventh.
            assert!(core.restore(&menu));
            press(&mut core, pad::RIGHT);
            (0..5).for_each(|_| press(&mut core, pad::DOWN));
            press(&mut core, pad::B);
            run(&mut core, [0, 0], 120);
            assert_eq!((now(&core), core.peek(0xbee)), ((23, 0), 0x49), "{kind:?}: Koopa Island");
        }
    }
}

#[test]
fn moved_original_us() {
    moved_are_played(Kind::OriginalUs);
}
#[test]
fn moved_original_eu() {
    moved_are_played(Kind::OriginalEu);
}
#[test]
fn moved_deluxe_us() {
    moved_are_played(Kind::DeluxeUs);
}
#[test]
fn moved_deluxe_eu() {
    moved_are_played(Kind::DeluxeEu);
}
