use super::*;
use egui::{Context, Event, Key, Modifiers};

#[derive(Default)]
pub(super) struct State {
    prefix: Option<(char, f64)>,
    history: Option<(usize, String)>,
    record_query: bool,
}

fn letter(key: Key) -> Option<char> {
    match key.name().as_bytes() {
        [letter @ b'A'..=b'Z'] => Some(char::from(*letter)),
        _ => None,
    }
}

impl Shelf {
    pub(super) fn shelf_search_input(&mut self, ctx: &Context) {
        let search = egui::Id::new("shelf-search");
        let search_focused = ctx.memory(|memory| memory.has_focus(search));
        if self.api.is_none()
            || self.state["settings_open"] == true
            || self.modal_owns_input()
            || self.state["preview"].is_i64()
            || !ctx.input(|input| input.focused)
        {
            self.shelf_search_input.prefix = None;
            return;
        }
        let editing = search_or_text_edit_focused(ctx);
        if (search_focused || (!editing && (!self.query.is_empty() || self.emoji_ai.enabled)))
            && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
        {
            self.close_shelf_search(ctx);
            return;
        }
        if search_focused {
            self.shelf_search_input.prefix = None;
            if ctx.input(|input| {
                input.events.iter().any(|event| {
                    matches!(
                        event,
                        Event::Key {
                            key: Key::Enter,
                            pressed: true,
                            repeat: false,
                            modifiers: Modifiers::NONE,
                            ..
                        }
                    )
                })
            }) {
                self.shelf_search_input.record_query = !self.emoji_ai.enabled
                    || self.emoji_ai.submitted_query.as_deref() != Some(self.query.as_str());
                if !self.emoji_ai.enabled {
                    ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter));
                }
            }
            return;
        }
        if editing || ctx.egui_wants_keyboard_input() {
            self.shelf_search_input.prefix = None;
            return;
        }

        let emoji = self.state["tab"] == "pods" && self.state["emoji_catalogue"] == true;
        let motions: Vec<_> = self
            .shortcuts
            .iter()
            .filter_map(|shortcut| {
                if (shortcut.id == "search_with_ai" && !emoji)
                    || (shortcut.id.starts_with("search_history_") && self.emoji_ai.enabled)
                {
                    return None;
                }
                let pair = katran::shortcuts::motion(shortcut.second_binding.as_deref()?)?;
                Some((pair, shortcut.id.as_str()))
            })
            .collect();
        let mut action = ctx.input_mut(|input| {
            let time = input.time;
            let mut swallow_text = false;
            let mut action = None;
            input.events.retain(|event| match event {
                Event::Text(_) if swallow_text => {
                    swallow_text = false;
                    false
                }
                Event::Key {
                    key,
                    physical_key,
                    pressed: true,
                    repeat,
                    modifiers,
                } => {
                    swallow_text = false;
                    if action.is_some() {
                        return true;
                    }
                    let key = modifiers
                        .is_none()
                        .then(|| letter(physical_key.unwrap_or(*key)))
                        .flatten();
                    if *repeat {
                        swallow_text =
                            key.is_some_and(|key| motions.iter().any(|(pair, _)| pair.0 == key));
                        return !swallow_text;
                    }
                    let pending = self.shelf_search_input.prefix.take();
                    if let Some(key) = key {
                        action = pending
                            .filter(|(_, start)| time - start <= 0.65)
                            .and_then(|(first, _)| {
                                motions.iter().find(|(pair, _)| *pair == (first, key))
                            })
                            .map(|(_, action)| (*action).to_owned());
                        if action.is_none() && motions.iter().any(|(pair, _)| pair.0 == key) {
                            self.shelf_search_input.prefix = Some((key, time));
                        }
                        swallow_text = action.is_some() || self.shelf_search_input.prefix.is_some();
                    }
                    !swallow_text
                }
                Event::PointerButton { pressed: true, .. } => {
                    self.shelf_search_input.prefix = None;
                    true
                }
                _ => true,
            });
            action
        });
        if action.is_none() {
            let shortcuts: Vec<_> = self
                .shortcuts
                .iter()
                .filter(|shortcut| shortcut.id.starts_with("search_history_"))
                .cloned()
                .collect();
            action = shortcuts_ui::take_action(ctx, &shortcuts);
        }
        if let Some(action) = action {
            self.run(action, ctx);
        }
    }

    pub(super) fn recall_shelf_search(&mut self, backwards: bool, ctx: &Context) {
        if search_or_text_edit_focused(ctx) || self.emoji_ai.enabled {
            return;
        }
        let history = self.call(Command::ShelfSearchHistory { query: None });
        let Some(history) = history.as_array().filter(|history| !history.is_empty()) else {
            return;
        };
        let (position, draft) = self
            .shelf_search_input
            .history
            .take()
            .unwrap_or_else(|| (0, self.query.clone()));
        let position = if backwards {
            (position + 1).min(history.len())
        } else {
            position.saturating_sub(1)
        };
        let query = if position == 0 {
            draft.clone()
        } else {
            history[position - 1].as_str().unwrap_or_default().into()
        };
        self.shelf_search_input.history = Some((position, draft));
        if self.query != query {
            self.query = query;
            self.refresh_shelf_search();
        }
        ctx.request_repaint();
    }

    pub(super) fn reset_shelf_search(&mut self, ctx: &Context) -> bool {
        let search = egui::Id::new("shelf-search");
        ctx.memory_mut(|memory| memory.surrender_focus(search));
        self.navigation_input.clear_search_focus();
        self.shelf_search_input = State::default();
        let active = self.emoji_ai.enabled || !self.query.is_empty();
        if self.emoji_ai.enabled {
            self.emoji_ai_leave();
        }
        self.query.clear();
        active
    }

    pub(super) fn close_shelf_search(&mut self, ctx: &Context) {
        if self.reset_shelf_search(ctx) {
            self.refresh_shelf_search();
        }
        ctx.request_repaint();
    }

    pub(super) fn shelf_search_edited(&mut self) {
        self.shelf_search_input.history = None;
        if self.emoji_ai.enabled {
            self.refresh();
        } else {
            self.refresh_shelf_search();
        }
    }

    pub(super) fn submit_shelf_search(&mut self, ctx: &Context) {
        if !std::mem::take(&mut self.shelf_search_input.record_query) {
            return;
        }
        if !self.query.trim().is_empty() {
            self.call(Command::ShelfSearchHistory {
                query: Some(self.query.clone()),
            });
            self.shelf_search_input.history = None;
        }
        if !self.emoji_ai.enabled {
            ctx.memory_mut(|memory| memory.surrender_focus(egui::Id::new("shelf-search")));
            self.navigation_input.clear_search_focus();
            self.state = self.call(Command::ReselectFirstVisible);
        }
    }

    fn refresh_shelf_search(&mut self) {
        self.state = self.call(Command::ReselectFirstVisible);
        if self.state["tab"] == "folder" && !self.notion_database_active() {
            self.events.clear();
            self.next_cursor = None;
        }
        self.refresh();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_actions_recall_query_and_restore_draft() {
        let root = tempfile::tempdir().unwrap();
        let mut shelf = crate::tests::test_shelf(root.path());
        let ctx = Context::default();
        shelf.call(Command::ShelfSearchHistory {
            query: Some("saved query".into()),
        });
        shelf.query = "draft".into();
        shelf.run("search_history_back".into(), &ctx);
        assert_eq!(shelf.query, "saved query");
        shelf.run("search_history_forward".into(), &ctx);
        assert_eq!(shelf.query, "draft");
    }
}
