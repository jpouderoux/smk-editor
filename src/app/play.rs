//! "Test track": the game runs in the window, straight on the track being edited.
use super::*;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use smk_core::emulator::{self, Core, pad};
use smk_core::rom::Kind;
use smk_core::test_drive::{self, Place};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[derive(Default)]
struct Shared {
    pads: AtomicU16,
    stop: AtomicBool,
    restart: AtomicBool,
    paused: AtomicBool,
    muted: AtomicBool,
    screen: Mutex<Screen>,
}
#[derive(Default)]
struct Screen {
    frame: emulator::Frame,
    /// Changes with each picture, 0: still in the menus.
    serial: u64,
    error: Option<String>,
}

pub struct Play {
    title: String,
    mode: &'static str,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    texture: Option<TextureHandle>,
    shown: u64,
    gamepads: Option<gilrs::Gilrs>,
}

impl Drop for Play {
    fn drop(&mut self) {
        self.shared.stop.store(true, Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

const KEYS: [(Key, u16); 12] = [
    (Key::ArrowUp, pad::UP),
    (Key::ArrowDown, pad::DOWN),
    (Key::ArrowLeft, pad::LEFT),
    (Key::ArrowRight, pad::RIGHT),
    (Key::X, pad::B),
    (Key::S, pad::Y),
    (Key::C, pad::A),
    (Key::D, pad::X),
    (Key::Space, pad::R),
    (Key::V, pad::L),
    (Key::Enter, pad::START),
    (Key::Backspace, pad::SELECT),
];
const ARROWS: &str = "\u{e058}  \u{e06c}";
const HELP: [(&str, &str); 7] = [(ARROWS, "steer"), ("X", "accelerate"), ("S", "brake"), ("Space", "jump, drift"), ("C", "use the item"), ("D", "look back"), ("Enter", "pause menu")];

fn gamepad(g: &mut gilrs::Gilrs) -> u16 {
    use gilrs::{Axis, Button};
    while g.next_event().is_some() {}
    let mut out = 0;
    for (_, p) in g.gamepads() {
        for (b, v) in [
            (Button::South, pad::B),
            (Button::West, pad::Y),
            (Button::East, pad::A),
            (Button::North, pad::X),
            (Button::LeftTrigger, pad::L),
            (Button::RightTrigger, pad::R),
            (Button::LeftTrigger2, pad::L),
            (Button::RightTrigger2, pad::R),
            (Button::Start, pad::START),
            (Button::Select, pad::SELECT),
            (Button::DPadUp, pad::UP),
            (Button::DPadDown, pad::DOWN),
            (Button::DPadLeft, pad::LEFT),
            (Button::DPadRight, pad::RIGHT),
        ] {
            if p.is_pressed(b) {
                out |= v;
            }
        }
        for (axis, less, more) in [(Axis::LeftStickX, pad::LEFT, pad::RIGHT), (Axis::LeftStickY, pad::DOWN, pad::UP)] {
            let v = p.value(axis);
            if v.abs() > 0.45 {
                out |= if v < 0.0 { less } else { more };
            }
        }
    }
    out
}

// ---- sound

/// Stereo samples waiting for the sound card, and where the reading is between two of them.
#[derive(Default)]
struct Sound {
    queue: VecDeque<[f32; 2]>,
    position: f64,
    last: [f32; 2],
}

struct Speaker {
    sound: Arc<Mutex<Sound>>,
    /// Samples kept in advance
    ahead: usize,
    _stream: cpal::Stream,
}

fn stream<T: SizedSample + FromSample<f32>>(device: &cpal::Device, config: cpal::StreamConfig, sound: Arc<Mutex<Sound>>, rate: f64, ahead: usize) -> Option<cpal::Stream> {
    let channels = config.channels as usize;
    let step = rate / config.sample_rate as f64;
    let write = move |out: &mut [T], _: &cpal::OutputCallbackInfo| {
        let Ok(mut s) = sound.lock() else { return };
        let s = &mut *s;
        // The clocks of the game and of the sound card differ a little: keep the queue half full.
        let step = step * (1.0 + (s.queue.len() as f64 / ahead as f64 - 1.0).clamp(-1.0, 1.0) * 0.005);
        for frame in out.chunks_mut(channels) {
            s.position += step;
            while s.position >= 1.0 {
                s.position -= 1.0;
                // Nothing left: fade out instead of clicking.
                s.last = s.queue.pop_front().unwrap_or(s.last.map(|v| v * 0.99));
            }
            let next = s.queue.front().copied().unwrap_or(s.last);
            let mix = |k: usize| s.last[k] + (next[k] - s.last[k]) * s.position as f32;
            let both = [mix(0), mix(1)];
            for (i, o) in frame.iter_mut().enumerate() {
                *o = T::from_sample(match (channels, i) {
                    (1, _) => (both[0] + both[1]) / 2.0,
                    (_, 0 | 1) => both[i],
                    _ => 0.0,
                });
            }
        }
    };
    let s = device.build_output_stream(config, write, |e| eprintln!("Sound: {e}"), None).ok()?;
    s.play().ok()?;
    Some(s)
}

/// Without a sound card, the game is silent.
fn speaker(rate: f64) -> Option<Speaker> {
    let device = cpal::default_host().default_output_device()?;
    let config = device.default_output_config().ok()?;
    let sound = Arc::new(Mutex::new(Sound::default()));
    let ahead = (rate * 0.06) as usize;
    let format = config.sample_format();
    let (c, s) = (config.config(), sound.clone());
    let stream = match format {
        SampleFormat::F32 => stream::<f32>(&device, c, s, rate, ahead),
        SampleFormat::I16 => stream::<i16>(&device, c, s, rate, ahead),
        SampleFormat::U16 => stream::<u16>(&device, c, s, rate, ahead),
        SampleFormat::I32 => stream::<i32>(&device, c, s, rate, ahead),
        SampleFormat::U8 => stream::<u8>(&device, c, s, rate, ahead),
        _ => None,
    }?;
    Some(Speaker { sound, ahead, _stream: stream })
}

// ---- game

fn game(library: &Path, rom: Vec<u8>, kind: Kind, place: Place, shared: &Shared, ctx: &egui::Context) -> Result<(), String> {
    let stop = || shared.stop.load(Relaxed);
    let mut core = Core::start(library, rom)?;
    match test_drive::go_to(&mut core, kind, place, &|| !stop()) {
        Err(_) if stop() => return Ok(()),
        r => r?,
    }
    let start = core.save();
    let speaker = speaker(core.sample_rate);
    let period = Duration::from_secs_f64(1.0 / core.fps);
    let mut next = Instant::now();
    while !stop() {
        if shared.restart.swap(false, Relaxed)
            && let Some(s) = &start
        {
            core.restore(s);
        }
        if !shared.paused.load(Relaxed) {
            core.run([shared.pads.load(Relaxed), 0], true);
            let samples = core.take_sound();
            if let Some(s) = &speaker
                && !shared.muted.load(Relaxed)
                && let Ok(mut sound) = s.sound.lock()
            {
                sound.queue.extend(samples.as_chunks::<2>().0.iter().map(|c| c.map(|v| v as f32 / 32768.0)));
                let late = sound.queue.len().saturating_sub(4 * s.ahead);
                sound.queue.drain(..late);
            }
            let mut screen = shared.screen.lock().unwrap();
            screen.frame = core.frame();
            screen.serial += 1;
            drop(screen);
            ctx.request_repaint();
        }
        next += period;
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        } else if now - next > Duration::from_millis(100) {
            next = now;
        }
    }
    Ok(())
}

/// File of the settings folder
pub(super) fn setting(name: &str) -> Option<PathBuf> {
    let dir = |v: &str| std::env::var_os(v).filter(|d| !d.is_empty()).map(PathBuf::from);
    let base = if cfg!(windows) { dir("APPDATA") } else { dir("XDG_CONFIG_HOME").or_else(|| Some(dir("HOME")?.join(".config"))) };
    Some(base?.join("smk-editor").join(name))
}
fn library() -> Option<PathBuf> {
    let chosen = setting("emulator.txt").and_then(|f| std::fs::read_to_string(f).ok()).map(|s| PathBuf::from(s.trim()));
    chosen.filter(|p| p.is_file()).or_else(emulator::find)
}

impl App {
    /// The game on the current track, with its unsaved changes.
    /// `prix`: with the computer karts (races only); kept for the next tests.
    pub(super) fn start_test(&mut self, prix: bool, ctx: &egui::Context) {
        self.prix = prix;
        let Some(p) = &mut self.project else { return };
        p.docs.values_mut().for_each(|d| d.end());
        let Some(library) = library() else {
            self.ask = Some(Ask::Emulator);
            return;
        };
        p.skies.values_mut().for_each(|s| s.end());
        // The background being drawn is always the one shown.
        let background = if self.tab == Tab::Backgrounds { self.sky.theme } else { p.docs[&self.current].now.level.background };
        let mut rom = match p.build(Some((self.current, background))) {
            Ok(r) => r,
            Err(e) => {
                self.error = Some(e);
                return;
            }
        };
        let place = match self.current {
            Id::Arena => Place::Arena,
            // The ROM to test holds this added track only.
            Id::Added(_) if p.is_added_arena(self.current) => Place::AddedArena { index: 0, base: p.base(self.current).unwrap_or(0) },
            Id::Added(_) => Place::Added { index: 0, base: p.base(self.current).unwrap_or(0), prix },
            Id::Track(n) if p.rom.is_battle(n) => Place::Battle(n),
            Id::Track(n) if prix => Place::GrandPrix(n),
            Id::Track(n) => Place::Race(n),
        };
        test_drive::prepare(&mut rom, p.rom.kind, place);
        let mode = match place {
            Place::Race(_) | Place::Added { prix: false, .. } => "Time trial: the game leaves out the items",
            Place::GrandPrix(_) | Place::Added { .. } => "Grand Prix, 100cc",
            _ => "Battle, player 2 does not move",
        };
        let shared = Arc::new(Shared::default());
        shared.muted.store(self.muted, Relaxed);
        let (kind, title) = (p.rom.kind, p.title(self.current));
        let (s, c) = (shared.clone(), ctx.clone());
        let thread = std::thread::spawn(move || {
            if let Err(e) = game(&library, rom, kind, place, &s, &c) {
                s.screen.lock().unwrap().error = Some(e);
                c.request_repaint();
            }
        });
        self.play = Some(Play { title, mode, shared, thread: Some(thread), texture: None, shown: 0, gamepads: gilrs::Gilrs::new().ok() });
    }

    pub(super) fn choose_emulator(&mut self, ctx: &egui::Context) {
        let ext = std::env::consts::DLL_EXTENSION;
        let Some(path) = rfd::FileDialog::new().set_title("Choose a libretro core for the Super Nintendo").add_filter("libretro core", &[ext]).pick_file() else { return };
        let saved = setting("emulator.txt").ok_or_else(|| "no settings folder".to_string()).and_then(|f| {
            std::fs::create_dir_all(f.parent().unwrap()).and_then(|()| std::fs::write(&f, path.to_string_lossy().as_bytes())).map_err(|e| format!("{}: {e}", f.display()))
        });
        match saved {
            Ok(()) => self.start_test(self.prix, ctx),
            Err(e) => self.error = Some(format!("This choice cannot be kept: {e}")),
        }
    }

    /// The whole window while testing.
    pub(super) fn play_view(&mut self, ctx: &egui::Context) {
        let Some(play) = &mut self.play else { return };
        let mut close = false;
        let blocked = self.error.is_some() || self.ask.is_some();
        if !blocked {
            let hit = |k: Key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, k));
            close = hit(Key::Escape);
            if hit(Key::F5) {
                play.shared.restart.store(true, Relaxed);
            }
            if hit(Key::P) {
                play.shared.paused.fetch_xor(true, Relaxed);
            }
        }
        let mut pads = ctx.input(|i| KEYS.iter().filter(|(k, _)| i.key_down(*k)).fold(0, |a, (_, b)| a | b));
        if let Some(g) = &mut play.gamepads {
            pads |= gamepad(g);
        }
        // Opposite directions at once confuse the game.
        for both in [pad::LEFT | pad::RIGHT, pad::UP | pad::DOWN] {
            if pads & both == both {
                pads &= !both;
            }
        }
        play.shared.pads.store(if blocked { 0 } else { pads }, Relaxed);

        let failed = {
            let mut screen = play.shared.screen.lock().unwrap();
            if screen.serial != play.shown {
                let f = &screen.frame;
                let img = ColorImage::new([f.width, f.height], f.pixels.iter().map(|c| Color32::from_rgb(c[0], c[1], c[2])).collect());
                match &mut play.texture {
                    Some(t) => t.set(img, TextureOptions::NEAREST),
                    None => play.texture = Some(ctx.load_texture("game", img, TextureOptions::NEAREST)),
                }
                play.shown = screen.serial;
            }
            screen.error.take()
        };
        let paused = play.shared.paused.load(Relaxed);

        let frame = Frame::new().fill(PANEL).inner_margin(Margin::symmetric(14, 9));
        egui::TopBottomPanel::top("test bar").frame(frame).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.set_height(32.0);
                ui.label(RichText::new(icon::GAME_CONTROLLER).size(22.0).color(ACCENT));
                ui.label(RichText::new(&play.title).font(look::title_font(19.0)).color(Color32::WHITE));
                ui.label(RichText::new(play.mode).size(12.5).color(MUTED));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let b = ui.add(look::primary(icon::ARROW_U_UP_LEFT, "Back to the editor").min_size(vec2(0.0, 32.0)));
                    close |= look::tip(b, "Back to the editor", "Esc", "").clicked();
                    let b = look::icon_button(ui, icon::ARROW_CLOCKWISE, "Restart", false, play.shown > 0, 32.0);
                    if look::tip(b, "Restart", "F5", "Back to the starting line.").clicked() {
                        play.shared.restart.store(true, Relaxed);
                    }
                    let b = look::icon_button(ui, if paused { icon::PLAY } else { icon::PAUSE }, "Pause", paused, true, 32.0);
                    if look::tip(b, "Pause", "P", "").clicked() {
                        play.shared.paused.store(!paused, Relaxed);
                    }
                    let b = look::icon_button(ui, if self.muted { icon::SPEAKER_SLASH } else { icon::SPEAKER_HIGH }, "Sound", false, true, 32.0);
                    if look::tip(b, "Sound", "", "").clicked() {
                        self.muted = !self.muted;
                        play.shared.muted.store(self.muted, Relaxed);
                    }
                });
            });
        });
        egui::TopBottomPanel::bottom("test keys").frame(frame).show_separator_line(false).show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (key, what) in HELP {
                    Frame::new().fill(RAISED).corner_radius(6).inner_margin(Margin::symmetric(8, 2)).show(ui, |ui| ui.label(RichText::new(key).size(12.5).color(ACCENT)));
                    ui.label(RichText::new(what).size(12.5).color(MUTED));
                    ui.add_space(8.0);
                }
                ui.label(RichText::new("or a gamepad").size(12.5).color(MUTED));
            });
        });
        egui::CentralPanel::default().frame(Frame::new().fill(look::BG)).show(ctx, |ui| {
            let view = ui.max_rect();
            let Some(t) = &play.texture else {
                let r = Rect::from_center_size(view.center(), vec2(240.0, 60.0));
                ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add(egui::Spinner::new().size(26.0).color(ACCENT));
                        ui.label(RichText::new("Starting the game...").color(MUTED));
                    });
                });
                return;
            };
            // 4:3, as on a television
            let room = view.shrink(12.0).size();
            let h = room.y.min(room.x * 3.0 / 4.0);
            let r = Rect::from_center_size(view.center(), vec2(h * 4.0 / 3.0, h));
            ui.painter().add(look::shadow().as_shape(r, egui::CornerRadius::ZERO));
            ui.painter().image(t.id(), r, Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), Color32::WHITE);
            if paused {
                ui.painter().rect_filled(r, 0.0, Color32::from_black_alpha(130));
                ui.painter().text(r.center(), Align2::CENTER_CENTER, icon::PAUSE, FontId::proportional(64.0), Color32::WHITE);
            }
        });
        if let Some(e) = failed {
            self.error = Some(e);
            close = true;
        }
        if close {
            self.play = None;
        }
        // A gamepad does not wake the window up.
        ctx.request_repaint_after(Duration::from_millis(16));
    }
}
