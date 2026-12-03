//! The Linux desktop's global menu: Pluma's menus handed to the shared `nodalia-global-menu`
//! exporter, which puts them in the desktop's top bar (Nodalia's). The menus come from
//! [`pluma_ui_egui::native_menu`] exactly as the in-window bar has them; this file only maps them.
//!
//! A window on Wayland has no global id, so only a registrar that pairs a menu with its window by
//! process can show it: Nodalix's. With any other registrar, none, or one that goes away, the
//! menus stay in (or come back to) the window ([`Backend::shown`]). Keys stay with the window: the
//! shortcuts run as they do without a global menu.

use std::collections::HashMap;

use nodalia_global_menu::{Action, Entry, GlobalMenu, Menu};
use pluma_ui_egui::native_menu::{self, Backend, Event, Item, MenuBar, Node};

/// What an item is called to the exporter: its command, params and menu label, so the id stays
/// the same while the bar changes around it.
fn id_of(item: &Item) -> String {
    format!("{}\u{1f}{}\u{1f}{}", item.command.unwrap_or_default(), item.params, item.source)
}

/// `nodes` as the exporter's entries; the items they run are collected by id into `items`.
fn entries(nodes: &[Node], items: &mut HashMap<String, Item>) -> Vec<Entry> {
    let mut out = Vec::new();
    for node in nodes {
        match node {
            Node::Item(it) => {
                let id = id_of(it);
                items.entry(id.clone()).or_insert_with(|| it.clone());
                // An item with no command yet can't be chosen.
                let mut action = Action::new(id, it.label.clone()).enabled(it.enabled && it.command.is_some());
                if let Some(on) = it.checked {
                    action = action.checked(on);
                }
                out.push(Entry::Action(action));
            }
            Node::Separator => out.push(Entry::Separator),
            // A section header is a disabled label.
            Node::Header(label) => out.push(Entry::Action(Action::new(format!("header\u{1f}{label}"), label.clone()).enabled(false))),
            Node::Submenu { label, children } => out.push(Entry::Submenu(Menu::new(label.clone(), entries(children, items)))),
            // AppKit's own items (Services, Zoom…) exist only in the Mac layout.
            Node::Standard(_) => {}
        }
    }
    out
}

/// The bar as the exporter takes it, and its items by id.
fn menus(bar: &MenuBar) -> (Vec<Menu>, HashMap<String, Item>) {
    let mut items = HashMap::new();
    let menus = bar.menus.iter().map(|menu| Menu::new(menu.title.clone(), entries(&menu.children, &mut items))).collect();
    (menus, items)
}

/// The global menu's [`Backend`].
struct LinuxMenu {
    exporter: GlobalMenu,
    items: HashMap<String, Item>,
}

impl Backend for LinuxMenu {
    fn sync(&mut self, bar: &MenuBar) {
        let (menus, items) = menus(bar);
        self.items = items;
        self.exporter.update(&menus);
    }

    fn drain(&mut self) -> Vec<Event> {
        self.exporter.take().into_iter().filter_map(|id| self.items.get(&id).cloned()).map(Event::Click).collect()
    }

    fn mac_style(&self) -> bool {
        false
    }

    fn shown(&self) -> bool {
        self.exporter.shown()
    }
}

/// Export the menus and register them with the desktop's registrar, now and whenever a registrar
/// appears. `None` (the menus stay in the window) off Wayland or without a session bus.
pub fn install(ctx: &egui::Context, app: &pluma_ui_egui::PlumaApp, wayland: bool) -> Option<native_menu::NativeMenu> {
    if !wayland {
        return None;
    }
    let (menus, items) = menus(&native_menu::layout(app, false).bar);
    let wake = ctx.clone();
    let Some(exporter) = GlobalMenu::start(&menus, move || wake.request_repaint()) else {
        log::info!("global menu: no session bus; the menus stay in the window");
        return None;
    };
    log::info!("global menu: exported; the desktop shows it when its registrar takes it");
    Some(native_menu::NativeMenu::new(Box::new(LinuxMenu { exporter, items })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use pluma_ui_egui::native_menu::{Menu as BarMenu, MenuRole};
    use serde_json::Value as Json;

    fn item(label: &str, command: Option<&'static str>) -> Node {
        Node::Item(Item { command, params: Json::Null, source: "x", label: label.into(), shortcut: None, enabled: true, checked: Some(false) })
    }

    fn bar() -> MenuBar {
        MenuBar {
            menus: vec![BarMenu {
                title: "File".into(),
                role: MenuRole::Normal,
                children: vec![
                    item("New_Doc", Some("file.new")),
                    Node::Separator,
                    Node::Header("Recent files".into()),
                    Node::Submenu { label: "Recent".into(), children: vec![item("a", Some("file.open")), item("Soon", None)] },
                ],
            }],
        }
    }

    #[test]
    fn the_bar_maps_with_checks_headers_submenus_and_unfinished_items_disabled() {
        let (menus, items) = menus(&bar());
        assert_eq!(menus.len(), 1);
        let first = menus.first().map(|m| m.entries.as_slice()).unwrap_or_default();
        assert!(matches!(first.first(), Some(Entry::Action(a)) if a.label == "New_Doc" && a.enabled && a.checked == Some(false)));
        assert!(matches!(first.get(1), Some(Entry::Separator)));
        assert!(matches!(first.get(2), Some(Entry::Action(a)) if a.label == "Recent files" && !a.enabled));
        let Some(Entry::Submenu(recent)) = first.get(3) else { panic!("Recent is a submenu") };
        assert!(matches!(recent.entries.get(1), Some(Entry::Action(a)) if !a.enabled), "no command, so it can't be chosen");
        assert_eq!(items.len(), 3);
    }

    #[test]
    fn an_item_is_found_again_by_the_id_the_top_bar_reports() {
        let (menus, items) = menus(&bar());
        let id = match menus.first().and_then(|m| m.entries.first()) {
            Some(Entry::Action(a)) => a.id.clone(),
            _ => String::new(),
        };
        assert_eq!(items.get(&id).and_then(|i| i.command), Some("file.new"));
    }
}
