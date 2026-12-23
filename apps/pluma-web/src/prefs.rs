//! The preferences on the web: the browser's local storage, shared by the site's tabs, where the
//! desktop app has its preferences file. Read before the first frame and saved while the app runs,
//! since a tab can close without asking.

use std::time::Duration;

use pluma_ui_egui::saved_prefs::{merge_changes, prefs_value, same_lasting};
use pluma_ui_egui::{PlumaApp, UiState};
use serde_json::Value;

/// Beside the recovery copies (`pluma-recovery/…`), never among them.
const KEY: &str = "pluma-preferences";

/// Preferences this version could not read in full (a newer Pluma may have written them), kept
/// before a save replaces them.
const UNREADABLE_KEY: &str = "pluma-preferences.unreadable";

/// How often the preferences are compared with the saved ones: a session holds many settings.
const SAVE_EVERY: Duration = Duration::from_secs(2);

/// Where the preferences are kept: the browser's storage, or a map in the tests.
pub(crate) trait Store {
    fn get(&self, key: &str) -> Option<String>;
    /// Whether it was kept: storage can be full or turned off.
    fn set(&self, key: &str, value: &str) -> bool;
}

/// The saved preferences and when they were last compared.
#[derive(Default)]
pub(crate) struct Prefs {
    /// As this tab last read or saved them: only what changed since is this tab's to save.
    base: Option<Value>,
    /// When [`Self::save_soon`] last looked (egui time, s).
    looked: Option<f64>,
}

impl Prefs {
    /// Put the saved preferences in `app`.
    pub(crate) fn load(&mut self, app: &mut PlumaApp, store: &impl Store) {
        if let Some(text) = store.get(KEY) {
            let read = UiState::read_preferences(text.as_bytes());
            if read.as_ref().is_none_or(|read| !read.intact) && !store.set(UNREADABLE_KEY, &text) {
                log::warn!("pluma-web: couldn't keep a copy of preferences this version can't read");
            }
            if let Some(read) = read {
                app.ui = read.ui.sanitized();
            }
        }
        pluma_ui_egui::prefs_dialog::restore(app);
        self.base = prefs_value(app).ok();
    }

    /// Save what this tab changed, over what another tab may have saved since. Returns whether
    /// something was written.
    pub(crate) fn save(&mut self, app: &PlumaApp, store: &impl Store) -> bool {
        let Ok(mine) = prefs_value(app) else { return false };
        if self.base.as_ref().is_some_and(|b| same_lasting(b, &mine)) {
            return false;
        }
        let saved = store.get(KEY).and_then(|t| serde_json::from_str::<Value>(&t).ok());
        let merged = match (self.base.as_ref(), saved) {
            (Some(base), Some(saved)) => merge_changes(base, &mine, saved),
            _ => mine.clone(),
        };
        // A failed write keeps the earlier preferences; the changes are tried again on the next save.
        let kept = store.set(KEY, &merged.to_string());
        if kept {
            self.base = Some(mine);
        }
        kept
    }

    /// [`Self::save`] at most every [`SAVE_EVERY`], at once when Preferences were confirmed. When
    /// it is too soon, returns how long to wait: an idle page draws no frame to look again in.
    pub(crate) fn save_soon(&mut self, app: &mut PlumaApp, store: &impl Store, now: f64) -> Option<Duration> {
        let confirmed = app.take_prefs_changed();
        let since = self.looked.map(|t| now - t).filter(|s| *s >= 0.0);
        if !confirmed && let Some(left) = since.and_then(|s| SAVE_EVERY.checked_sub(Duration::try_from_secs_f64(s).ok()?)).filter(|d| !d.is_zero()) {
            return Some(left);
        }
        self.looked = Some(now);
        self.save(app, store);
        None
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::HashMap;

    use pluma_engine::Session;
    use pluma_ui_egui::Services;

    use super::*;

    #[derive(Default)]
    struct Map {
        kept: RefCell<HashMap<String, String>>,
        full: bool,
    }

    impl Store for Map {
        fn get(&self, key: &str) -> Option<String> {
            self.kept.borrow().get(key).cloned()
        }
        fn set(&self, key: &str, value: &str) -> bool {
            if !self.full {
                self.kept.borrow_mut().insert(key.into(), value.into());
            }
            !self.full
        }
    }

    fn start(store: &Map) -> (PlumaApp, Prefs) {
        let mut app = PlumaApp::new(Session::new(), Services::default());
        let mut prefs = Prefs::default();
        prefs.load(&mut app, store);
        (app, prefs)
    }

    #[test]
    fn a_setting_is_there_on_the_next_visit() {
        let store = Map::default();
        let (mut app, mut prefs) = start(&store);
        assert!(!prefs.save(&app, &store), "nothing changed, nothing written");
        app.session.prefs.autosave_interval = 7;
        app.ui.status_bar = !app.ui.status_bar;
        let bar = app.ui.status_bar;
        assert!(prefs.save(&app, &store));
        assert!(!prefs.save(&app, &store), "saved once");
        let (app, _) = start(&store);
        assert_eq!((app.session.prefs.autosave_interval, app.ui.status_bar), (7, bar));
    }

    #[test]
    fn two_tabs_keep_each_others_settings() {
        let store = Map::default();
        let ((mut a, mut pa), (mut b, mut pb)) = (start(&store), start(&store));
        a.session.prefs.autosave_interval = 7;
        assert!(pa.save(&a, &store));
        b.ui.status_bar = !b.ui.status_bar;
        let bar = b.ui.status_bar;
        assert!(pb.save(&b, &store));
        let (app, _) = start(&store);
        assert_eq!((app.session.prefs.autosave_interval, app.ui.status_bar), (7, bar));
    }

    #[test]
    fn preferences_that_cannot_be_read_are_kept_aside() {
        let store = Map::default();
        store.set(KEY, "{not json");
        let _ = start(&store);
        assert_eq!(store.get(UNREADABLE_KEY).as_deref(), Some("{not json"));
    }

    #[test]
    fn full_storage_is_tried_again() {
        let mut store = Map { full: true, ..Map::default() };
        let (mut app, mut prefs) = start(&store);
        app.session.prefs.autosave_interval = 7;
        assert!(!prefs.save(&app, &store));
        store.full = false;
        assert!(prefs.save(&app, &store));
    }

    #[test]
    fn a_look_too_soon_says_when_to_come_back() {
        let store = Map::default();
        let (mut app, mut prefs) = start(&store);
        assert_eq!(prefs.save_soon(&mut app, &store, 10.0), None);
        app.session.prefs.autosave_interval = 7;
        assert_eq!(prefs.save_soon(&mut app, &store, 11.5), Some(Duration::from_millis(500)));
        assert!(store.get(KEY).is_none());
        assert_eq!(prefs.save_soon(&mut app, &store, 12.0), None);
        assert!(store.get(KEY).is_some());
    }
}
