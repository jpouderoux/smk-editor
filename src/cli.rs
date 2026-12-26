//! Commands for scripts and tests: the interface is not opened.
use smk_core::arena::Arena;
use smk_core::{battle, gallery};
use smk_core::rom::{Contents, Rom, ips};
use smk_core::theme;

const USAGE: &str = "smk-editor [ROM]                     open the editor
smk-editor render ROM TRACK OUT.png  picture of a track (number, or 'arena')
smk-editor koopa-island ROM OUT      add Koopa Island to a Deluxe ROM (OUT: .sfc or .ips)
smk-editor import ROM TRACK MAP.mkt OUT   replace the map of a track (OUT: .sfc or .ips)
smk-editor background ROM TRACK THEME OUT change its background (THEME: 0, 1, 2...)
smk-editor new-tracks ROM OUT        add the ready-made tracks, two cups (OUT: .sfc or .ips)
smk-editor new-arenas ROM OUT        add the ready-made battle arenas (OUT: .sfc or .ips)
smk-editor desktop-entry             Linux: add the program and its icon to the applications menu
smk-editor --version";

pub fn load(path: &std::path::Path) -> Result<Rom, String> {
    Rom::parse(std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?)
}

/// Refuse to write over the ROM that was opened, whatever the way it is spelled.
pub fn same_file(a: &std::path::Path, b: &std::path::Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// `None`: not a command, open the editor.
pub fn run(args: &[String]) -> Option<Result<(), String>> {
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    match a[..] {
        ["-h" | "--help"] => {
            println!("{USAGE}");
            Some(Ok(()))
        }
        ["-V" | "--version"] => {
            println!("SMK Editor {}", env!("CARGO_PKG_VERSION"));
            Some(Ok(()))
        }
        #[cfg(target_os = "linux")]
        ["desktop-entry"] => Some(crate::desktop::install()),
        ["render", rom, track, out] => Some(render(rom, track, out)),
        ["koopa-island", rom, out] => Some(koopa_island(rom, out)),
        ["import", rom, track, map, out] => Some(import(rom, track, map, out)),
        ["background", rom, track, theme, out] => Some(set_background(rom, track, theme, out)),
        ["new-tracks", rom, out] => Some(new_tracks(rom, out)),
        ["new-arenas", rom, out] => Some(new_arenas(rom, out)),
        ["new-tracks" | "new-arenas" | "background" | "import" | "render" | "koopa-island", ..] => Some(Err(USAGE.into())),
        _ => None,
    }
}

fn render(rom: &str, track: &str, out: &str) -> Result<(), String> {
    let rom = load(rom.as_ref())?;
    let level = if track == "arena" {
        rom.arena()?.ok_or("no additional arena in this ROM")?.level
    } else {
        let id = track.parse().ok().filter(|&t| t < rom.tables.tracks + rom.extras.len()).ok_or("unknown track number")?;
        rom.track(id)?
    };
    let th = theme::load(&rom, level.theme, level.background)?;
    let pixels = level.draw(&rom, &th, true).concat();
    image::save_buffer(out, &pixels, 1024, 1024, image::ColorType::Rgb8).map_err(|e| e.to_string())
}

/// Raw map, as exchanged with Epic Edit: 128 x 128 tiles, sometimes followed by the theme.
pub fn read_map(path: &std::path::Path) -> Result<Vec<u8>, String> {
    let mut map = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if map.len() != 16384 && map.len() != 16385 {
        return Err(format!("{} is not a track map (16384 bytes expected)", path.display()));
    }
    map.truncate(16384);
    Ok(map)
}

/// Write the new ROM, or the patch if the name ends with .ips.
pub fn save(source: &std::path::Path, rom: &Rom, new: Vec<u8>, out: &std::path::Path) -> Result<(), String> {
    if same_file(source, out) {
        return Err("Choose another file: the source ROM is never overwritten.".into());
    }
    let patch = out.extension().is_some_and(|e| e.eq_ignore_ascii_case("ips"));
    let bytes = if patch { ips(&rom.original, &new) } else { new };
    std::fs::write(out, bytes).map_err(|e| format!("{}: {e}", out.display()))
}

fn koopa_island(path: &str, out: &str) -> Result<(), String> {
    let rom = load(path.as_ref())?;
    let new = rom.export(&[], Some(&Arena::koopa_island()), &[])?;
    save(path.as_ref(), &rom, new, out.as_ref())
}

fn new_tracks(path: &str, out: &str) -> Result<(), String> {
    let rom = load(path.as_ref())?;
    if rom.extras.iter().any(|e| !rom.is_battle(e.base)) || !rom.landscapes.is_empty() {
        return Err("This ROM already has added tracks: use the editor.".into());
    }
    let (mut extras, landscapes) = gallery::all(&rom)?;
    extras.extend(rom.extras.iter().cloned());
    let arena = rom.arena()?;
    let new = rom.build(Contents { tracks: &[], arena: arena.as_ref(), skies: &[], extras: &extras, moved: &rom.moved, landscapes: &landscapes })?;
    save(path.as_ref(), &rom, new, out.as_ref())?;
    println!("{}", gallery::where_to_play(rom.kind));
    Ok(())
}

fn new_arenas(path: &str, out: &str) -> Result<(), String> {
    let rom = load(path.as_ref())?;
    if rom.extras.iter().any(|e| rom.is_battle(e.base)) {
        return Err("This ROM already has added arenas: use the editor.".into());
    }
    let (extras, landscapes) = battle::all(&rom)?;
    let arena = rom.arena()?;
    let new = rom.build(Contents { tracks: &[], arena: arena.as_ref(), skies: &[], extras: &extras, moved: &rom.moved, landscapes: &landscapes })?;
    save(path.as_ref(), &rom, new, out.as_ref())?;
    println!("{}", gallery::where_to_battle(rom.kind));
    Ok(())
}

fn import(path: &str, track: &str, map: &str, out: &str) -> Result<(), String> {
    let rom = load(path.as_ref())?;
    let id = track.parse().ok().filter(|&t| t < rom.tables.tracks + rom.extras.len()).ok_or("unknown track number")?;
    let mut level = rom.track(id)?;
    level.map = read_map(map.as_ref())?;
    let new = rom.export(&[(id, &level)], rom.arena()?.as_ref(), &[])?;
    save(path.as_ref(), &rom, new, out.as_ref())
}

fn set_background(path: &str, track: &str, theme: &str, out: &str) -> Result<(), String> {
    let rom = load(path.as_ref())?;
    let number = theme.parse::<u8>().ok().filter(|&t| (t as usize) < rom.tables.themes).ok_or("unknown theme number")?;
    let mut arena = rom.arena()?;
    let new = if track == "arena" {
        arena.as_mut().ok_or("no additional arena in this ROM")?.level.background = 2 * number;
        rom.export(&[], arena.as_ref(), &[])?
    } else {
        let id = track.parse().ok().filter(|&t| t < rom.tables.tracks + rom.extras.len()).ok_or("unknown track number")?;
        let mut level = rom.track(id)?;
        level.background = 2 * number;
        rom.export(&[(id, &level)], arena.as_ref(), &[])?
    };
    save(path.as_ref(), &rom, new, out.as_ref())
}
