//! Shared shortcut catalogue and persistent assignments for every dispatcher client.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ShortcutInfo {
    pub id: String,
    pub label: String,
    pub default_binding: Option<String>,
    pub binding: Option<String>,
    #[serde(default)]
    pub second_binding: Option<String>,
    pub rebindable: bool,
}
impl ShortcutInfo {
    pub fn chords(&self) -> impl Iterator<Item = &str> {
        self.binding
            .iter()
            .flat_map(|binding| binding.split(" / "))
            .chain(
                self.second_binding
                    .as_deref()
                    .filter(|binding| motion(binding).is_none()),
            )
    }
}
#[derive(Debug, Serialize)]
pub struct ShortcutError {
    pub code: String,
    pub message: String,
    pub conflicts: Vec<String>,
}
impl ShortcutError {
    fn new(code: &str, message: impl ToString) -> Self {
        Self {
            code: code.into(),
            message: message.to_string(),
            conflicts: vec![],
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Shortcuts {
    #[serde(default)]
    version: u32,
    overrides: BTreeMap<String, Option<String>>,
    #[serde(default)]
    second_overrides: BTreeMap<String, Option<String>>,
}
impl Default for Shortcuts {
    fn default() -> Self {
        Self {
            version: 1,
            overrides: BTreeMap::new(),
            second_overrides: BTreeMap::new(),
        }
    }
}
const SECOND_DEFAULTS: &[(&str, &str)] = &[
    ("shelf_search", "Q Q"),
    ("search_with_ai", "Q E"),
    ("search_history_back", "Q W"),
    ("search_history_forward", "Q S"),
];

pub fn motion(binding: &str) -> Option<(char, char)> {
    let bytes = binding.as_bytes();
    match bytes {
        [first @ b'A'..=b'Z', b' ', second @ b'A'..=b'Z'] => {
            Some((char::from(*first), char::from(*second)))
        }
        _ => None,
    }
}
use crate::actions::DEFS as DEFAULTS;
/// Katran wire-compatible facade over the reusable pure policy crate.
pub fn normalize(text: &str) -> Result<String, ShortcutError> {
    avilon_actions::normalize(text).map_err(Into::into)
}
fn definitions() -> Vec<avilon_actions::Definition<'static>> {
    DEFAULTS
        .iter()
        .map(|d| avilon_actions::Definition {
            id: d.id,
            label: d.label,
            default_binding: d.default_binding,
            rebindable: d.rebindable,
        })
        .collect()
}
fn reserved(id: &str, chord: &str) -> bool {
    let parts: Vec<_> = chord.split_whitespace().collect();
    let key = parts.last().copied().unwrap_or("");
    (key == "Tab"
        && !((id == "transfer_selection" && chord == "Shift Tab")
            || (id == "transfer_copy" && chord == "Ctrl Tab")))
        || key == "Escape"
        || chord.contains("Super")
        || (key.starts_with("Arrow") && !parts.contains(&"Ctrl") && !parts.contains(&"Alt"))
        || matches!(chord, "Ctrl Shift Comma" | "Ctrl Backspace")
}
impl From<avilon_actions::Error> for ShortcutError {
    fn from(error: avilon_actions::Error) -> Self {
        use avilon_actions::Error;
        match error {
            Error::InvalidCatalogue { message } => Self::new("invalid_shortcuts", message),
            Error::UnknownAction { id } => Self::new("unknown_action", id),
            Error::ProtectedAction { .. } => {
                Self::new("reserved_shortcut", "Это сочетание нельзя изменить")
            }
            Error::InvalidShortcut { message } => Self::new("invalid_shortcut", message),
            Error::ReservedShortcut { .. } => {
                Self::new("reserved_shortcut", "Сочетание зарезервировано интерфейсом")
            }
            Error::Conflict { conflicts } => Self {
                code: "shortcut_conflict".into(),
                message: format!(
                    "Сочетание уже назначено: {}. Замена снимет его с этих команд.",
                    conflicts
                        .iter()
                        .map(|c| c.label.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                conflicts: conflicts.into_iter().map(|c| c.id).collect(),
            },
        }
    }
}
impl Shortcuts {
    pub fn load(root: &Path) -> Result<Self, ShortcutError> {
        let path = root.join("shortcuts.json");
        if !path.exists() {
            return Ok(Self::default());
        }
        let mut value: Self = serde_json::from_slice(
            &fs::read(path).map_err(|e| ShortcutError::new("storage_error", e))?,
        )
        .map_err(|e| ShortcutError::new("invalid_shortcuts", e))?;
        if let Some(binding) = value.overrides.remove("create_bs_collection") {
            value
                .overrides
                .entry("create_image_collection".into())
                .or_insert(binding);
        }
        value.overrides = avilon_actions::validate_overrides(&definitions(), &value.overrides)
            .map_err(|error| match error {
                avilon_actions::Error::UnknownAction { id }
                | avilon_actions::Error::ProtectedAction { id } => ShortcutError::new(
                    "invalid_shortcuts",
                    format!("Unknown or protected action: {id}"),
                ),
                other => other.into(),
            })?;
        if value.version == 0 {
            value.migrate_enter_bindings();
            value.version = 1;
        }
        // Preserve a user's existing assignment when adding a new default.
        if !value.overrides.contains_key("select_all")
            && value.overrides.iter().any(|(id, binding)| {
                id != "select_all"
                    && binding
                        .as_deref()
                        .is_some_and(|value| value.split(" / ").any(|part| part == "Ctrl A"))
            })
        {
            value.overrides.insert("select_all".into(), None);
        }
        for (id, chord) in [
            ("folder_favorites", "Ctrl F"),
            ("folder_history", "Ctrl H"),
            ("folder_standard", "Ctrl Y"),
        ] {
            if !value.overrides.contains_key(id)
                && value.overrides.iter().any(|(other, binding)| {
                    other != id
                        && binding
                            .as_deref()
                            .is_some_and(|s| s.split(" / ").any(|part| part == chord))
                })
            {
                value.overrides.insert(id.into(), None);
            }
        }
        Ok(value)
    }
    fn migrate_enter_bindings(&mut self) {
        if self
            .overrides
            .get("paste_previous")
            .and_then(Option::as_deref)
            .is_some_and(|binding| matches!(binding, "Comma" | "Alt Enter"))
        {
            self.overrides.remove("paste_previous");
        }
        if self.overrides.get("open").and_then(Option::as_deref) == Some("Enter") {
            self.overrides.remove("open");
        }
        // Explicit assignments, including earlier replacements, belong to their
        // user. Never introduce a conflicting new default over those bindings.
        for (id, chord) in [("paste_previous", "Enter"), ("open", "Alt Enter")] {
            if !self.overrides.contains_key(id)
                && self.overrides.iter().any(|(other, value)| {
                    other != id
                        && value
                            .as_deref()
                            .is_some_and(|binding| binding.split(" / ").any(|part| part == chord))
                })
            {
                self.overrides.insert(id.into(), None);
            }
        }
    }
    pub fn binding(&self, id: &str) -> String {
        avilon_actions::binding(&definitions(), &self.overrides, id).to_owned()
    }
    fn second_binding(&self, id: &str) -> Option<String> {
        if let Some(binding) = self.second_overrides.get(id) {
            return binding.clone();
        }
        let (_, binding) = SECOND_DEFAULTS.iter().find(|(action, _)| *action == id)?;
        // Existing custom assignments take precedence over a new default prefix.
        let prefix = &binding[..1];
        if self
            .overrides
            .values()
            .flatten()
            .any(|value| value.split(" / ").any(|chord| chord == prefix))
            || self
                .second_overrides
                .values()
                .flatten()
                .any(|value| value == prefix || value == binding)
        {
            return None;
        }
        Some((*binding).into())
    }
    pub fn catalogue(&self) -> Vec<ShortcutInfo> {
        DEFAULTS
            .iter()
            .map(|definition| ShortcutInfo {
                id: definition.id.into(),
                label: definition.label.into(),
                default_binding: (!definition.default_binding.is_empty())
                    .then(|| definition.default_binding.into()),
                binding: Some(self.binding(definition.id)).filter(|s| !s.is_empty()),
                second_binding: self.second_binding(definition.id),
                rebindable: definition.rebindable,
            })
            .collect()
    }
    pub fn set(
        &mut self,
        root: &Path,
        id: &str,
        binding: Option<String>,
        replace: bool,
        reset: bool,
    ) -> Result<Vec<ShortcutInfo>, ShortcutError> {
        let assignment = if reset {
            avilon_actions::Assignment::Reset
        } else {
            avilon_actions::Assignment::Set(binding.as_deref())
        };
        let overrides = avilon_actions::plan_set(
            &definitions(),
            &self.overrides,
            id,
            assignment,
            replace,
            reserved,
        )?;
        let mut next = self.clone();
        next.overrides = overrides;
        let binding = next.binding(id);
        for (action, second) in &self.second_overrides {
            if let Some(second) = second
                && binding
                    .split(" / ")
                    .filter(|chord| !chord.is_empty())
                    .any(|chord| {
                        chord == second
                            || motion(second)
                                .is_some_and(|(first, _)| chord.as_bytes() == [first as u8])
                    })
            {
                let label = DEFAULTS
                    .iter()
                    .find(|entry| entry.id == action)
                    .map_or(action.as_str(), |entry| entry.label);
                return Err(ShortcutError::new(
                    "second_shortcut_conflict",
                    format!("Shortcut conflicts with {label}"),
                ));
            }
        }
        self.save(root, next)
    }
    pub fn set_second(
        &mut self,
        root: &Path,
        id: &str,
        binding: Option<String>,
    ) -> Result<Vec<ShortcutInfo>, ShortcutError> {
        let definition = DEFAULTS
            .iter()
            .find(|entry| entry.id == id && entry.rebindable)
            .ok_or_else(|| {
                ShortcutError::new("reserved_shortcut", "This shortcut cannot be changed")
            })?;
        let binding = binding
            .filter(|value| !value.trim().is_empty())
            .map(|value| {
                let upper = value.trim().to_ascii_uppercase();
                if motion(&upper).is_some() {
                    Ok(upper)
                } else {
                    normalize(&value)
                }
            })
            .transpose()?;
        if let Some(binding) = &binding {
            let prefix = motion(binding).map(|(first, _)| first.to_string());
            if reserved(definition.id, binding) || binding.contains(" / ") {
                return Err(ShortcutError::new(
                    "reserved_shortcut",
                    "Choose one shortcut or two letters",
                ));
            }
            for entry in self.catalogue() {
                let conflicts = |chord: &str| {
                    chord == binding
                        || prefix.as_deref() == Some(chord)
                        || motion(chord)
                            .is_some_and(|(first, _)| binding.as_bytes() == [first as u8])
                };
                if entry
                    .binding
                    .as_deref()
                    .is_some_and(|value| value.split(" / ").any(&conflicts))
                    || (entry.id != id && entry.second_binding.as_deref().is_some_and(conflicts))
                {
                    return Err(ShortcutError::new(
                        "second_shortcut_conflict",
                        format!("Shortcut conflicts with {}", entry.label),
                    ));
                }
            }
        }
        let mut next = self.clone();
        next.second_overrides.insert(id.into(), binding);
        self.save(root, next)
    }
    fn save(&mut self, root: &Path, next: Self) -> Result<Vec<ShortcutInfo>, ShortcutError> {
        let bytes =
            serde_json::to_vec_pretty(&next).map_err(|e| ShortcutError::new("storage_error", e))?;
        let staging = root.join("shortcuts.json.tmp");
        {
            use std::io::Write;
            let mut file =
                fs::File::create(&staging).map_err(|e| ShortcutError::new("storage_error", e))?;
            file.write_all(&bytes)
                .and_then(|_| file.sync_all())
                .map_err(|e| ShortcutError::new("storage_error", e))?;
        }
        fs::rename(&staging, root.join("shortcuts.json"))
            .map_err(|e| ShortcutError::new("storage_error", e))?;
        *self = next;
        Ok(self.catalogue())
    }
}
impl std::fmt::Display for ShortcutError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}
impl std::error::Error for ShortcutError {}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn second_slot_persists_without_replacing_primary_and_reserves_custom_prefix() {
        let root = tempfile::tempdir().unwrap();
        let mut shortcuts = Shortcuts::default();
        assert_eq!(
            shortcuts.second_binding("shelf_search").as_deref(),
            Some("Q Q")
        );
        shortcuts
            .set_second(root.path(), "shelf_search", Some("x x".into()))
            .unwrap();
        assert_eq!(shortcuts.binding("shelf_search"), "Ctrl T");
        assert!(
            shortcuts
                .set(root.path(), "save", Some("X".into()), true, false)
                .is_err()
        );
        let shortcuts = Shortcuts::load(root.path()).unwrap();
        assert_eq!(
            shortcuts.second_binding("shelf_search").as_deref(),
            Some("X X")
        );
        assert_eq!(shortcuts.binding("shelf_search"), "Ctrl T");
    }
    #[test]
    fn new_folder_defaults_preserve_existing_user_bindings() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(
            root.path().join("shortcuts.json"),
            r#"{"version":1,"overrides":{"save":"Ctrl F","gallery":"Ctrl H"}}"#,
        )
        .unwrap();
        let shortcuts = Shortcuts::load(root.path()).unwrap();
        assert_eq!(shortcuts.binding("save"), "Ctrl F");
        assert_eq!(shortcuts.binding("gallery"), "Ctrl H");
        assert_eq!(shortcuts.binding("folder_favorites"), "");
        assert_eq!(shortcuts.binding("folder_history"), "");
        assert!(
            Shortcuts::default()
                .set(root.path(), "save", Some("Ctrl F".into()), false, false)
                .is_err()
        );
    }
    #[test]
    fn new_standard_folder_default_does_not_steal_an_existing_ctrl_y_override() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(
            root.path().join("shortcuts.json"),
            r#"{"version":1,"overrides":{"save":"Ctrl Y"}}"#,
        )
        .unwrap();

        let shortcuts = Shortcuts::load(root.path()).unwrap();

        assert_eq!(shortcuts.binding("save"), "Ctrl Y");
        assert_eq!(shortcuts.binding("folder_standard"), "");
    }
    #[test]
    fn conflicts_replace_persist_and_clear() {
        let root = tempfile::tempdir().unwrap();
        let mut s = Shortcuts::default();
        s.set(
            root.path(),
            "save",
            Some("Ctrl+Shift+H".into()),
            false,
            false,
        )
        .unwrap();
        assert!(
            s.set(
                root.path(),
                "gallery",
                Some("Ctrl Shift H".into()),
                false,
                false
            )
            .is_err()
        );
        assert_eq!(s.binding("save"), "Ctrl Shift H");
        s.set(
            root.path(),
            "gallery",
            Some("Ctrl Shift H".into()),
            true,
            false,
        )
        .unwrap();
        assert_eq!(s.binding("save"), "");
        assert_eq!(
            Shortcuts::load(root.path()).unwrap().binding("gallery"),
            "Ctrl Shift H"
        );
        s.set(root.path(), "gallery", None, false, false).unwrap();
        assert_eq!(s.binding("gallery"), "");
    }
    #[test]
    fn modifiers_and_reserved() {
        assert!(normalize("Ctrl Shift").is_err());
        assert_eq!(normalize("Ctrl+Shift+Comma").unwrap(), "Ctrl Shift Comma");
        let root = tempfile::tempdir().unwrap();
        assert!(
            Shortcuts::default()
                .set(root.path(), "save", Some("Ctrl K".into()), true, false)
                .is_err()
        );
    }
}
