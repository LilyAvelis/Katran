use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum ShelfTab {
    #[serde(rename = "folder", alias = "all")]
    All,
    #[default]
    Images,
    Screenshots,
    Downloads,
    Text,
    Links,
    Tables,
    Pods,
    Files,
    Desktop,
    Translate,
    Pages,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum View {
    #[default]
    Gallery,
    List,
    Details,
}
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SelectionMode {
    #[default]
    Replace,
    Toggle,
    Range,
}
#[derive(Default, Serialize)]
pub struct Interaction {
    pub emoji_catalogue: bool,
    pub emoji_category: Option<String>,
    pub pinned_only: bool,
    pub tag_filter: Option<String>,
    pub tag_slot_filter: Option<u8>,
    pub view_generation: u64,
    pub folder_path: Option<std::path::PathBuf>,
    pub sort: crate::sorting::SortSpec,
    pub activation_serial: u64,
    pub settings_open: bool,
    pub settings_section: usize,
    pub view: View,
    #[serde(skip)]
    tab_preferences: std::collections::BTreeMap<ShelfTab, crate::settings::TabPreferences>,
    pub tab: ShelfTab,
    pub last_tab: ShelfTab,
    pub visible: Vec<i64>,
    #[serde(skip)]
    pub browse_query: String,
    pub cursor: Option<i64>,
    pub selected: Vec<i64>,
    pub preview: Option<i64>,
    pub preview_view: crate::preview_view::State,
    pub table_view: crate::table_view::State,
    anchor: Option<i64>,
    #[serde(skip)]
    reselect_top: bool,
    pub selection_reset_serial: u64,
}
impl Interaction {
    pub fn set_tab(&mut self, tab: ShelfTab) {
        if self.tab != tab
            || self.pinned_only
            || self.tag_filter.is_some()
            || self.tag_slot_filter.is_some()
        {
            self.reset_context();
        }
        if tab != ShelfTab::Pods {
            self.emoji_catalogue = false;
            self.emoji_category = None;
        }
        self.tab = tab;
        if let Some(preferences) = self.tab_preferences.get(&tab) {
            self.view = preferences.view;
            self.sort = preferences.sort.normalized();
        }
        if tab != ShelfTab::All {
            self.last_tab = tab;
        }
    }
    pub fn apply_tab_preferences(&mut self, settings: &crate::settings::Settings) {
        self.tab_preferences = settings.tab_preferences.clone();
        let preferences = settings.tab_preferences(self.tab);
        self.view = preferences.view;
        self.sort = preferences.sort.normalized();
    }
    pub fn reset_context(&mut self) {
        self.pinned_only = false;
        self.tag_filter = None;
        self.tag_slot_filter = None;
        self.view_generation = self.view_generation.wrapping_add(1);
        self.visible.clear();
        self.browse_query.clear();
        self.selected.clear();
        self.cursor = None;
        self.anchor = None;
        self.reselect_top = false;
        self.set_preview(None);
    }
    pub fn select_position(&mut self, tab: ShelfTab) {
        if self.tab == tab && tab != ShelfTab::All {
            self.toggle_pinned_only();
        } else {
            self.set_tab(tab);
        }
    }
    pub fn toggle_pinned_only(&mut self) {
        let pinned_only = !self.pinned_only;
        let tag_filter = self.tag_filter.clone();
        let tag_slot_filter = self.tag_slot_filter;
        self.reset_context();
        self.pinned_only = pinned_only;
        self.tag_filter = tag_filter;
        self.tag_slot_filter = tag_slot_filter;
        self.reselect_after_transform();
    }
    pub(crate) fn reselect_after_transform(&mut self) {
        self.visible.clear();
        self.cursor = None;
        self.clear_selection();
        self.set_preview(None);
        self.reselect_top = true;
    }
    pub(crate) fn reselect_after_metadata_edit(&mut self) {
        // Keep the playback context until the shelf supplies the updated rows.
        self.reselect_top = true;
    }
    pub fn toggle_tab(&mut self) {
        self.set_tab(if self.tab == ShelfTab::All {
            self.last_tab
        } else {
            ShelfTab::All
        });
    }
    pub fn set_preview(&mut self, id: Option<i64>) {
        if self.preview != id {
            self.preview_view = Default::default();
            self.table_view = Default::default();
        }
        self.preview = id;
    }
    pub fn visible(&mut self, ids: Vec<i64>) {
        // A shelf refresh can reorder rows while a full preview owns input.
        // Keep its cursor and selection together until returning to the shelf.
        if self.reselect_top && self.preview.is_some_and(|id| ids.contains(&id)) {
            self.visible = ids;
            return;
        }
        if self.reselect_top {
            if let Some(&first) = ids.first() {
                self.set_preview(None);
                self.visible = ids;
                self.select(first, SelectionMode::Replace);
                self.reselect_top = false;
                self.selection_reset_serial = self.selection_reset_serial.wrapping_add(1);
            } else {
                self.reselect_after_transform();
            }
            return;
        }
        if ids == self.visible {
            return;
        }
        let previous = self
            .cursor
            .and_then(|id| self.visible.iter().position(|i| *i == id))
            .unwrap_or(0);
        self.visible = ids;
        if self.preview.is_some_and(|id| !self.visible.contains(&id)) {
            self.set_preview(None);
        }
        if !self.cursor.is_some_and(|id| self.visible.contains(&id)) {
            self.cursor = self
                .visible
                .get(previous.min(self.visible.len().saturating_sub(1)))
                .copied();
        }
        if self.anchor.is_some_and(|id| !self.visible.contains(&id)) {
            self.anchor = self.cursor;
        }
    }
    pub fn select(&mut self, id: i64, mode: SelectionMode) {
        let Some(end) = self.visible.iter().position(|i| *i == id) else {
            return;
        };
        match mode {
            SelectionMode::Replace => {
                self.selected = vec![id];
                self.anchor = Some(id);
            }
            SelectionMode::Toggle => {
                if self.selected.contains(&id) {
                    self.selected.retain(|i| *i != id);
                } else {
                    self.selected.push(id);
                }
                self.anchor = Some(id);
            }
            SelectionMode::Range => {
                let anchor = self.anchor.or(self.cursor).unwrap_or(id);
                self.anchor = Some(anchor);
                let start = self
                    .visible
                    .iter()
                    .position(|i| *i == anchor)
                    .unwrap_or(end);
                self.selected = self.visible[start.min(end)..=start.max(end)].to_vec();
                if end < start {
                    self.selected.reverse();
                }
            }
        }
        self.cursor = Some(id);
    }
    pub fn clear_selection(&mut self) {
        self.selected.clear();
        self.anchor = self.cursor;
    }
    pub(crate) fn replace_collection_rows(&mut self, consumed: &[i64], replacement: Option<i64>) {
        self.view_generation = self.view_generation.wrapping_add(1);
        self.selected.retain(|id| !consumed.contains(id));
        self.visible.retain(|id| !consumed.contains(id));
        if self.cursor.is_some_and(|id| consumed.contains(&id)) {
            self.cursor = replacement;
            self.anchor = replacement;
        } else if self.anchor.is_some_and(|id| consumed.contains(&id)) {
            self.anchor = self.cursor;
        }
        if self.preview.is_some_and(|id| consumed.contains(&id)) {
            self.set_preview(None);
        }
    }
    pub fn select_all(&mut self, ids: Vec<i64>) {
        self.selected = ids;
        self.anchor = self.cursor;
    }
    pub fn navigate(&mut self, delta: i32, mode: SelectionMode) {
        if self.visible.is_empty() {
            return;
        }
        let current = self
            .cursor
            .and_then(|id| self.visible.iter().position(|i| *i == id))
            .unwrap_or(0);
        let index =
            (current as i64 + delta as i64).clamp(0, self.visible.len() as i64 - 1) as usize;
        self.select(self.visible[index], mode);
    }
}
