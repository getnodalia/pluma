//! The loading banner: Pluma's icon beside Hokusai's *Great Wave* while the window
//! gets ready. The Nodalia apps share it (`nodalia-splash`).

use nodalia_splash::{Colors, Splash};
use pluma_ui_egui::theme::{Accent, Scheme, Tokens};
use pluma_ui_egui::{UiState, i18n};

const BACKDROP: &[u8] = include_bytes!("../../../assets/splash/pluma.jpg");
/// Who drew the picture, as the banner prints it.
const CREDIT: &str = "Katsushika Hokusai, ca. 1831";

/// The banner in the saved theme and language, or `None` when it was switched off.
pub fn banner(saved: Option<&UiState>) -> Option<Splash> {
    let pref = |key: &str| saved.and_then(|ui| ui.engine_prefs.get(key));
    let text = |key: &str| pref(key).and_then(serde_json::Value::as_str).unwrap_or_default();
    if pref("showLoadingBanner").and_then(serde_json::Value::as_bool) == Some(false) {
        return None;
    }
    let scheme = Scheme::parse(text("uiColorScheme")).unwrap_or_default();
    let accent = Accent::parse(text("uiAccent")).unwrap_or_default();
    let t = Tokens::for_scheme(scheme, saved.map(|ui| ui.brightness).unwrap_or_default(), accent);
    let colors = Colors::new(t.app_bar, t.panel, t.text, t.text_dim, t.accent, t.divider);
    let icon = crate::titlebar::app_icon().picture(256);
    let mut splash = Splash::new("Pluma", env!("CARGO_PKG_VERSION"), colors)
        .with_status(i18n::tr(i18n::Lang::from_pref(text("interfaceLanguage")), "Starting…"))
        .with_backdrop_jpeg(BACKDROP)
        .with_credit(CREDIT);
    if icon.width > 0 && icon.height > 0 {
        splash = splash.with_icon_rgba(icon.rgba, icon.width, icon.height);
    }
    splash = splash.with_home(
        crate::prefs::prefs_path().and_then(|p| Some(p.parent()?.to_path_buf())),
        &["ui.json"],
        i18n::Lang::from_pref(text("interfaceLanguage")).code(),
    );
    // Preferences: keep the banner at least this long.
    if let Some(seconds) = text("loadingBannerStay").parse::<u64>().ok().filter(|s| *s > 0) {
        splash = splash.with_min_visible(std::time::Duration::from_secs(seconds.min(10)));
    }
    Some(splash)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_banner_shows_until_it_is_switched_off() {
        assert!(banner(None).is_some());
        let mut ui = UiState::default();
        assert!(banner(Some(&ui)).is_some());
        ui.engine_prefs = serde_json::json!({"showLoadingBanner": false});
        assert!(banner(Some(&ui)).is_none());
    }
}
