use super::{PlumaApp, Tokens, Ui, json, vec2};
use nodalia_theme::creator::home;

/// The Home screen (`app.home`; with no document open, unless its preference is off). In the
/// Nodalia themes it is the Creator Home ([`creator_home`]); in the others, the creator suite's
/// rail (New file, Open…, Home, Learn and the links) beside Recent Files and a few presets.
pub(super) fn home(app: &mut PlumaApp, ui: &mut Ui, rect: egui::Rect) {
    let t = Tokens::get(ui.ctx());
    if t.nodalia {
        creator_home(app, ui, rect, &t);
        return;
    }
    let look = t.creator();
    let l = app.session.execute("help.links", &json!({})).unwrap_or_default();
    let (website, github) = (l["website"].as_str().unwrap_or("").to_string(), l["github"].as_str().unwrap_or("").to_string());
    let links = [home::Link { icon: "globe", label: tl!("Website"), url: &website }, home::Link { icon: "code", label: tl!("GitHub"), url: &github }];
    let rail = home::Rail { new_file: tl!("New file"), open: tl!("Open…"), home: tl!("Home"), learn: Some(tl!("Learn")), links: &links };
    let mark = |p: &egui::Painter, r: egui::Rect| crate::brand::paint_mark_on(p, r);
    let mut recent_pick = None;
    let picked = home::view(ui, &look, rect, "Pluma", &mark, &rail, |ui| {
        recent_pick = recent(app, ui, &look);
        ui.add_space(30.0);
        templates(app, ui, &look);
        ui.add_space(30.0);
        presets(app, ui, &look);
    });
    match picked {
        Some(home::Pick::NewFile) => {
            app.run("file.newDialog", json!({})).ok();
        }
        Some(home::Pick::Open) => {
            app.run("file.open", json!({})).ok();
        }
        // Home is the screen showing; with documents open it goes back to them.
        Some(home::Pick::Home) if !app.session.documents().is_empty() => app.ui.home = None,
        Some(home::Pick::Learn | home::Pick::Link(0)) => app.open_link("help.website"),
        Some(home::Pick::Link(_)) => app.open_link("help.github"),
        _ => {}
    }
    let files: Vec<String> = crate::io::recent_files(app).iter().take(SHOWN).cloned().collect();
    match recent_pick {
        Some(home::RecentPick::Open(i)) => {
            if let Some(path) = files.get(i) {
                // A failure is reported to the user there.
                let _ = crate::io::open_reporting(app, path);
            }
        }
        Some(home::RecentPick::Remove(i)) => {
            if let Some(path) = files.get(i) {
                app.ui.recent_files.retain(|p| p != path);
            }
        }
        Some(home::RecentPick::Clear) => {
            app.run("file.clearRecent", json!({})).ok();
        }
        Some(home::RecentPick::OpenDialog) => {
            app.run("file.open", json!({})).ok();
        }
        None => {}
    }
}

/// The blank sheets the Creator Home starts from: presets of File › New, by their name there, and
/// the short name on the sheet, whose size is written under it.
const HOME_SHEETS: [(&str, &str); 5] =
    [("A4", "A4"), ("Letter", "Letter"), ("Web 1920×1080", "Web"), ("Social Square Post 1080×1080", "Square"), ("Phone 390×844", "Mobile")];

/// A sheet's size (`width` and `height` are in points) in the unit its preset shows: pixels, or
/// Preferences › Units › General. Points and pixels read as whole numbers (A4 is 595 × 842 pt,
/// not 595.276), other units with up to two decimals (210 × 297 mm, 8.5 × 11 in).
fn sheet_size(width: f64, height: f64, unit: pluma_doc::Unit) -> String {
    use pluma_doc::Unit;
    let side = |points: f64| {
        let value = unit.from_pt(points);
        if matches!(unit, Unit::Points | Unit::Pixels) {
            return format!("{value:.0}");
        }
        format!("{value:.2}").trim_end_matches('0').trim_end_matches('.').to_owned()
    };
    format!("{} × {} {}", side(width), side(height), unit.suffix())
}

/// The shelves of the Creator Home's tray.
const RECENT_SHELF: usize = 0;
const TEMPLATE_SHELF: usize = 1;

/// The Creator Home (`nodalia_theme::creator_start`): the presets as blank sheets, and the recent
/// files and templates on a tray under them.
fn creator_home(app: &mut PlumaApp, ui: &mut Ui, rect: egui::Rect, t: &Tokens) {
    use nodalia_theme::creator_start as start;
    use pluma_engine::cmd::{gallery, newdoc};

    // All that Preferences keeps: the tray scrolls, and "See all" shows the whole list.
    let paths: Vec<String> = crate::io::recent_files(app).to_vec();
    // The paths are text, so their names are too.
    let names: Vec<&str> = paths.iter().map(|p| std::path::Path::new(p).file_name().and_then(|n| n.to_str()).unwrap_or(p)).collect();
    let thumbnails = app.session.prefs.show_recent_thumbnails;
    let remove = [tl!("Remove from Recent"), tl!("Clear Recent Files")];
    let recents: Vec<start::Work> = paths
        .iter()
        .zip(&names)
        .map(|(path, name)| start::Work {
            title: name,
            path,
            thumb: super::home_thumbs::get(ui.ctx(), path, thumbnails),
            menu: &remove,
            ..start::Work::default()
        })
        .collect();

    let mut state = std::mem::take(&mut app.home_start);
    let lang = gallery::language(&app.session);
    let sizes: Vec<String> = gallery::TEMPLATES.iter().map(|g| g.size_label()).collect();
    // Templates are drawn only once their shelf is on show.
    let on_show = state.shelf == TEMPLATE_SHELF;
    let templates: Vec<start::Work> = gallery::TEMPLATES
        .iter()
        .zip(&sizes)
        .map(|(g, size)| start::Work {
            title: g.name(lang),
            detail: size,
            thumb: if on_show { super::gallery_thumbs::get(ui.ctx(), g, lang) } else { None },
            size: Some(egui::vec2(g.width as f32, g.height as f32)),
            ..start::Work::default()
        })
        .collect();

    let presets: Vec<_> = HOME_SHEETS.iter().filter_map(|(name, short)| Some((newdoc::find(&app.session, name)?, *short))).collect();
    let details: Vec<String> = presets.iter().map(|(p, _)| sheet_size(p.width, p.height, p.units)).collect();
    let sheets: Vec<start::Sheet> = presets
        .iter()
        .zip(&details)
        .map(|((p, short), detail)| start::Sheet { name: tl!(short), detail, size: (p.width.round() as u32, p.height.round() as u32) })
        .collect();

    let words = start::words(crate::i18n::current().code());
    let shelves = [
        start::Shelf { title: "", works: &recents, empty: tl!("Drop an SVG, PDF or Pluma file anywhere to open it.") },
        start::Shelf { title: words.templates, works: &templates, empty: "" },
    ];
    let extras = [tl!("Learn")];
    let page = start::Home { words, kind: start::Kind::Drawing, sheets: &sheets, custom: true, shelves: &shelves, extras: &extras };
    let picked = start::view(ui, &home_style(t), nodalia_theme::Accent::Pluma, rect, &page, &mut state);
    app.home_start = state;

    match picked {
        Some(start::Pick::Sheet(i)) => {
            if let Some((p, _)) = presets.get(i) {
                app.run("file.new", json!({ "preset": p.name })).ok();
            }
        }
        Some(start::Pick::Custom) => {
            app.run("file.newDialog", json!({})).ok();
        }
        Some(start::Pick::Open) => {
            app.run("file.open", json!({})).ok();
        }
        Some(start::Pick::Extra(_)) => app.open_link("help.website"),
        Some(start::Pick::Work { shelf: RECENT_SHELF, index }) => {
            if let Some(path) = paths.get(index) {
                // A failure is reported to the user there.
                let _ = crate::io::open_reporting(app, path);
            }
        }
        Some(start::Pick::Work { index, .. }) => {
            if let Some(g) = gallery::TEMPLATES.get(index) {
                app.run("file.newFromGallery", json!({ "template": g.id })).ok();
            }
        }
        Some(start::Pick::Menu { index, item, .. }) => {
            if item == 0 {
                if let Some(path) = paths.get(index) {
                    app.ui.recent_files.retain(|p| p != path);
                }
            } else {
                app.run("file.clearRecent", json!({})).ok();
            }
        }
        None => {}
    }
}

/// The Home's colours and fonts: it sits in the window's panel, in its colour.
fn home_style(t: &Tokens) -> nodalia_theme::shell::Style {
    let mut colors = nodalia_theme::shell::Colors::new(t.dark, nodalia_theme::Accent::Pluma);
    colors.bg = nodalia_theme::Rgba::new(t.panel.r(), t.panel.g(), t.panel.b(), 255);
    let semibold = egui::FontFamily::Name(crate::theme::FONT_UI_SEMIBOLD.into());
    nodalia_theme::shell::Style::new(colors).strong_family(semibold.clone()).medium_family(semibold)
}

/// Recent files shown on the Home screen (#663): the first of File › Open Recent Files.
const SHOWN: usize = 11;

/// Recent Files, as cards or a list (`ui.home_recent_list`), each its thumbnail, name and folder.
fn recent(app: &mut PlumaApp, ui: &mut Ui, look: &nodalia_theme::creator::Look) -> Option<home::RecentPick> {
    let files: Vec<String> = crate::io::recent_files(app).iter().take(SHOWN).cloned().collect();
    let names: Vec<(String, String)> = files
        .iter()
        .map(|path| {
            let p = std::path::Path::new(path);
            let name = p.file_name().map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned());
            (name, p.parent().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default())
        })
        .collect();
    let thumbnails = app.session.prefs.show_recent_thumbnails;
    let list: Vec<home::Recent> = files
        .iter()
        .zip(&names)
        .map(|(path, (name, folder))| home::Recent { name, folder, path, thumb: super::home_thumbs::get(ui.ctx(), path, thumbnails) })
        .collect();
    let labels = home::RecentLabels {
        heading: tl!("Recent Files"),
        grid: tl!("Grid view"),
        list: tl!("List view"),
        remove: tl!("Remove from Recent"),
        clear: tl!("Clear Recent Files"),
        no_folder: tl!("On your computer"),
        drop: tl!("Drop an SVG, PDF or Pluma file anywhere to open it."),
        drop_icon: "file",
    };
    let mut grid = !app.ui.home_recent_list;
    let pick = home::recents(ui, look, &labels, &list, &mut grid);
    app.ui.home_recent_list = !grid;
    pick
}

/// A few of New Document's presets (`file.newPresets`), as its cards.
fn presets(app: &mut PlumaApp, ui: &mut Ui, look: &nodalia_theme::creator::Look) {
    home::section_heading(ui, look, tl!("Quickly start a new file"));
    ui.add_space(12.0);
    let presets = ["Letter", "A4", "Web 1920×1080", "Phone 390×844", "Postcard", "Social Square Post 1080×1080"];
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(14.0, 14.0);
        let cards: Vec<_> = presets.iter().filter_map(|name| pluma_engine::cmd::newdoc::find(&app.session, name)).collect();
        for s in cards {
            if crate::dialogs::preset_card(ui, &s, false).clicked() {
                app.run("file.new", json!({ "preset": s.name })).ok();
            }
        }
    });
}

/// How many of the Template Gallery's templates the Home screen shows before "Browse all".
const TEMPLATES_SHOWN: usize = 6;

/// The Template Gallery's first templates, as cards that wrap to the page's width, and a button
/// that opens the whole gallery.
fn templates(app: &mut PlumaApp, ui: &mut Ui, look: &nodalia_theme::creator::Look) {
    home::section_heading(ui, look, tl!("Start from a template"));
    ui.add_space(12.0);
    let lang = pluma_engine::cmd::gallery::language(&app.session);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(14.0, 14.0);
        for t in pluma_engine::cmd::gallery::TEMPLATES.iter().take(TEMPLATES_SHOWN) {
            if crate::dialogs::template_card(ui, t, lang, false).clicked() {
                app.run("file.newFromGallery", json!({ "template": t.id })).ok();
            }
        }
    });
    ui.add_space(12.0);
    if crate::widgets::flat_button_fit(ui, tl!("Browse all templates"), 0.0).clicked() {
        app.run("file.templateGallery", json!({})).ok();
    }
}
