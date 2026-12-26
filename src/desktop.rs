//! Linux: entry in the applications menu. On Wayland, the taskbar only shows the icon of a
//! program that has one: the window itself cannot give its icon.
use std::path::{Path, PathBuf};

/// Also the name of the entry and of the icon: the desktop finds them from the window.
pub const APP_ID: &str = "smk-editor";

/// The files of the entry and their contents, for the program at this place.
fn files(data: &Path, program: &str) -> Vec<(PathBuf, Vec<u8>)> {
    // Quoted argument, then escaped again as any text of the file; % starts a field code.
    let mut quoted = String::new();
    for c in program.chars() {
        match c {
            '"' | '`' | '$' => quoted.extend(['\\', '\\', c]),
            '\\' => quoted.push_str("\\\\\\\\"),
            '%' => quoted.push_str("%%"),
            c => quoted.push(c),
        }
    }
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName=SMK Editor\nGenericName=Track editor\n\
         Comment={}\nComment[fr]=Éditeur de circuits et d'arènes pour Super Mario Kart\n\
         Exec=\"{quoted}\" %f\nIcon={APP_ID}\nTerminal=false\nCategories=Development;\nStartupWMClass={APP_ID}\n",
        env!("CARGO_PKG_DESCRIPTION")
    );
    let icons = data.join("icons/hicolor");
    vec![
        (icons.join(format!("scalable/apps/{APP_ID}.svg")), include_bytes!("../assets/icon/smk-editor.svg").to_vec()),
        (icons.join(format!("256x256/apps/{APP_ID}.png")), crate::ui::ICON.to_vec()),
        (data.join(format!("applications/{APP_ID}.desktop")), entry.into_bytes()),
    ]
}

fn here() -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
    let absolute = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let data = absolute("XDG_DATA_HOME").or_else(|| Some(absolute("HOME")?.join(".local/share"))).ok_or("no home folder")?;
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(files(&data, program.to_str().ok_or("the path of the program is not plain text")?))
}

/// The entry is there, for this program at this place.
pub fn is_installed() -> bool {
    here().is_ok_and(|f| f.iter().all(|(path, data)| std::fs::read(path).is_ok_and(|d| d == *data)))
}

pub fn install() -> Result<(), String> {
    for (path, data) in here()? {
        let fail = |e: std::io::Error| format!("{}: {e}", path.display());
        std::fs::create_dir_all(path.parent().unwrap()).map_err(fail)?;
        std::fs::write(&path, data).map_err(fail)?;
    }
    Ok(())
}

#[test]
fn program_path_is_quoted() {
    let entry = files(Path::new("/d"), "/a b/50%/$x\\\"y").pop().unwrap();
    assert_eq!(entry.0, Path::new("/d/applications/smk-editor.desktop"));
    let text = String::from_utf8(entry.1).unwrap();
    assert!(text.contains(r#"Exec="/a b/50%%/\\$x\\\\\\"y" %f"#), "{text}");
}
