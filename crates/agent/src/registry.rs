//! Pluma's commands as an agent finds and runs them, and what of them stays with the person.

use nodalia_assistant::commands::{Command, Commands};
use pluma_engine::script::refused_to_scripts;
use serde_json::Value;

use crate::Editor;

/// A batch in Pluma's own commands.
pub const EXAMPLE: &str = r##"[{"command": "select.set", "params": {"ids": [4, 5]}}, {"command": "object.group", "params": {}}, {"command": "transparency.set", "params": {"opacity": 80}}]"##;

/// What stays with the person besides what a script may not run ([`refused_to_scripts`]): files,
/// exports, the clipboard, recorded actions, the window and undo. `*` at the end is a prefix.
const FORBIDDEN: &[&str] = &[
    "file.*",
    "action.*",
    "links.*",
    "clipboard.*",
    "command.*",
    "dataset.*",
    "variable.*",
    "webExport.*",
    "assets.export*",
    "edit.undo",
    "edit.redo",
    "edit.cut",
    "edit.copy*",
    "edit.paste*",
];

/// The `file.*` commands an agent may run: they make a document from nothing.
const MAKES: [&str; 3] = ["file.new", "file.newPresets", "file.newProfiles"];

/// Commands that open or switch documents: they run on their own, outside one undo step.
const SWITCHES: [&str; 2] = ["file.new", "document.activate"];

fn forbidden(id: &str) -> bool {
    if MAKES.contains(&id) {
        return false;
    }
    refused_to_scripts(id)
        || FORBIDDEN.iter().any(|f| match f.strip_suffix('*') {
            Some(prefix) => id.starts_with(prefix),
            None => id == *f,
        })
}

pub fn switches_document(id: &str) -> bool {
    SWITCHES.contains(&id)
}

/// The command ids a `run_command` or `run_commands` call names.
pub fn called_ids(input: &Value) -> Vec<String> {
    let id = |v: &Value| v.get("command").and_then(Value::as_str).map(str::to_string);
    let mut ids: Vec<String> = id(input).into_iter().collect();
    if let Some(Value::Array(steps)) = input.get("steps") {
        ids.extend(steps.iter().filter_map(id));
    }
    ids
}

impl Commands for Editor<'_> {
    fn commands(&mut self) -> Vec<Command> {
        pluma_engine::command_specs()
            .iter()
            .filter(|c| !forbidden(c.id))
            .map(|c| Command { id: c.id.into(), label: c.label.into(), place: c.menu.join(" › "), params: c.params.into(), aliases: Vec::new() })
            .collect()
    }

    fn allowed(&self, id: &str) -> Result<(), String> {
        if forbidden(id) {
            Err(format!(
                "`{id}` is not available to an agent: files, exports, the clipboard, recorded actions and settings are the person's to handle"
            ))
        } else {
            Ok(())
        }
    }

    fn run(&mut self, id: &str, params: &Value) -> Result<Value, String> {
        self.allowed(id)?;
        let params = if params.is_null() { serde_json::json!({}) } else { params.clone() };
        self.exec(id, params)
    }

    fn undo_depth(&mut self) -> usize {
        nodalia_assistant::Host::undo_depth(self)
    }

    fn undo(&mut self, steps: usize) -> Result<(), String> {
        nodalia_assistant::Host::undo(self, steps)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_and_settings_are_refused_and_drawing_is_not() {
        for id in ["file.save", "file.open", "file.place", "edit.undo", "script.run", "prefs.set", "command.batch", "clipboard.exportSvg"] {
            assert!(forbidden(id), "{id}");
        }
        for id in ["file.new", "shape.rectangle", "text.create", "paint.setFill", "object.group", "effect.apply"] {
            assert!(!forbidden(id), "{id}");
        }
    }

    #[test]
    fn every_named_command_exists() {
        let ids: Vec<&str> = pluma_engine::command_specs().iter().map(|c| c.id).collect();
        let unknown: Vec<&str> = FORBIDDEN
            .iter()
            .chain(MAKES.iter())
            .chain(SWITCHES.iter())
            .copied()
            .filter(|f| match f.strip_suffix('*') {
                Some(p) => !ids.iter().any(|i| i.starts_with(p)),
                None => !ids.contains(f),
            })
            .collect();
        assert!(unknown.is_empty(), "no such command: {unknown:?}");
    }
}
