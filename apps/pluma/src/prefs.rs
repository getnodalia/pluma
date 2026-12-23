use pluma_ui_egui::saved_prefs::{merge_changes, prefs_value, same_lasting};

use super::{PlumaApp, fileio, prefs_dir};

/// Where UI preferences live: ~/Library/Application Support/Pluma (macOS),
/// %APPDATA%\Pluma (Windows), $XDG_CONFIG_HOME or ~/.config/pluma (Linux).
pub(crate) fn prefs_path() -> Option<std::path::PathBuf> {
    prefs_dir::prefs_path_for("Pluma", "pluma")
}

/// The same place under the project's former name (DrawCraft): read once if there are no
/// Pluma preferences yet, so settings survive the rename.
fn legacy_prefs_path() -> Option<std::path::PathBuf> {
    prefs_dir::prefs_path_for("DrawCraft", "drawcraft")
}

/// Where the log files live: `logs` in the preferences folder (see `logging`).
pub(crate) fn log_dir() -> Option<std::path::PathBuf> {
    Some(prefs_path()?.parent()?.join("logs"))
}

/// Runs without preferences (`PLUMA_NO_PREFS`, agents' test runs) neither read nor write them.
pub(crate) fn prefs_enabled() -> bool {
    std::env::var_os("PLUMA_NO_PREFS").is_none()
}

/// The saved UI preferences, read before the window opens (they hold its size and position).
/// A file read only in part, or with layouts converted from an older version, is copied beside
/// itself before anything saves over it.
pub(crate) fn read_prefs() -> Option<pluma_ui_egui::UiState> {
    if !prefs_enabled() {
        return None;
    }
    if let Some(p) = prefs_path()
        && let Ok(bytes) = std::fs::read(&p)
    {
        let read = pluma_ui_egui::UiState::read_preferences(&bytes);
        if read.as_ref().is_none_or(|read| !read.intact) {
            keep_prefs_copy(&p, &bytes, "ui.unreadable");
        }
        if read.as_ref().is_some_and(|read| read.converted) {
            keep_prefs_copy(&p, &bytes, "ui.before-layout-migration");
        }
        return read.map(|read| read.ui);
    }
    let bytes = legacy_prefs_path().and_then(|p| std::fs::read(p).ok())?;
    decode_saved_prefs(&bytes)
}

/// Saved preferences, with what this version cannot read of their docking data dropped and
/// older layouts converted (`pluma_ui_egui::layout_migration`).
pub(crate) fn decode_saved_prefs(bytes: &[u8]) -> Option<pluma_ui_egui::UiState> {
    pluma_ui_egui::UiState::read_preferences(bytes).map(|read| read.ui)
}

/// Set when `ui.json` needed a copy kept ([`keep_prefs_copy`]) and none could be: the file is
/// then left as it is rather than overwritten.
pub(crate) static KEEP_UI_PREFS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Copy `ui.json` beside it as `<stem>.json` or the first free `<stem>-N.json`, before the next
/// save replaces it: `ui.unreadable` when it could not be read in full (a newer Pluma may
/// have written it), `ui.before-layout-migration` when its layouts were converted.
pub(crate) fn keep_prefs_copy(path: &std::path::Path, bytes: &[u8], stem: &str) {
    use std::io::Write as _;
    for n in 1..100u32 {
        let name = if n == 1 { format!("{stem}.json") } else { format!("{stem}-{n}.json") };
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        // The preferences hold recent document paths: the copy is owner-only, whatever the umask.
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        match options.open(path.with_file_name(name)) {
            Ok(mut file) => {
                if file.write_all(bytes).is_ok() {
                    return;
                }
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => break,
        }
    }
    KEEP_UI_PREFS.store(true, std::sync::atomic::Ordering::Relaxed);
}

pub(crate) fn load_prefs(app: &mut PlumaApp, saved: Option<pluma_ui_egui::UiState>) {
    if !prefs_enabled() {
        return;
    }
    if let Some(ui) = saved {
        app.ui = ui.sanitized();
    }
    pluma_ui_egui::prefs_dialog::restore(app);
    // What this window started from: only what changes after it is this window's to save.
    set_saved_base(prefs_value(app).ok());
}

/// Save what this window changed since it last read or saved the preferences, merged into the
/// file as it is now ([`merge_changes`]): another Pluma window open at the same time, which
/// read the file before this one saved, then keeps this window's changes when it saves or quits
/// (#4625). Nothing is written when nothing changed.
pub(crate) fn save_prefs(app: &PlumaApp) {
    if !prefs_enabled() || KEEP_UI_PREFS.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let Some(p) = prefs_path() else { return };
    let Ok(mine) = prefs_value(app) else { return };
    let base = saved_base();
    if base.as_ref().is_some_and(|b| same_lasting(b, &mine)) {
        return;
    }
    // The file as another window may have saved it since (none, or unreadable: this one's own).
    let on_disk = std::fs::read(&p).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
    let merged = match (base.as_ref(), on_disk) {
        (Some(base), Some(on_disk)) => merge_changes(base, &mine, on_disk),
        _ => mine.clone(),
    };
    let _ = std::fs::create_dir_all(p.parent().unwrap_or(std::path::Path::new(".")));
    let Ok(bytes) = serde_json::to_vec_pretty(&merged) else { return };
    // Preferences are best effort: a failed write keeps the previous file, and the changes are
    // tried again on the next save.
    if fileio::write_atomic(&p, &bytes).is_ok() {
        set_saved_base(Some(mine));
    }
}

/// How often [`save_prefs_soon`] looks for changes to save.
const SAVE_EVERY: std::time::Duration = std::time::Duration::from_secs(2);

/// Save the preferences at most every [`SAVE_EVERY`] while the app runs, when something changed:
/// the workspace, panels, toolbars and the other UI settings kept only in the UI state were saved
/// only on quitting, so a session ended any other way (the window closed by the system, the
/// process ended or crashing) started the next one from the settings before it (#4625).
pub(crate) fn save_prefs_soon(app: &PlumaApp) {
    static LAST: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
    let Ok(mut last) = LAST.lock() else { return };
    if last.is_some_and(|t| t.elapsed() < SAVE_EVERY) {
        return;
    }
    *last = Some(std::time::Instant::now());
    drop(last);
    save_prefs(app);
}

/// The preferences as this window last read or saved them (`None`: not read yet).
static SAVED_BASE: std::sync::Mutex<Option<serde_json::Value>> = std::sync::Mutex::new(None);

fn saved_base() -> Option<serde_json::Value> {
    SAVED_BASE.lock().ok().and_then(|b| b.clone())
}

fn set_saved_base(value: Option<serde_json::Value>) {
    if let Ok(mut b) = SAVED_BASE.lock() {
        *b = value;
    }
}

/// The preferences file's contents: the UI state with the engine preferences.
#[cfg(test)]
pub(crate) fn prefs_bytes(app: &PlumaApp) -> serde_json::Result<Vec<u8>> {
    serde_json::to_vec_pretty(&prefs_value(app)?)
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    #[test]
    fn a_kept_preferences_copy_is_owner_only() {
        use std::os::unix::fs::PermissionsExt as _;
        let temp = tempfile::Builder::new().prefix("vc-prefs-copy-").tempdir().unwrap();
        let dir = temp.path();
        super::keep_prefs_copy(&dir.join("ui.json"), b"{}", "ui.unreadable");
        let mode = std::fs::metadata(dir.join("ui.unreadable.json")).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
}
