#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod app;
mod cli;
#[cfg(target_os = "linux")]
mod desktop;
mod ui;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(result) = cli::run(&args) {
        if let Err(e) = result {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    let smoke = args.iter().any(|a| a == "--smoke-test");
    let rom = args.into_iter().find(|a| !a.starts_with("--"));
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("SMK Editor")
            .with_app_id("smk-editor") // APP_ID of desktop.rs
            .with_icon(ui::window_icon())
            .with_inner_size([1440., 900.])
            .with_min_inner_size([1040., 640.]),
        ..Default::default()
    };
    let run = eframe::run_native("smk-editor", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, rom.map(Into::into), smoke)))));
    if let Err(e) = run {
        eprintln!("The window cannot be opened: {e}");
        std::process::exit(1);
    }
}
