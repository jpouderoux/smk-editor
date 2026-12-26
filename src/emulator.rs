//! Runs a game in a libretro core: a library loaded when needed, never linked to the program.
use libloading::Library;
use std::cell::RefCell;
use std::ffi::{CString, c_char, c_uint, c_void};
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// Buttons of a pad, one bit each.
pub mod pad {
    pub const B: u16 = 1 << 0;
    pub const Y: u16 = 1 << 1;
    pub const SELECT: u16 = 1 << 2;
    pub const START: u16 = 1 << 3;
    pub const UP: u16 = 1 << 4;
    pub const DOWN: u16 = 1 << 5;
    pub const LEFT: u16 = 1 << 6;
    pub const RIGHT: u16 = 1 << 7;
    pub const A: u16 = 1 << 8;
    pub const X: u16 = 1 << 9;
    pub const L: u16 = 1 << 10;
    pub const R: u16 = 1 << 11;
}

/// Picture made by the game.
#[derive(Clone, Default)]
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<[u8; 3]>,
}

/// What the core and its callbacks exchange. A core runs in one thread only.
#[derive(Default)]
struct Io {
    pads: [u16; 2],
    /// 0: 15 bits, 1: 32 bits, 2: 16 bits
    format: c_uint,
    skip_picture: bool,
    frame: Frame,
    sound: Vec<i16>,
    folder: CString,
}

thread_local! {
    static IO: RefCell<Io> = RefCell::default();
}

/// The cores keep their state in global variables: one game at a time.
static BUSY: AtomicBool = AtomicBool::new(false);

unsafe extern "C" fn environment(command: c_uint, data: *mut c_void) -> bool {
    if data.is_null() {
        return false;
    }
    // SAFETY: the type behind `data` is set by the libretro interface for each command.
    unsafe {
        match command & 0xffff {
            // Same picture as before allowed
            3 => *data.cast::<bool>() = true,
            // Folders of the system files and of the saves
            9 | 31 => *data.cast::<*const c_char>() = IO.with_borrow(|io| io.folder.as_ptr()),
            10 => {
                let format = *data.cast::<c_uint>();
                if format > 2 {
                    return false;
                }
                IO.with_borrow_mut(|io| io.format = format);
            }
            // Options: none changed
            17 => *data.cast::<bool>() = false,
            _ => return false,
        }
    }
    true
}

unsafe extern "C" fn video(data: *const c_void, width: c_uint, height: c_uint, pitch: usize) {
    IO.with_borrow_mut(|io| {
        if data.is_null() || io.skip_picture {
            return;
        }
        let (width, height) = (width as usize, height as usize);
        io.frame.width = width;
        io.frame.height = height;
        io.frame.pixels.clear();
        let wide = |v: u32, bits: u32| ((v << (8 - bits)) | (v >> (2 * bits - 8))) as u8;
        for y in 0..height {
            // SAFETY: the core gives `height` lines of `pitch` bytes.
            let line = unsafe { data.cast::<u8>().add(y * pitch) };
            for x in 0..width {
                let rgb = if io.format == 1 {
                    let c = unsafe { line.cast::<u32>().add(x).read_unaligned() };
                    [(c >> 16) as u8, (c >> 8) as u8, c as u8]
                } else {
                    let c = unsafe { line.cast::<u16>().add(x).read_unaligned() } as u32;
                    if io.format == 2 { [wide(c >> 11, 5), wide(c >> 5 & 63, 6), wide(c & 31, 5)] } else { [wide(c >> 10 & 31, 5), wide(c >> 5 & 31, 5), wide(c & 31, 5)] }
                };
                io.frame.pixels.push(rgb);
            }
        }
    });
}

unsafe extern "C" fn sample(left: i16, right: i16) {
    IO.with_borrow_mut(|io| io.sound.extend([left, right]));
}
unsafe extern "C" fn samples(data: *const i16, frames: usize) -> usize {
    if !data.is_null() {
        // SAFETY: the core gives `frames` pairs of samples.
        let new = unsafe { std::slice::from_raw_parts(data, 2 * frames) };
        IO.with_borrow_mut(|io| io.sound.extend_from_slice(new));
    }
    frames
}
unsafe extern "C" fn poll() {}
unsafe extern "C" fn input(port: c_uint, device: c_uint, _: c_uint, id: c_uint) -> i16 {
    let pads = IO.with_borrow(|io| io.pads);
    match (pads.get(port as usize), device & 0xff, id) {
        (Some(p), 1, 0..=15) => (p >> id & 1) as i16,
        // All the buttons at once
        (Some(p), 1, 256) => *p as i16,
        _ => 0,
    }
}

#[repr(C)]
struct GameInfo {
    path: *const c_char,
    data: *const c_void,
    size: usize,
    meta: *const c_char,
}
#[repr(C)]
#[derive(Default)]
struct AvInfo {
    /// Width and height, then their maximum
    size: [c_uint; 4],
    aspect: f32,
    fps: f64,
    sample_rate: f64,
}

const RAM: c_uint = 2;
const RAM_SIZE: usize = 0x20000;

pub struct Core {
    run: unsafe extern "C" fn(),
    memory: unsafe extern "C" fn(c_uint) -> *mut c_void,
    state_size: unsafe extern "C" fn() -> usize,
    state_save: unsafe extern "C" fn(*mut c_void, usize) -> bool,
    state_load: unsafe extern "C" fn(*const c_void, usize) -> bool,
    unload: unsafe extern "C" fn(),
    deinit: unsafe extern "C" fn(),
    pub fps: f64,
    pub sample_rate: f64,
    game_loaded: bool,
    // Kept for the core, which may read them at any time
    _rom: Vec<u8>,
    _path: CString,
    // Closed after everything else
    _library: Library,
    _one_thread: PhantomData<*const ()>,
}

struct Busy;
impl Drop for Busy {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::Release);
    }
}

impl Core {
    pub fn start(library: &Path, rom: Vec<u8>) -> Result<Core, String> {
        if BUSY.swap(true, Ordering::Acquire) {
            return Err("A game is already running.".into());
        }
        let busy = Busy;
        let fail = |e: libloading::Error| format!("{} is not a usable emulator core: {e}", library.display());
        IO.set(Io { folder: CString::new(std::env::temp_dir().to_string_lossy().as_bytes()).unwrap_or_default(), ..Io::default() });
        // SAFETY: a libretro core, whose interface is fixed. Every pointer given to it lives as long as the core.
        unsafe {
            let l = Library::new(library).map_err(fail)?;
            macro_rules! function {
                ($name:literal, $type:ty) => {
                    *l.get::<$type>(concat!($name, "\0").as_bytes()).map_err(fail)?
                };
            }
            let version = function!("retro_api_version", unsafe extern "C" fn() -> c_uint);
            if version() != 1 {
                return Err(format!("{}: unknown version of the libretro interface", library.display()));
            }
            function!("retro_set_environment", unsafe extern "C" fn(unsafe extern "C" fn(c_uint, *mut c_void) -> bool))(environment);
            function!("retro_set_video_refresh", unsafe extern "C" fn(unsafe extern "C" fn(*const c_void, c_uint, c_uint, usize)))(video);
            function!("retro_set_audio_sample", unsafe extern "C" fn(unsafe extern "C" fn(i16, i16)))(sample);
            function!("retro_set_audio_sample_batch", unsafe extern "C" fn(unsafe extern "C" fn(*const i16, usize) -> usize))(samples);
            function!("retro_set_input_poll", unsafe extern "C" fn(unsafe extern "C" fn()))(poll);
            function!("retro_set_input_state", unsafe extern "C" fn(unsafe extern "C" fn(c_uint, c_uint, c_uint, c_uint) -> i16))(input);
            let init = function!("retro_init", unsafe extern "C" fn());
            let load = function!("retro_load_game", unsafe extern "C" fn(*const GameInfo) -> bool);
            let av_info = function!("retro_get_system_av_info", unsafe extern "C" fn(*mut AvInfo));
            let device = function!("retro_set_controller_port_device", unsafe extern "C" fn(c_uint, c_uint));
            let mut core = Core {
                run: function!("retro_run", unsafe extern "C" fn()),
                memory: function!("retro_get_memory_data", unsafe extern "C" fn(c_uint) -> *mut c_void),
                state_size: function!("retro_serialize_size", unsafe extern "C" fn() -> usize),
                state_save: function!("retro_serialize", unsafe extern "C" fn(*mut c_void, usize) -> bool),
                state_load: function!("retro_unserialize", unsafe extern "C" fn(*const c_void, usize) -> bool),
                unload: function!("retro_unload_game", unsafe extern "C" fn()),
                deinit: function!("retro_deinit", unsafe extern "C" fn()),
                fps: 60.0,
                sample_rate: 32000.0,
                game_loaded: false,
                _rom: rom,
                _path: CString::from(c"track.sfc"),
                _library: l,
                _one_thread: PhantomData,
            };
            // From now on, dropping the core ends it.
            std::mem::forget(busy);
            init();
            let game = GameInfo { path: core._path.as_ptr(), data: core._rom.as_ptr().cast(), size: core._rom.len(), meta: std::ptr::null() };
            if !load(&game) {
                return Err("The emulator refuses this game.".into());
            }
            core.game_loaded = true;
            if (core.memory)(RAM).is_null() {
                return Err(format!("{} does not give access to the memory of the game: use another core.", library.display()));
            }
            device(0, 1);
            device(1, 1);
            let mut info = AvInfo::default();
            av_info(&mut info);
            (core.fps, core.sample_rate) = (info.fps.clamp(40.0, 70.0), info.sample_rate.clamp(8000.0, 200_000.0));
            Ok(core)
        }
    }

    /// One picture of the game. The sound accumulates until `take_sound`.
    pub fn run(&mut self, pads: [u16; 2], picture: bool) {
        IO.with_borrow_mut(|io| (io.pads, io.skip_picture) = (pads, !picture));
        // SAFETY: a game is loaded.
        unsafe { (self.run)() }
    }
    pub fn frame(&self) -> Frame {
        IO.with_borrow(|io| io.frame.clone())
    }
    pub fn take_sound(&mut self) -> Vec<i16> {
        IO.with_borrow_mut(|io| std::mem::take(&mut io.sound))
    }
    pub fn peek(&self, at: usize) -> u8 {
        assert!(at < RAM_SIZE);
        // SAFETY: checked at the start, the work RAM has 128 KiB.
        unsafe { *(self.memory)(RAM).cast::<u8>().add(at) }
    }
    pub fn poke(&mut self, at: usize, v: u8) {
        assert!(at < RAM_SIZE);
        // SAFETY: as above
        unsafe { *(self.memory)(RAM).cast::<u8>().add(at) = v }
    }
    pub fn save(&self) -> Option<Vec<u8>> {
        // SAFETY: the buffer has the size asked for.
        unsafe {
            let mut out = vec![0; (self.state_size)()];
            (self.state_save)(out.as_mut_ptr().cast(), out.len()).then_some(out)
        }
    }
    pub fn restore(&mut self, state: &[u8]) -> bool {
        // SAFETY: the core only reads the buffer.
        unsafe { (self.state_load)(state.as_ptr().cast(), state.len()) }
    }
}

impl Drop for Core {
    fn drop(&mut self) {
        // SAFETY: ends what `start` did, in the reverse order. The library is closed afterwards.
        unsafe {
            if self.game_loaded {
                (self.unload)();
            }
            (self.deinit)();
        }
        BUSY.store(false, Ordering::Release);
    }
}

/// Cores known to work, the best first.
const NAMES: [&str; 6] = ["snes9x2010", "snes9x", "bsnes_mercury_performance", "bsnes_mercury_balanced", "snes9x2005_plus", "bsnes_hd_beta"];

/// Look for a core: SMK_CORE, next to the program, then in the folders of RetroArch.
pub fn find() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("SMK_CORE").map(PathBuf::from) {
        return p.is_file().then_some(p);
    }
    let mut folders = Vec::new();
    if let Some(d) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) {
        folders.extend([d.join("cores"), d]);
    }
    let from = |variable: &str, rest: &str| std::env::var_os(variable).map(|d| PathBuf::from(d).join(rest));
    if cfg!(windows) {
        folders.extend(from("APPDATA", "RetroArch/cores"));
        folders.extend(["C:/RetroArch-Win64/cores", "C:/RetroArch/cores"].map(PathBuf::from));
    } else {
        folders.extend(from("HOME", ".config/retroarch/cores"));
        folders.extend(from("HOME", ".var/app/org.libretro.RetroArch/config/retroarch/cores"));
        folders.extend(["/usr/lib/x86_64-linux-gnu/libretro", "/usr/lib64/libretro", "/usr/lib/libretro"].map(PathBuf::from));
    }
    let files = folders.iter().flat_map(|d| NAMES.map(|n| d.join(format!("{n}_libretro.{}", std::env::consts::DLL_EXTENSION))));
    files.into_iter().find(|p| p.is_file())
}
