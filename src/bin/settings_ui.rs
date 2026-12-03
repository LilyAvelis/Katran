//! Afio's settings shell and shared section/row components; API owns preferences.
use super::ui_foundation::{SettingsRow, SettingsSection};
use eframe::egui::{self, Color32, RichText};
use egui_lucide::Lucide;
use katran::{
    Command, Request, Service,
    interaction::View,
    settings::{GalleryReveal, INTERFACE_SETTINGS_SECTION, Settings},
};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct State {
    picker: Option<std::sync::mpsc::Receiver<super::theme_file_picker::PickResult>>,
    background_job: Option<katran::domain_jobs::JobId>,
    video_picker: Option<std::sync::mpsc::Receiver<super::theme_file_picker::PickResult>>,
    video_job: Option<katran::domain_jobs::JobId>,
    video_backgrounds: Option<serde_json::Value>,
    media_runtime: Option<serde_json::Value>,
    media_job: Option<katran::domain_jobs::JobId>,
    font_picker: Option<std::sync::mpsc::Receiver<super::theme_file_picker::PickResult>>,
    font_job: Option<katran::domain_jobs::JobId>,
    emoji_fonts: Option<serde_json::Value>,
    custom_backgrounds: Option<serde_json::Value>,
    restart_confirmation: bool,
    restart_requested: bool,
    updates: super::updates_ui::State,
    tags: super::tag_settings_ui::State,
    action_menu: super::action_menu_ui::Editor,
    confirm_history: bool,
    query: String,
    section: usize,
    requested_section: Option<usize>,
    draft: Option<Settings>,
    error: String,
    editor: Option<super::shortcuts_ui::Editor>,
    tab_hotkey_target: Option<katran::interaction::ShelfTab>,
    tab_hotkey_statuses: std::collections::BTreeMap<katran::interaction::ShelfTab, String>,
    overlay_status: String,
    overlay_retry: bool,
    shortcut_filter: String,
    sharex_folder: String,
    snipping_tool_folder: String,
    downloads_folder: String,
    refresh_links_requested: bool,
    pending_save: Option<Instant>,
    ai_components: Option<serde_json::Value>,
    ai_last_poll: Option<Instant>,
    ai_error: String,
    notion_configured: Option<bool>,
    notion_token: String,
    notion_error: String,
}
const AUTOSAVE_DELAY: Duration = Duration::from_millis(450);
fn second_shortcut_button(
    ui: &mut egui::Ui,
    shortcut: &katran::shortcuts::ShortcutInfo,
    label: &str,
    editor: &mut Option<super::shortcuts_ui::Editor>,
    enabled: bool,
    raised: bool,
) -> Option<super::shortcuts_ui::Intent> {
    if !shortcut.rebindable
        || (shortcut.binding.is_none()
            && shortcut.second_binding.is_none()
            && !shortcut.id.starts_with("search_history_"))
    {
        return None;
    }
    let caption = shortcut
        .second_binding
        .as_deref()
        .unwrap_or(super::i18n::tr(
            "Назначить 2-е сочетание",
            "Set 2nd Shortcut",
        ));
    let anchor = ui.add_enabled(
        enabled,
        egui::Button::new(
            egui::RichText::new(caption).color(egui::Color32::from_rgb(255, 164, 112)),
        ),
    );
    let anchor = anchor.on_hover_text(super::i18n::tr(
        "Нажмите сочетание или две буквы подряд, затем Enter",
        "Press a shortcut or two letters in sequence, then Enter",
    ));
    let opened = anchor.clicked();
    if opened {
        *editor = Some(
            super::shortcuts_ui::Editor::new(
                &shortcut.id,
                label,
                shortcut.second_binding.clone().unwrap_or_default(),
            )
            .second(),
        );
    }
    let active = editor
        .as_mut()
        .filter(|editor| editor.id == shortcut.id && editor.second)?;
    let (open, intent) = active.show_popover(
        ui,
        &anchor,
        opened,
        super::action_icons::icon(&shortcut.id),
        raised,
    );
    if !open {
        *editor = None;
    }
    intent
}
fn apply_editor_intent(
    api: &mut Service,
    editor: &mut super::shortcuts_ui::Editor,
    intent: super::shortcuts_ui::Intent,
    draft: &mut Option<Settings>,
    tab_target: Option<katran::interaction::ShelfTab>,
) -> bool {
    if editor.id == "overlay_hotkey" {
        apply_global_hotkey(api, editor, intent, draft)
    } else if editor.id == "tab_global_hotkey" {
        apply_tab_hotkey(api, editor, intent, draft, tab_target)
    } else {
        super::shortcuts_ui::apply(api, editor, intent)
    }
}
fn apply_tab_hotkey(
    api: &mut Service,
    editor: &mut super::shortcuts_ui::Editor,
    intent: super::shortcuts_ui::Intent,
    draft: &mut Option<Settings>,
    target: Option<katran::interaction::ShelfTab>,
) -> bool {
    let super::shortcuts_ui::Intent::Set { binding, .. } = intent else {
        return true;
    };
    let Some(tab) = target else {
        editor.failed(
            binding,
            super::i18n::tr("Вкладка не выбрана", "No tab selected").into(),
            false,
        );
        return false;
    };
    let response = call(
        api,
        Command::SetTabGlobalHotkey {
            tab,
            binding: (!binding.trim().is_empty()).then_some(binding.clone()),
        },
    );
    if response["ok"] == true {
        let current = call(api, Command::GetSettings);
        if let Ok(settings) = serde_json::from_value::<Settings>(current["result"].clone()) {
            if let Some(draft) = draft.as_mut() {
                draft.tab_hotkeys = settings.tab_hotkeys;
            }
            true
        } else {
            editor.failed(
                binding,
                super::i18n::tr(
                    "Сохранено, но не удалось перечитать настройки",
                    "Saved, but settings could not be reloaded",
                )
                .into(),
                false,
            );
            false
        }
    } else {
        editor.failed(
            binding,
            response["error"]["message"]
                .as_str()
                .unwrap_or(super::i18n::tr("Ошибка сохранения", "Save failed"))
                .into(),
            false,
        );
        false
    }
}
fn apply_global_hotkey(
    api: &mut Service,
    editor: &mut super::shortcuts_ui::Editor,
    intent: super::shortcuts_ui::Intent,
    draft: &mut Option<Settings>,
) -> bool {
    use super::shortcuts_ui::Intent;
    let Intent::Set { binding, .. } = intent else {
        return true;
    };
    if !binding.is_empty()
        && let Err(error) = katran::overlay::Hotkey::parse(&binding)
    {
        let message = match error.message.as_str() {
            "Use Ctrl, Alt, Shift and one letter or F key" => super::i18n::tr(
                "Укажите Ctrl, Alt, Shift и одну букву или клавишу F",
                "Use Ctrl, Alt, Shift and one letter or F key",
            ),
            "Duplicate or invalid hotkey component" => super::i18n::tr(
                "Повторный или недопустимый компонент сочетания",
                "Duplicate or invalid hotkey component",
            ),
            "Hotkey needs a modifier and a key" => super::i18n::tr(
                "В сочетании нужны модификатор и клавиша",
                "Hotkey needs a modifier and a key",
            ),
            _ => error.message.as_str(),
        };
        editor.failed(binding, message.to_owned(), false);
        return false;
    }
    let current = call(api, Command::GetSettings);
    let result = if current["ok"] == true {
        match serde_json::from_value::<Settings>(current["result"].clone()) {
            Ok(mut current) => {
                current.overlay_hotkey = binding.clone();
                call(api, Command::SetSettings { settings: current })
            }
            Err(_) => {
                serde_json::json!({"ok":false,"error":{"message":super::i18n::tr("Не удалось прочитать текущие настройки", "Could not read current settings")}})
            }
        }
    } else {
        current
    };
    if result["ok"] == true {
        if let Some(draft) = draft.as_mut() {
            draft.overlay_hotkey = binding;
        }
        true
    } else {
        editor.failed(
            binding,
            result["error"]["message"]
                .as_str()
                .unwrap_or(super::i18n::tr("Ошибка сохранения", "Save failed"))
                .into(),
            false,
        );
        false
    }
}
const INTERFACE_LABEL: (&str, &str) = ("Интерфейс", "Interface");
const GALLERY_LABEL: (&str, &str) = ("Анимация галереи", "Gallery animation");
const SECTION_KEYS: [&str; SECTIONS.len()] = [
    "general",
    "shortcuts",
    "tabs",
    "updates",
    "themes",
    "tags",
    "ai",
    "integrations",
    "aesthetic",
];
const SECTIONS: [((&str, &str), Lucide); 9] = [
    (("Основные", "General"), Lucide::Settings),
    (("Горячие клавиши", "Shortcuts"), Lucide::Keyboard),
    (("Вкладки", "Tabs"), Lucide::PanelsTopLeft),
    (("Обновления", "Updates"), Lucide::RefreshCw),
    (("Темы", "Themes"), Lucide::Palette),
    (("Теги", "Tags"), Lucide::Tag),
    (("AI", "AI"), Lucide::Sparkles),
    (("Интеграции", "Integrations"), Lucide::Plug),
    (INTERFACE_LABEL, Lucide::Gem),
];

fn section_heading(ui: &mut egui::Ui, index: usize, expanded: bool) {
    use super::{
        i18n::tr,
        theme_ui::{self, Role},
    };
    let ((ru, en), icon) = SECTIONS.get(index).unwrap_or(&SECTIONS[1]);
    let title = tr(ru, en);
    if !expanded {
        ui.heading(title);
        match index {
            0 | 1 | INTERFACE_SETTINGS_SECTION => ui.add_space(16.0),
            2 | 4 => ui.add_space(8.0),
            _ => {}
        }
        return;
    }
    let description = match index {
        0 => tr(
            "Язык, запуск и поведение Катрана",
            "Language, startup, and app behavior",
        ),
        2 => tr(
            "Видимость и горячие клавиши вкладок полки",
            "Shelf tabs and their global shortcuts",
        ),
        3 => tr(
            "Версия Катрана и доступные обновления",
            "Your version of Katran and available updates",
        ),
        4 => tr(
            "Цвета, фоны и оформление окна",
            "Colors, backgrounds, and window appearance",
        ),
        5 => tr(
            "Названия и цвета тегов на полке",
            "Names and colors for shelf tags",
        ),
        6 => tr(
            "Компоненты для поиска и обработки изображений",
            "Components for search and image processing",
        ),
        7 => tr("Подключение внешних сервисов", "Connect external services"),
        INTERFACE_SETTINGS_SECTION => tr(
            "Экспериментальные элементы интерфейса",
            "Optional interface experiments",
        ),
        _ => tr(
            "Сочетания клавиш для команд Катрана",
            "Keyboard shortcuts for Katran commands",
        ),
    };
    ui.vertical_centered(|ui| {
        ui.add_space(8.0);
        let (badge, _) = ui.allocate_exact_size(egui::vec2(48.0, 48.0), egui::Sense::hover());
        let fill = theme_ui::color(ui.ctx(), Role::Selection, Color32::from_gray(65));
        ui.painter().rect_filled(badge, 13.0, fill);
        let icon_rect = egui::Rect::from_center_size(badge.center(), egui::vec2(25.0, 25.0));
        icon.size(25.0)
            .image()
            .tint(ui.visuals().text_color())
            .paint_at(ui, icon_rect);
        ui.add_space(5.0);
        ui.label(
            RichText::new(title)
                .size(27.0)
                .family(egui::FontFamily::Name(super::ui_fonts::BOLD_FAMILY.into())),
        );
        ui.add(egui::Label::new(RichText::new(description).size(13.0).weak()).wrap());
        ui.add_space(18.0);
    });
}

fn font_picker(ui: &mut egui::Ui, choice: &mut katran::settings::UiFont) -> bool {
    use super::{i18n::tr, ui_fonts};
    use katran::settings::UiFont;
    let previous = *choice;
    let default_label = tr("Исходный шрифт", "Original font");
    let label = match choice {
        UiFont::Default => default_label,
        _ => ui_fonts::available()
            .find_map(|(value, label)| (value == *choice).then_some(label))
            .unwrap_or(tr("Шрифт недоступен", "Font unavailable")),
    };
    ui.horizontal_wrapped(|ui| {
        egui::ComboBox::from_id_salt("interface-font")
            .selected_text(label)
            .show_ui(ui, |ui| {
                ui.selectable_value(choice, UiFont::Default, default_label);
                for (value, label) in ui_fonts::available() {
                    ui.selectable_value(choice, value, label);
                }
            });
        if ui
            .add_enabled(
                *choice != UiFont::Default,
                egui::Button::new(tr("Вернуть исходный", "Restore original")),
            )
            .clicked()
        {
            *choice = UiFont::Default;
        }
    });
    *choice != previous
}

fn section_order(saved: &[String]) -> Vec<usize> {
    let mut order = Vec::with_capacity(SECTIONS.len());
    for key in saved.iter().map(String::as_str).chain(SECTION_KEYS) {
        if let Some(index) = SECTION_KEYS.iter().position(|candidate| *candidate == key)
            && !order.contains(&index)
        {
            order.push(index);
        }
    }
    order
}

struct SectionDrag(usize);

fn edit_section_order(ui: &mut egui::Ui, saved: &mut Vec<String>) {
    use super::i18n::tr;
    let mut order = section_order(saved);
    let mut drop = None;
    for &index in &order {
        let ((ru, en), icon) = SECTIONS[index];
        let row = ui
            .push_id(index, |ui| {
                ui.horizontal(|ui| {
                    ui.set_min_width(ui.available_width());
                    let handle = ui
                        .add(
                            egui::Button::image(Lucide::GripVertical.size(16.0).image())
                                .frame(false)
                                .sense(egui::Sense::drag()),
                        )
                        .on_hover_cursor(egui::CursorIcon::Grab)
                        .on_hover_text(tr("Перетащить раздел", "Drag section"));
                    if handle.drag_started() {
                        handle.dnd_set_drag_payload(SectionDrag(index));
                    }
                    ui.add(icon.size(16.0).image().tint(ui.visuals().text_color()));
                    ui.label(tr(ru, en));
                })
                .response
            })
            .inner;
        let target = ui.interact(row.rect, row.id.with("drop"), egui::Sense::hover());
        if let Some(pointer) = ui.input(|input| input.pointer.interact_pos()) {
            let after = pointer.y >= row.rect.center().y;
            if target
                .dnd_hover_payload::<SectionDrag>()
                .is_some_and(|drag| drag.0 != index)
            {
                let y = if after {
                    row.rect.bottom()
                } else {
                    row.rect.top()
                };
                ui.painter()
                    .hline(row.rect.x_range(), y, ui.visuals().selection.stroke);
            }
            if let Some(drag) = target.dnd_release_payload::<SectionDrag>()
                && drag.0 != index
            {
                drop = Some((drag.0, index, after));
            }
        }
    }
    if let Some((source, target, after)) = drop {
        order.retain(|&index| index != source);
        let position = order.iter().position(|&index| index == target).unwrap();
        order.insert(position + usize::from(after), source);
        if order.iter().copied().eq(0..SECTIONS.len()) {
            saved.clear();
        } else {
            *saved = order
                .into_iter()
                .map(|index| SECTION_KEYS[index].to_owned())
                .collect();
        }
    }
    if ui
        .add_enabled(
            !saved.is_empty(),
            egui::Button::new(tr("Вернуть исходный порядок", "Reset order")),
        )
        .clicked()
    {
        saved.clear();
    }
}

fn section_button(
    ui: &mut egui::Ui,
    label: &str,
    icon: Lucide,
    selected: bool,
    depth: bool,
    glass: bool,
) -> egui::Response {
    let size = [ui.available_width(), 38.0];
    if glass {
        return glass_section_button(ui, size, label, icon, selected);
    }
    if !depth {
        return ui.add_sized(size, egui::Button::new(label).selected(selected));
    }

    let painter = ui.painter().clone();
    let shadow = painter.add(egui::Shape::Noop);
    let radius = egui::CornerRadius::same(8);
    let image = icon.size(16.0).image();
    let response = ui.add_sized(
        size,
        egui::Button::new((image, label, egui::Atom::grow()))
            .gap(8.0)
            .truncate()
            .image_tint_follows_text_color(true)
            .corner_radius(radius)
            .selected(selected),
    );
    let rect = response.rect;
    if ui.is_rect_visible(rect) {
        let pressed = response.is_pointer_button_down_on();
        if !pressed {
            painter.set(
                shadow,
                egui::Shape::rect_filled(
                    rect.translate(egui::vec2(0.0, 2.0)),
                    radius,
                    Color32::from_black_alpha(84),
                ),
            );
        }
        let rim = if pressed {
            16
        } else if response.hovered() || selected {
            70
        } else {
            39
        };
        let left = rect.left() + 9.0;
        let right = rect.right() - 9.0;
        let top = rect.top() + 2.0;
        let bottom = rect.bottom() - 2.0;
        painter.hline(
            left..=right,
            top,
            egui::Stroke::new(1.0, Color32::from_white_alpha(rim)),
        );
        painter.hline(
            left..=right,
            bottom,
            egui::Stroke::new(1.0, Color32::from_black_alpha(75)),
        );
    }
    response
}

fn glass_section_button(
    ui: &mut egui::Ui,
    size: [f32; 2],
    label: &str,
    icon: Lucide,
    selected: bool,
) -> egui::Response {
    use super::theme_ui::{self, Role};
    let painter = ui.painter().clone();
    let body = painter.add(egui::Shape::Noop);
    let optics = painter.add(egui::Shape::Noop);
    let rim = painter.add(egui::Shape::Noop);
    let shine = painter.add(egui::Shape::Noop);
    let image = icon.size(16.0).image();
    // A frameless egui button has no frame padding. Reserve room for the
    // curved ends inside the pill without changing the clickable rectangle.
    let cap_inset = egui::Atom {
        size: Some(egui::vec2(size[1] * 0.5 - 8.0, 0.0)),
        ..Default::default()
    };
    let response = ui.add_sized(
        size,
        egui::Button::new((
            cap_inset.clone(),
            image,
            label,
            egui::Atom::grow(),
            cap_inset,
        ))
        .gap(8.0)
        .truncate()
        .frame(false)
        .selected(selected)
        .image_tint_follows_text_color(true),
    );
    if ui.is_rect_visible(response.rect) {
        let pill = avilon_egui::tabs::Pill::new(response.rect);
        let active = selected || response.hovered();
        let (fill_role, border_role) = if active {
            (Role::Selection, Role::SelectionOutline)
        } else {
            (Role::Raised, Role::Border)
        };
        let fallback_fill = if active {
            ui.visuals().selection.bg_fill
        } else {
            Color32::from_gray(42)
        };
        let fallback_rim = if active || response.has_focus() {
            ui.visuals().selection.stroke.color
        } else {
            Color32::from_gray(100)
        };
        painter.set(
            body,
            pill.body(theme_ui::color(ui.ctx(), fill_role, fallback_fill)),
        );
        if let Some(shape) = theme_ui::optical_shape_for(ui.ctx(), pill.rect, pill.radius, selected)
        {
            painter.set(optics, shape);
        }
        let border = if response.has_focus() {
            fallback_rim
        } else {
            theme_ui::color(ui.ctx(), border_role, fallback_rim)
        };
        painter.set(rim, pill.rim(border));
        let highlight = if response.is_pointer_button_down_on() {
            15
        } else {
            42
        };
        painter.set(shine, pill.shine(Color32::from_white_alpha(highlight)));
    }
    response
}

#[derive(Clone, Copy)]
struct SearchEntry {
    section: usize,
    ru: &'static str,
    en: &'static str,
    group_ru: &'static str,
    group_en: &'static str,
}
include!("settings_search_index.rs");

fn search_results(query: &str) -> Vec<(SearchEntry, bool)> {
    let query = query.to_lowercase();
    let words: Vec<_> = query.split_whitespace().collect();
    if words.is_empty() {
        return Vec::new();
    }

    let matches = |text: &str| {
        let text = text.to_lowercase();
        words.iter().all(|word| text.contains(word))
    };
    let mut results = Vec::new();
    for &entry in SETTINGS_SEARCH_INDEX {
        let ((page_ru, page_en), _) = SECTIONS[entry.section];
        let title = format!("{} {}", entry.ru, entry.en);
        let title_matches = matches(&title);
        if title_matches
            || matches(&format!(
                "{title} {} {} {page_ru} {page_en}",
                entry.group_ru, entry.group_en
            ))
        {
            results.push((entry, false, title_matches));
        }
    }
    for action in katran::actions::DEFS
        .iter()
        .filter(|action| !action.id.starts_with("sort_"))
    {
        let en = english_shortcut_label(action.id, action.label);
        if matches(&format!("{} {en}", action.label)) {
            results.push((
                SearchEntry {
                    section: 1,
                    ru: action.label,
                    en,
                    group_ru: "",
                    group_en: "",
                },
                true,
                true,
            ));
        }
    }
    results.sort_by_key(|(_, _, title_matches)| !title_matches);
    results
        .into_iter()
        .map(|(entry, shortcut, _)| (entry, shortcut))
        .collect()
}

#[cfg(test)]
mod settings_search_tests {
    use super::*;

    #[test]
    fn searches_individual_settings_in_both_languages() {
        for (query, section, label) in [
            ("glass navigation buttons", 8, "Glass navigation buttons"),
            ("стеклянные кнопки навигации", 8, "Glass navigation buttons"),
            ("gpu acceleration", 0, "GPU acceleration for video"),
            ("downloads folder", 0, "Downloads folder"),
            ("notion", 7, "Notion"),
        ] {
            assert!(
                search_results(query)
                    .iter()
                    .any(|(entry, _)| entry.section == section && entry.en == label),
                "missing search result for {query}"
            );
        }
    }

    #[test]
    fn searches_individual_shortcut_commands() {
        assert!(
            search_results("rename")
                .iter()
                .any(|(entry, shortcut)| *shortcut && entry.section == 1 && entry.en == "Rename…")
        );
    }
}

fn navigation_keys(ctx: &egui::Context) -> (bool, i32) {
    let mut toggle_search = false;
    let mut direction = 0;
    ctx.input_mut(|input| {
        input.events.retain(|event| {
            let egui::Event::Key {
                key,
                physical_key,
                pressed: true,
                repeat,
                modifiers,
                ..
            } = event
            else {
                return true;
            };
            if !modifiers.ctrl || modifiers.alt || modifiers.mac_cmd {
                return true;
            }
            match key {
                egui::Key::ArrowUp if modifiers.shift => direction = -1,
                egui::Key::ArrowDown if modifiers.shift => direction = 1,
                _ if !modifiers.shift
                    && (*key == egui::Key::T || *physical_key == Some(egui::Key::T)) =>
                {
                    toggle_search |= !repeat;
                }
                _ => return true,
            }
            false
        });
    });
    (toggle_search, direction)
}

fn localized_shortcut_label<'a>(id: &str, russian: &'a str) -> &'a str {
    if super::i18n::is_english() {
        english_shortcut_label(id, russian)
    } else {
        russian
    }
}

fn english_shortcut_label<'a>(id: &str, russian: &'a str) -> &'a str {
    let direct = match id {
        "pods" => "Tab: Pods",
        "search_with_ai" => "Search with AI",
        "folder_favorites" => "Favorite folders",
        "folder_history" => "Folder history",
        "files" => "Tab: Files",
        "tables" => "Tab: Tables",
        "text" => "Tab: Text",
        "links" => "Tab: Links",
        "downloads" => "Tab: Downloads",
        "all" => "Tab: Folder",
        "images" => "Tab: Images",
        "screenshots" => "Tab: Screenshots",
        "tab_toggle" => "Folder / previous tab",
        "toggle_pinned_view" => "All / pinned in category",
        "capture" => "Toggle capture",
        "commands" => "Open commands",
        _ => "",
    };
    if !direct.is_empty() {
        return direct;
    }
    let english = katran::actions::english_label(id, "");
    if english.is_empty() { russian } else { english }
}

fn localized_tab_label(label: &str) -> &str {
    match label {
        "Folder" => super::i18n::tr("Folder", "Folder"),
        "Images" => super::i18n::tr("Изображения", "Images"),
        "Screenshots" => super::i18n::tr("Снимки экрана", "Screenshots"),
        "Downloads" => super::i18n::tr("Загрузки", "Downloads"),
        "Text" => super::i18n::tr("Текст", "Text"),
        "Links" => super::i18n::tr("Ссылки", "Links"),
        "Tables" => super::i18n::tr("Таблицы", "Tables"),
        "Pods" => super::i18n::tr("Символы", "Pods"),
        "Files" => super::i18n::tr("Файлы", "Files"),
        "Desktop" => super::i18n::tr("Рабочий стол", "Desktop"),
        "Translate" => "Translate",
        other => other,
    }
}

pub(super) fn localized_shelf_tab(tab: katran::interaction::ShelfTab) -> &'static str {
    use katran::interaction::ShelfTab;
    match tab {
        ShelfTab::All => super::i18n::tr("Folder", "Folder"),
        ShelfTab::Images => super::i18n::tr("Изображения", "Images"),
        ShelfTab::Screenshots => super::i18n::tr("Снимки экрана", "Screenshots"),
        ShelfTab::Downloads => super::i18n::tr("Загрузки", "Downloads"),
        ShelfTab::Text => super::i18n::tr("Текст", "Text"),
        ShelfTab::Links => super::i18n::tr("Ссылки", "Links"),
        ShelfTab::Tables => super::i18n::tr("Таблицы", "Tables"),
        ShelfTab::Pods => super::i18n::tr("Символы", "Pods"),
        ShelfTab::Files => super::i18n::tr("Файлы", "Files"),
        ShelfTab::Desktop => super::i18n::tr("Рабочий стол", "Desktop"),
        ShelfTab::Translate => "Translate",
        ShelfTab::Pages => "Pages",
    }
}

fn folder_gpu_checkbox(ui: &mut egui::Ui, enabled: &mut bool) -> egui::Response {
    ui.checkbox(enabled, super::i18n::tr("Использовать GPU", "Use GPU"))
}

fn selection_settings(ui: &mut egui::Ui, theme: &mut katran::theme::ThemePreferences) -> bool {
    let mut changed = false;
    SettingsRow::show(
        ui,
        super::i18n::tr("Цвет выделения", "Selection color"),
        super::i18n::tr(
            "Отдельный цвет выбранных карточек. По умолчанию — цвет темы.",
            "Custom color for selected cards. Defaults to the theme color.",
        ),
        |ui| {
            let fallback = if theme.preset == katran::theme::Preset::BlueExperimental {
                theme.accent.unwrap_or([107, 174, 255])
            } else {
                let c = ui.visuals().selection.stroke.color;
                [c.r(), c.g(), c.b()]
            };
            let mut color = theme.selection.unwrap_or(fallback);
            ui.horizontal_wrapped(|ui| {
                if ui.color_edit_button_srgb(&mut color).changed() {
                    theme.selection = Some(color);
                    changed = true;
                }
                if ui
                    .button(super::i18n::tr("Цвет темы", "Theme color"))
                    .on_hover_text(super::i18n::tr(
                        "Сбросить собственный цвет выделения",
                        "Reset custom selection color",
                    ))
                    .clicked()
                {
                    theme.selection = None;
                    changed = true;
                }
            });
        },
    );
    SettingsRow::show(
        ui,
        super::i18n::tr("Интенсивность выделения", "Selection intensity"),
        super::i18n::tr(
            "Оттенок заливки и света в оптике. При 0 остаётся контур.",
            "Controls fill and optical lighting. At 0, only the outline remains.",
        ),
        |ui| {
            let available = ui.available_width();
            ui.spacing_mut().slider_width = (available - 64.0).clamp(80.0, 180.0);
            changed |= super::ui_foundation::slider(
                ui,
                true,
                egui::Slider::new(&mut theme.selection_intensity, 0..=100).suffix(" %"),
            )
            .changed();
        },
    );
    changed
}

#[cfg(test)]
mod selection_layout_tests {
    use super::*;
    #[test]
    fn selection_controls_stay_inside_narrow_and_scaled_settings() {
        for width in [280.0, 580.0, 900.0] {
            for scale in [1.0, 1.5, 2.0] {
                let ctx = egui::Context::default();
                ctx.set_pixels_per_point(scale);
                let mut theme = katran::theme::ThemePreferences::default();
                let mut area = egui::Rect::NOTHING;
                let mut boundary = egui::Rect::NOTHING;
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(1100.0, 900.0),
                        )),
                        ..Default::default()
                    },
                    |ui| {
                        ui.scope_builder(
                            egui::UiBuilder::new()
                                .max_rect(egui::Rect::from_min_size(
                                    ui.cursor().min,
                                    egui::vec2(width, 700.0),
                                ))
                                .layout(egui::Layout::top_down(egui::Align::Min)),
                            |ui| {
                                ui.set_width(width);
                                ui.set_max_width(width);
                                boundary = ui.max_rect();
                                selection_settings(ui, &mut theme);
                                area = ui.min_rect();
                            },
                        );
                    },
                );
                out.textures_delta.clear();
                assert!(
                    area.right() <= boundary.right() + 1.0,
                    "width={width}, scale={scale}: {area:?} exceeds {boundary:?}"
                );
            }
        }
    }
}
fn optical_settings(ui: &mut egui::Ui, theme: &mut katran::theme::ThemePreferences) -> bool {
    let mut changed = false;
    let mut enabled = theme.optical_strength > 0;
    SettingsRow::show(
        ui,
        super::i18n::tr("Оптика элементов · GPU", "Element optics · GPU"),
        super::i18n::tr(
            "Преломление фона под карточками и меню. Нужны лилии или собственный фон.",
            "Refract the background beneath cards and menus. Requires a lily or custom background.",
        ),
        |ui| {
            if ui
                .checkbox(&mut enabled, super::i18n::tr("Включить", "Enable"))
                .changed()
            {
                theme.optical_strength = if enabled { 65 } else { 0 };
                changed = true;
            }
        },
    );
    if enabled {
        for (title, description, value, max) in [
            (
                super::i18n::tr("Сила эффекта", "Effect strength"),
                super::i18n::tr(
                    "Общая выраженность оптики.",
                    "Overall strength of the optical effect.",
                ),
                &mut theme.optical_strength,
                100,
            ),
            (
                super::i18n::tr("Преломление", "Refraction"),
                super::i18n::tr(
                    "Искажение фона у краёв элемента.",
                    "Background distortion at the element's edges.",
                ),
                &mut theme.optical_refraction,
                200,
            ),
            (
                super::i18n::tr("Размытие", "Blur"),
                super::i18n::tr(
                    "Мягкость фона внутри стекла.",
                    "Softness of the background inside the glass.",
                ),
                &mut theme.optical_blur,
                200,
            ),
            (
                super::i18n::tr("Краевые блики", "Edge highlights"),
                super::i18n::tr(
                    "Яркость направленного света на границах.",
                    "Brightness of directional light at the edges.",
                ),
                &mut theme.optical_highlight,
                200,
            ),
            (
                super::i18n::tr("Разделение цветов", "Chromatic separation"),
                super::i18n::tr(
                    "Цветовые края преломления.",
                    "Color fringing at refracted edges.",
                ),
                &mut theme.optical_chromatic,
                200,
            ),
        ] {
            SettingsRow::show(ui, title, description, |ui| {
                changed |= super::ui_foundation::slider(
                    ui,
                    true,
                    egui::Slider::new(value, if max == 100 { 1 } else { 0 }..=max).suffix(" %"),
                )
                .changed();
            });
        }
    }
    changed
}
fn call(api: &mut Service, command: Command) -> serde_json::Value {
    api.execute(Request {
        api_version: 1,
        request_id: "settings-ui".into(),
        command,
    })
}

fn gallery_animation_settings(ui: &mut egui::Ui, draft: &mut Settings) {
    use super::i18n::tr;
    let styles = [
        (GalleryReveal::Off, tr("Выключено", "Off")),
        (GalleryReveal::Fade, tr("Из дымки", "Fade in")),
        (GalleryReveal::Rise, tr("Подъём", "Rise")),
        (GalleryReveal::Grow, tr("Расширение", "Grow")),
        (GalleryReveal::Unfold, tr("Разворот", "Unfold")),
    ];
    SettingsRow::show(
        ui,
        tr("Появление миниатюр", "Thumbnail entrance"),
        "",
        |ui| {
            let label = styles
                .iter()
                .find(|(style, _)| *style == draft.gallery_reveal)
                .map_or(styles[0].1, |(_, label)| *label);
            egui::ComboBox::from_id_salt("gallery-entrance")
                .selected_text(label)
                .show_ui(ui, |ui| {
                    for (style, label) in styles {
                        ui.selectable_value(&mut draft.gallery_reveal, style, label);
                    }
                });
        },
    );
    SettingsRow::show(
        ui,
        tr(
            "Длительность анимации галереи",
            "Gallery animation duration",
        ),
        "",
        |ui| {
            super::ui_foundation::slider(
                ui,
                draft.gallery_reveal != GalleryReveal::Off,
                egui::Slider::new(&mut draft.gallery_reveal_ms, 100..=600).suffix(tr(" мс", " ms")),
            );
        },
    );
}
fn merge_tab_settings(draft: &mut Settings, current: &Settings) {
    draft.tab_order = current.tab_order.clone();
    draft.hidden_tabs = current.hidden_tabs.clone();
    draft.tab_hotkeys = current.tab_hotkeys.clone();
    draft.downloads_enabled = current.downloads_enabled;
    draft.text_enabled = current.text_enabled;
    draft.links_enabled = current.links_enabled;
    draft.tables_enabled = current.tables_enabled;
    draft.pods_enabled = current.pods_enabled;
    draft.theme = current.theme.clone();
    draft.desktop_wallpaper_id = current.desktop_wallpaper_id.clone();
    draft.sort = current.sort;
    draft.video_gpu_acceleration = current.video_gpu_acceleration;
}
fn save_general_settings(api: &mut Service, draft: &Settings) -> Result<(Settings, bool), String> {
    let response = call(api, Command::GetSettings);
    let current: Settings = serde_json::from_value(response["result"].clone()).map_err(|_| {
        response["error"]["message"]
            .as_str()
            .unwrap_or("Could not read settings")
            .to_owned()
    })?;
    let mut settings = draft.clone();
    merge_tab_settings(&mut settings, &current);
    let resize_changed = settings.window_resizable != current.window_resizable;
    if serde_json::to_value(&settings).ok() != serde_json::to_value(&current).ok() {
        let saved = call(
            api,
            Command::SetSettings {
                settings: settings.clone(),
            },
        );
        if saved["ok"] != true {
            return Err(saved["error"]["message"]
                .as_str()
                .unwrap_or("Save failed")
                .to_owned());
        }
    }
    Ok((settings, resize_changed))
}
fn save_video_gpu_preference(api: &mut Service, requested: bool) -> Result<bool, String> {
    let response = call(api, Command::GetSettings);
    let mut current: Settings = serde_json::from_value(response["result"].clone())
        .map_err(|_| "Could not read settings".to_owned())?;
    current.video_gpu_acceleration = requested;
    let result = call(api, Command::SetSettings { settings: current });
    if result["ok"] != true {
        return Err(result["error"]["message"]
            .as_str()
            .unwrap_or("Save failed")
            .to_owned());
    }
    Ok(requested)
}
fn apply_theme(
    api: &mut Service,
    draft: &mut Option<Settings>,
    theme: katran::theme::ThemePreferences,
) -> Result<(), String> {
    let response = call(api, Command::SetTheme { theme });
    if response["ok"] != true {
        return Err(response["error"]["message"]
            .as_str()
            .unwrap_or(super::i18n::tr(
                "Не удалось применить тему",
                "Could not apply theme",
            ))
            .into());
    }
    let current = serde_json::from_value(response["result"]["current"].clone()).map_err(|_| {
        super::i18n::tr(
            "Не удалось прочитать применённую тему",
            "Could not read applied theme",
        )
        .to_string()
    })?;
    if let Some(draft) = draft.as_mut() {
        draft.theme = current;
    }
    Ok(())
}
impl State {
    fn switch_section(&mut self, index: usize) {
        if index == 6 && self.section != 6 {
            self.ai_components = None;
            self.ai_last_poll = None;
            self.ai_error.clear();
        }
        if index != 7 {
            self.notion_token.clear();
        }
        self.section = index;
        if index != 2
            && self.tab_hotkey_target.is_some()
            && self
                .editor
                .as_ref()
                .is_some_and(|editor| editor.uses_confirmation())
        {
            if let Some(tab) = self.tab_hotkey_target.take() {
                self.tab_hotkey_statuses.remove(&tab);
            }
            self.editor = None;
        }
        if self.tab_hotkey_target.is_none() {
            self.editor = None;
        }
    }

    fn refresh_ai_components(&mut self, api: &mut Service) {
        let result = call(api, Command::AiComponentsStatus);
        self.ai_last_poll = Some(Instant::now());
        if result["ok"] == true {
            self.ai_components = Some(result["result"].clone());
            self.ai_error.clear();
        } else {
            self.ai_components = None;
            self.ai_error = result["error"]["message"]
                .as_str()
                .unwrap_or(super::i18n::tr(
                    "Не удалось проверить компоненты",
                    "Could not check components",
                ))
                .into();
        }
    }

    fn show_ai_components(&mut self, ui: &mut egui::Ui, api: &mut Service) {
        use katran::ai_components::{Action, Component};
        if self.ai_last_poll.is_none() {
            self.refresh_ai_components(api);
        }
        let running = self
            .ai_components
            .as_ref()
            .and_then(|v| v["components"].as_array())
            .is_some_and(|items| {
                items
                    .iter()
                    .any(|item| item["operation"]["state"] == "running")
            });
        if running {
            let elapsed = self.ai_last_poll.map(|at| at.elapsed()).unwrap_or_default();
            if elapsed >= Duration::from_secs(1) {
                self.refresh_ai_components(api);
                ui.ctx().request_repaint_after(Duration::from_secs(1));
            } else {
                ui.ctx()
                    .request_repaint_after(Duration::from_secs(1) - elapsed);
            }
        }
        ui.label(super::i18n::tr("Компоненты необязательны и устанавливаются только по вашему запросу. Обычный поиск работает без них.", "Components are optional and installed only when you request them. Ordinary search works without them."));
        ui.weak(super::i18n::tr(
            "Кнопки установки и проверки открывают отдельный терминал с журналом.",
            "Install and Verify open a separate terminal with a log.",
        ));
        if ui
            .button(super::i18n::tr("Обновить статусы", "Refresh status"))
            .clicked()
        {
            self.refresh_ai_components(api);
        }
        if !self.ai_error.is_empty() {
            ui.colored_label(Color32::LIGHT_RED, &self.ai_error);
        }
        let components = self.ai_components.clone();
        let mut requested = None;
        let mut draw_operation = |ui: &mut egui::Ui, component: Component| {
            let item = components
                .as_ref()
                .and_then(|value| value["components"].as_array())
                .and_then(|items| {
                    items
                        .iter()
                        .find(|item| item["component"] == component.name())
                });
            if let Some(item) = item {
                let operation = &item["operation"];
                let receipt = &operation["receipt"];
                if item["files_found"] != true {
                    ui.weak(super::i18n::tr(
                        "Комплект неполный",
                        "Component files are incomplete",
                    ));
                } else if receipt["verified"] != true {
                    ui.weak(super::i18n::tr(
                        "Файлы найдены, требуется проверка",
                        "Files found; verification required",
                    ));
                }
                if operation["state"] == "running" {
                    ui.label(super::i18n::tr(
                        "Операция выполняется в отдельном терминале…",
                        "Operation running in a separate terminal…",
                    ));
                } else if operation["state"] == "unknown" {
                    ui.colored_label(
                        Color32::LIGHT_RED,
                        super::i18n::tr(
                            "Результат неизвестен; проверьте журнал",
                            "Result unknown; check the log",
                        ),
                    );
                }
                if receipt.is_object() {
                    let timestamp = receipt["completed_at"].as_str().unwrap_or("");
                    if receipt["state"] == "succeeded" && receipt["verified"] == true {
                        ui.label(format!(
                            "{} {timestamp}",
                            super::i18n::tr(
                                "Последняя проверка прошла:",
                                "Last verification passed:"
                            )
                        ));
                    } else if receipt["code"] == "model_missing" {
                        ui.label(super::i18n::tr("CUDA-компонент установлен; для проверки установите модель Folder или Emoji AI.", "CUDA component installed; install the Folder or Emoji AI model to verify it."));
                    } else {
                        ui.colored_label(
                            Color32::LIGHT_RED,
                            format!(
                                "{} {}",
                                super::i18n::tr("Последняя операция:", "Last operation:"),
                                receipt["message"].as_str().unwrap_or(super::i18n::tr(
                                    "не удалось проверить",
                                    "verification failed"
                                ))
                            ),
                        );
                    }
                }
                if let Some(path) = receipt["log_path"]
                    .as_str()
                    .or_else(|| operation["log_path"].as_str())
                {
                    ui.weak(super::i18n::tr("Журнал", "Log"));
                    ui.add(
                        egui::Label::new(super::info_bar::friendly_path(path))
                            .selectable(true)
                            .wrap(),
                    );
                }
                let available =
                    item["installer_available"] == true && operation["state"] != "running";
                if item["installer_available"] != true {
                    ui.weak(super::i18n::tr(
                        "Установщик недоступен в этой сборке",
                        "Installer unavailable in this build",
                    ));
                }
                ui.horizontal(|ui| {
                    let install = ui.add_enabled(
                        available,
                        egui::Button::new(super::i18n::tr("Установить", "Install")),
                    );
                    #[cfg(test)]
                    ui.ctx().data_mut(|data| {
                        data.insert_temp(
                            egui::Id::new(("ai-install", component.name())),
                            install.rect,
                        )
                    });
                    if install.clicked() {
                        requested = Some((component, Action::Install));
                    }
                    if ui
                        .add_enabled(
                            available,
                            egui::Button::new(super::i18n::tr("Проверить", "Verify")),
                        )
                        .clicked()
                    {
                        requested = Some((component, Action::Verify));
                    }
                });
            } else {
                ui.weak(super::i18n::tr("Статус недоступен", "Status unavailable"));
            }
        };
        let translate = self
            .ai_components
            .as_ref()
            .and_then(|v| v.get("image_translate"))
            .cloned();
        SettingsSection::group(
            ui,
            super::i18n::tr("Перевод изображений", "Image translation"),
            |ui| {
                draw_operation(ui, Component::Translate);
                ui.hyperlink_to(
                    super::i18n::tr(
                        "Инструкция по настройке перевода",
                        "Translation setup guide",
                    ),
                    "https://github.com/LilyAvelis/Katran/blob/v4.0.0/docs/ai-setup.md#translate",
                );
                if let Some(status) = translate.as_ref() {
                    if let Some(model) = status["model"].as_str() {
                        ui.label(format!("{}: {model}", super::i18n::tr("Модель", "Model")));
                    }
                    for (code, language) in [
                        ("ja", super::i18n::tr("Японский", "Japanese")),
                        (
                            "zh",
                            super::i18n::tr("Китайский (упрощённый)", "Simplified Chinese"),
                        ),
                        (
                            "zh-hant",
                            super::i18n::tr("Китайский (традиционный)", "Traditional Chinese"),
                        ),
                        ("ko", super::i18n::tr("Корейский", "Korean")),
                    ] {
                        let source = &status["sources"][code];
                        let availability = match source["ready"].as_bool() {
                            Some(true) => super::i18n::tr("Компоненты найдены", "Components found"),
                            Some(false) => super::i18n::tr("Недоступно", "Unavailable"),
                            None => super::i18n::tr("Статус недоступен", "Status unavailable"),
                        };
                        ui.label(format!("{language}: {availability}"));
                        if let Some(message) = source["message"].as_str().filter(|s| !s.is_empty())
                        {
                            ui.weak(message);
                        }
                    }
                    if let Some(error) = status["error"]
                        .as_str()
                        .or_else(|| status["error"]["message"].as_str())
                    {
                        ui.colored_label(Color32::LIGHT_RED, error);
                    }
                } else {
                    ui.weak(super::i18n::tr("Статус недоступен", "Status unavailable"));
                }
                ui.label(super::i18n::tr(
                    "Язык перевода: английский",
                    "Translation language: English",
                ));
                if let Some(draft) = self.draft.as_mut() {
                    ui.checkbox(
                        &mut draft.translation_numbered_only,
                        super::i18n::tr("Только номера", "Numbered annotations only"),
                    );
                    ui.weak(super::i18n::tr(
                        "Сохраняет исходный текст в бабблах. Переводы идут в карточки с парными номерами.",
                        "Keep the original lettering in the bubbles and put translations in matching numbered cards.",
                    ));
                }
            },
        );
        let upscale = self
            .ai_components
            .as_ref()
            .and_then(|v| v.get("image_upscale"));
        SettingsSection::group(
            ui,
            super::i18n::tr("Увеличение изображений", "Image upscaling"),
            |ui| {
                draw_operation(ui, Component::Upscale);
                ui.hyperlink_to(
                    super::i18n::tr(
                        "Инструкция по настройке увеличения",
                        "Upscaling setup guide",
                    ),
                    "https://github.com/LilyAvelis/Katran/blob/v4.0.0/docs/ai-setup.md#upscale",
                );
                if let Some(upscale) = upscale {
                    let found = |value: bool| {
                        if value {
                            super::i18n::tr("Найден", "Found")
                        } else {
                            super::i18n::tr("Не найден", "Not found")
                        }
                    };
                    ui.label(format!(
                        "{}: {}",
                        super::i18n::tr("Среда запуска", "Runtime"),
                        found(upscale["runtime_found"] == true)
                    ));
                    if let Some(models) = upscale["models"].as_array() {
                        for model in models {
                            if let Some(filename) = model["filename"].as_str() {
                                ui.label(format!(
                                    "{}: {}",
                                    filename,
                                    found(model["found"] == true)
                                ));
                            }
                        }
                    }
                    ui.weak(super::i18n::tr(
                        "Наличие файлов не подтверждает успешную работу модели.",
                        "File presence does not verify inference.",
                    ));
                } else {
                    ui.weak(super::i18n::tr("Статус недоступен", "Status unavailable"));
                }
            },
        );
        for (component, title, description) in [
            (
                Component::Emoji,
                super::i18n::tr("Поиск эмодзи с AI", "Emoji AI search"),
                super::i18n::tr(
                    "Локальный смысловой поиск по каталогу эмодзи.",
                    "Local semantic search in the emoji catalogue.",
                ),
            ),
            (
                Component::Folder,
                super::i18n::tr("Нейропоиск Folder", "Folder neural search"),
                super::i18n::tr(
                    "Локальный поиск папок по смыслу. Поддерживается ранее установленная модель Emoji AI.",
                    "Local semantic folder search. A previously installed Emoji AI model is supported.",
                ),
            ),
            (
                Component::FolderGpu,
                super::i18n::tr("Дополнительный CUDA-компонент", "Optional CUDA component"),
                super::i18n::tr(
                    "Ускоряет нейроиндексацию Folder на совместимом GPU. Требуется отдельный компонент.",
                    "Accelerates Folder neural indexing on a compatible GPU. A separate component is required.",
                ),
            ),
        ] {
            SettingsSection::group(ui, title, |ui| {
                ui.label(description);
                draw_operation(ui, component);
                if component == Component::FolderGpu
                    && let Some(draft) = self.draft.as_mut()
                {
                    ui.add_space(6.0);
                    folder_gpu_checkbox(ui, &mut draft.folder_ai_gpu);
                }
            });
        }
        if let Some((component, action)) = requested {
            let response = call(api, Command::LaunchAiComponent { component, action });
            if response["ok"] == true {
                self.refresh_ai_components(api);
                ui.ctx().request_repaint_after(Duration::from_secs(1));
            } else {
                self.ai_error = response["error"]["message"]
                    .as_str()
                    .unwrap_or(super::i18n::tr(
                        "Не удалось открыть терминал",
                        "Could not open terminal",
                    ))
                    .into();
            }
        }
    }
    pub(super) fn background_busy(&self) -> bool {
        self.picker.is_some()
            || self.background_job.is_some()
            || self.video_picker.is_some()
            || self.video_job.is_some()
            || self.media_job.is_some()
            || self.font_picker.is_some()
            || self.font_job.is_some()
    }
    pub(super) fn take_restart_requested(&mut self) -> bool {
        std::mem::take(&mut self.restart_requested)
    }
    pub(super) fn take_link_refresh_requested(&mut self) -> bool {
        std::mem::take(&mut self.refresh_links_requested)
    }

    pub fn set_overlay_status(&mut self, status: String) {
        self.overlay_status = status;
    }
    pub fn set_tab_hotkey_statuses(
        &mut self,
        statuses: std::collections::BTreeMap<katran::interaction::ShelfTab, String>,
    ) {
        self.tab_hotkey_statuses = statuses;
    }
    pub fn take_overlay_retry(&mut self) -> bool {
        std::mem::take(&mut self.overlay_retry)
    }
    pub fn is_recording_overlay(&self) -> bool {
        self.editor.is_some()
    }
    fn tick_background(&mut self, api: &mut Service, ctx: &egui::Context) {
        if let Some(picker) = &self.picker {
            match picker.try_recv() {
                Ok(result) => {
                    self.picker = None;
                    match result {
                        Ok(Some(path)) => {
                            let response = call(
                                api,
                                Command::BeginJob {
                                    command: Box::new(Command::ImportThemeBackground { path }),
                                },
                            );
                            self.background_job = response["result"]["job_id"]
                                .as_u64()
                                .map(katran::domain_jobs::JobId);
                            if response["ok"] != true {
                                self.error = response["error"]["message"]
                                    .as_str()
                                    .unwrap_or(super::i18n::tr(
                                        "Не удалось импортировать фон",
                                        "Could not import background",
                                    ))
                                    .into();
                            }
                        }
                        Ok(None) => {}
                        Err(error) => self.error = error,
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(50))
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.picker = None;
                    self.error = super::i18n::tr(
                        "Диалог выбора изображения завершился без результата",
                        "The image picker closed without a result",
                    )
                    .into();
                }
            }
        }
        if let Some(job_id) = self.background_job {
            let response = call(api, Command::PollJob { job_id });
            let status = &response["result"];
            match status["state"].as_str() {
                Some("queued" | "running" | "ready") => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(50))
                }
                Some("succeeded") => {
                    self.background_job = None;
                    ctx.request_repaint();
                    if let Some(id) = status["result"]["id"].as_str() {
                        let current = call(api, Command::Themes);
                        if let Ok(mut theme) =
                            serde_json::from_value::<katran::theme::ThemePreferences>(
                                current["result"]["current"].clone(),
                            )
                        {
                            theme.custom_background = Some(id.to_owned());
                            theme.lily_background = None;
                            theme.video_background = None;
                            theme.video_enabled = Some(false);
                            self.error = apply_theme(api, &mut self.draft, theme)
                                .err()
                                .unwrap_or_default();
                            self.custom_backgrounds = None;
                        }
                    }
                }
                _ => {
                    self.background_job = None;
                    self.error = status["error"]["message"]
                        .as_str()
                        .or_else(|| response["error"]["message"].as_str())
                        .unwrap_or(super::i18n::tr(
                            "Импорт фона отменён или не выполнен",
                            "Background import was canceled or failed",
                        ))
                        .into();
                }
            }
        }
    }
    fn tick_video(&mut self, api: &mut Service, ctx: &egui::Context) {
        if let Some(picker) = &self.video_picker {
            match picker.try_recv() {
                Ok(result) => {
                    self.video_picker = None;
                    match result {
                        Ok(Some(path)) => {
                            let response = call(
                                api,
                                Command::BeginJob {
                                    command: Box::new(Command::ImportVideoBackground { path }),
                                },
                            );
                            self.video_job = response["result"]["job_id"]
                                .as_u64()
                                .map(katran::domain_jobs::JobId);
                            if response["ok"] != true || self.video_job.is_none() {
                                self.error = response["error"]["message"]
                                    .as_str()
                                    .unwrap_or(super::i18n::tr(
                                        "Не удалось начать импорт видео",
                                        "Could not start video import",
                                    ))
                                    .into();
                            } else {
                                ctx.request_repaint_after(std::time::Duration::from_millis(50));
                            }
                        }
                        Ok(None) => {}
                        Err(error) => self.error = error,
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(50))
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.video_picker = None;
                    self.error = super::i18n::tr(
                        "Диалог выбора видео завершился без результата",
                        "The video picker closed without a result",
                    )
                    .into();
                }
            }
        }
        if let Some(job_id) = self.video_job {
            let response = call(api, Command::PollJob { job_id });
            let status = &response["result"];
            match status["state"].as_str() {
                Some("queued" | "running" | "ready") => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(50))
                }
                Some("succeeded") => {
                    self.video_job = None;
                    if let Some(id) = status["result"]["id"].as_str() {
                        let current = call(api, Command::Themes);
                        if let Ok(mut theme) =
                            serde_json::from_value::<katran::theme::ThemePreferences>(
                                current["result"]["current"].clone(),
                            )
                        {
                            theme.video_background = Some(id.to_owned());
                            theme.video_enabled = Some(true);
                            theme.lily_background = None;
                            theme.custom_background = None;
                            self.error = apply_theme(api, &mut self.draft, theme)
                                .err()
                                .unwrap_or_default();
                            self.video_backgrounds = None;
                        } else {
                            self.error = super::i18n::tr(
                                "Не удалось прочитать текущую тему",
                                "Could not read current theme",
                            )
                            .into();
                        }
                    } else {
                        self.error = super::i18n::tr(
                            "Импорт видео не вернул идентификатор",
                            "Video import returned no identifier",
                        )
                        .into();
                    }
                    ctx.request_repaint();
                }
                _ => {
                    self.video_job = None;
                    self.error = status["error"]["message"]
                        .as_str()
                        .or_else(|| response["error"]["message"].as_str())
                        .unwrap_or(super::i18n::tr(
                            "Импорт видео отменён или не выполнен",
                            "Video import was canceled or failed",
                        ))
                        .into();
                }
            }
        }
    }
    fn tick_media(&mut self, api: &mut Service, ctx: &egui::Context) {
        if let Some(job_id) = self.media_job {
            let response = call(api, Command::PollJob { job_id });
            let status = &response["result"];
            match status["state"].as_str() {
                Some("queued" | "running" | "ready") => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(50));
                }
                Some("succeeded") => {
                    self.media_job = None;
                    self.media_runtime = None;
                    self.error.clear();
                    ctx.request_repaint();
                }
                _ => {
                    self.media_job = None;
                    self.error = status["error"]["message"]
                        .as_str()
                        .or_else(|| response["error"]["message"].as_str())
                        .unwrap_or(super::i18n::tr(
                            "Не удалось подготовить компоненты видео",
                            "Could not prepare video components",
                        ))
                        .into();
                    ctx.request_repaint();
                }
            }
        }
    }
    fn tick_font(&mut self, api: &mut Service, ctx: &egui::Context) {
        if let Some(picker) = &self.font_picker {
            match picker.try_recv() {
                Ok(result) => {
                    self.font_picker = None;
                    match result {
                        Ok(Some(path)) => {
                            let response = call(
                                api,
                                Command::BeginJob {
                                    command: Box::new(Command::ImportEmojiFont { path }),
                                },
                            );
                            self.font_job = response["result"]["job_id"]
                                .as_u64()
                                .map(katran::domain_jobs::JobId);
                            if response["ok"] != true || self.font_job.is_none() {
                                self.error = response["error"]["message"]
                                    .as_str()
                                    .unwrap_or(super::i18n::tr(
                                        "Не удалось начать импорт шрифта",
                                        "Could not start font import",
                                    ))
                                    .into();
                            } else {
                                ctx.request_repaint_after(std::time::Duration::from_millis(50));
                            }
                        }
                        Ok(None) => {}
                        Err(error) => self.error = error,
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(50))
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.font_picker = None;
                    self.error = super::i18n::tr(
                        "Диалог выбора шрифта завершился без результата",
                        "The font picker closed without a result",
                    )
                    .into();
                }
            }
        }
        if let Some(job_id) = self.font_job {
            let response = call(api, Command::PollJob { job_id });
            let status = &response["result"];
            match status["state"].as_str() {
                Some("queued" | "running" | "ready") => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(50))
                }
                Some("succeeded") => {
                    self.font_job = None;
                    if let Some(id) = status["result"]["id"].as_str() {
                        if let Some(draft) = self.draft.as_mut() {
                            draft.emoji_font = id.to_owned();
                            self.pending_save = Some(Instant::now() + AUTOSAVE_DELAY);
                        }
                        self.emoji_fonts = None;
                        self.error = super::i18n::tr(
                            "Шрифт добавлен; настройки применятся автоматически.",
                            "Font added; settings will apply automatically.",
                        )
                        .into();
                    } else {
                        self.error = super::i18n::tr(
                            "Импорт шрифта не вернул идентификатор",
                            "Font import returned no identifier",
                        )
                        .into();
                    }
                    ctx.request_repaint();
                }
                _ => {
                    self.font_job = None;
                    self.error = status["error"]["message"]
                        .as_str()
                        .or_else(|| response["error"]["message"].as_str())
                        .unwrap_or(super::i18n::tr(
                            "Импорт шрифта отменён или не выполнен",
                            "Font import was canceled or failed",
                        ))
                        .into();
                }
            }
        }
    }
    fn show_integrations(&mut self, ui: &mut egui::Ui, api: &mut Service) {
        use super::i18n::tr;
        let configured = *self.notion_configured.get_or_insert_with(|| {
            call(api, Command::NotionStatus)["result"]["configured"] == true
        });
        SettingsSection::group(ui, "Notion", |ui| {
            ui.label(tr(
                "Создайте внутреннюю интеграцию с правом Read content и подключите к ней страницы.",
                "Create an internal integration with Read content and connect your pages to it.",
            ));
            ui.hyperlink_to(
                tr("Настроить интеграцию Notion", "Manage Notion integrations"),
                "https://www.notion.so/my-integrations",
            );
            ui.label(if configured {
                tr("Токен сохранён в Windows", "Token stored in Windows")
            } else {
                tr("Токен не настроен", "No token configured")
            });
            let field = ui.add(super::ui_foundation::text_field(
                egui::TextEdit::singleline(&mut self.notion_token)
                    .password(true)
                    .hint_text(tr(
                        "Токен внутренней интеграции",
                        "Internal integration token",
                    )),
            ));
            let save = ui
                .add_enabled(
                    !self.notion_token.trim().is_empty(),
                    egui::Button::new(tr("Сохранить токен", "Save token")),
                )
                .clicked();
            let remove = ui
                .add_enabled(configured, egui::Button::new(tr("Отключить", "Disconnect")))
                .clicked();
            if save || remove {
                let input = std::mem::take(&mut self.notion_token);
                // The password editor's undo history can retain the previous contents.
                egui::widgets::text_edit::TextEditState::default().store(ui.ctx(), field.id);
                let token = save.then_some(katran::notion::Token(input));
                let reply = call(api, Command::SetNotionToken { token });
                self.notion_error.clear();
                if reply["ok"] == true {
                    self.notion_configured = Some(reply["result"]["configured"] == true);
                } else {
                    self.notion_error = reply["error"]["message"]
                        .as_str()
                        .unwrap_or(tr(
                            "Не удалось обновить токен",
                            "Could not update the token",
                        ))
                        .into();
                }
            }
            if !self.notion_error.is_empty() {
                ui.colored_label(Color32::LIGHT_RED, &self.notion_error);
            }
        });
    }

    pub fn show(&mut self, ctx: &egui::Context, api: &mut Service) -> bool {
        self.tick_background(api, ctx);
        self.tick_video(api, ctx);
        self.tick_media(api, ctx);
        self.tick_font(api, ctx);
        self.updates.tick(api, ctx);
        let interaction = call(api, Command::Interaction);
        let open = interaction["result"]["settings_open"] == true;
        if !open {
            if !self.tags.flush(api) {
                return false;
            }
            if self.editor.is_some() {
                ctx.request_repaint();
            }
            self.tags.reset();
            self.action_menu = Default::default();
            self.confirm_history = false;
            self.draft = None;
            self.pending_save = None;
            self.custom_backgrounds = None;
            self.video_backgrounds = None;
            self.media_runtime = None;
            self.emoji_fonts = None;
            self.sharex_folder.clear();
            self.snipping_tool_folder.clear();
            self.downloads_folder.clear();
            self.editor = None;
            self.tab_hotkey_target = None;
            self.requested_section = None;
            self.ai_components = None;
            self.ai_last_poll = None;
            self.ai_error.clear();
            self.notion_configured = None;
            self.notion_token.clear();
            self.notion_error.clear();
            return false;
        }
        let requested = interaction["result"]["settings_section"]
            .as_u64()
            .unwrap_or(0) as usize;
        let jump_to_actions =
            requested == INTERFACE_SETTINGS_SECTION && self.requested_section != Some(requested);
        if self.requested_section != Some(requested) {
            self.section = requested;
            self.requested_section = Some(requested);
        }
        if jump_to_actions {
            self.query.clear();
        }
        if self.draft.is_none() {
            self.draft =
                serde_json::from_value(call(api, Command::GetSettings)["result"].clone()).ok();
        }
        if let Some(draft) = self.draft.as_ref()
            && self.sharex_folder.is_empty()
        {
            self.sharex_folder = draft
                .sharex_folder
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
        }
        if let Some(draft) = self.draft.as_ref()
            && self.snipping_tool_folder.is_empty()
        {
            self.snipping_tool_folder = draft
                .snipping_tool_folder
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
        }
        if let Some(draft) = self.draft.as_ref()
            && self.downloads_folder.is_empty()
        {
            self.downloads_folder = draft
                .downloads_folder
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
        }
        let logger = api.logger();
        let mut close = false;
        let mut tabs_changed = false;
        let mut global_intent = None;
        let mut theme_intent = None;
        let mut explicit_save = false;
        let mut font_changed = false;
        let mut refresh_source = None;
        let mut path_editing = false;
        let mut video_gpu_intent = None;
        let sidebar_depth = self
            .draft
            .as_ref()
            .is_some_and(|draft| draft.settings_sidebar_depth);
        let sidebar_glass = self
            .draft
            .as_ref()
            .is_some_and(|draft| draft.settings_sidebar_glass);
        let compact_shortcuts = self
            .draft
            .as_ref()
            .is_some_and(|draft| draft.settings_summon_popover);
        let raised_keycaps = self
            .draft
            .as_ref()
            .is_some_and(|draft| draft.settings_raised_keycaps);
        let raised_rows = self.draft.as_ref().is_some_and(|draft| {
            draft
                .settings_raised_keycaps_in_rows
                .unwrap_or(draft.settings_raised_keycaps)
        });
        let section_headers = self
            .draft
            .as_ref()
            .is_some_and(|draft| draft.settings_section_headers);
        let section_depth = self
            .draft
            .as_ref()
            .is_some_and(|draft| draft.settings_section_depth);
        let mut draft_before = self
            .draft
            .as_ref()
            .and_then(|draft| serde_json::to_value(draft).ok());
        let root_ctx = ctx.clone();
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("katran-settings"),egui::ViewportBuilder::default().with_title(super::i18n::tr("Настройки Katran", "Katran Settings")).with_decorations(false).with_inner_size([980.0,680.0]).with_min_inner_size([680.0,460.0]),|ctx,_| {
   SettingsSection::set_depth(ctx, section_depth);
   if self.restart_confirmation {
    let prompt=egui::Modal::new(egui::Id::new("restart-confirmation")).show(ctx,|ui|{
            ui.heading(super::i18n::tr("Перезапустить Katran?", "Restart Katran?"));
            ui.label(super::i18n::tr(
                "Настройка стекла сохранена. Новое окно откроется с теми же данными.",
                "The glass setting was saved. The new window will use the same data.",
            ));
     ui.horizontal(|ui|{
                if ui.button(super::i18n::tr("Перезапустить сейчас", "Restart now")).clicked(){self.restart_requested=true;self.restart_confirmation=false;}
                if ui.button(super::i18n::tr("Позже", "Later")).clicked(){self.restart_confirmation=false;}
     });
    });
    if prompt.should_close(){self.restart_confirmation=false;}
   }
   let updates_ctx=ctx.clone();
   super::input_log::record(ctx,logger.as_ref());
   let recording=self.editor.is_some();
   if recording {
    let key_events=ctx.input(|i|i.events.iter().filter(|e|matches!(e,egui::Event::Key{pressed:true,..})).count());
    if key_events>0 && let Some(log)=logger.as_ref() {log.record("shortcut_editor_input",serde_json::json!({"target":self.editor.as_ref().map(|e|e.id.as_str()),"key_events":key_events,"viewport":"settings"}));}
   }

   if let Some(editor)=self.editor.as_mut() && let Some(intent)=editor.input(ctx) && apply_editor_intent(api,editor,intent,&mut self.draft,self.tab_hotkey_target){self.editor=None;if let Some(tab)=self.tab_hotkey_target.take(){self.tab_hotkey_statuses.remove(&tab);}root_ctx.request_repaint_of(egui::ViewportId::ROOT);}
   let toggle_close=!recording&&ctx.input_mut(|i|i.consume_key(egui::Modifiers::CTRL,egui::Key::Comma));
   let editing_tag = self.section == 5 && self.tags.is_editing();
   let escape=!recording&&!editing_tag&&ctx.input_mut(|i|i.consume_key(egui::Modifiers::NONE,egui::Key::Escape));
   if escape && self.confirm_history { self.confirm_history=false; } else { close=ctx.input(|i|i.viewport().close_requested())||escape||toggle_close; }
   let (toggle_search, direction) = if recording || editing_tag || self.restart_confirmation || close {
    (false, 0)
   } else {
    navigation_keys(ctx)
   };
   let surface=super::theme_ui::color(ctx,super::theme_ui::Role::Surface,Color32::from_gray(69));
   let background=super::theme_ui::color(ctx,super::theme_ui::Role::Background,Color32::from_gray(65));
   let mut scroll_to_page_top = false;
   egui::CentralPanel::default().frame(egui::Frame::new().fill(surface)).show(ctx,|ui| {
    let (_,drag)=ui.allocate_exact_size(egui::vec2(ui.available_width(),8.0),egui::Sense::drag());
    if drag.drag_started(){ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);}
    egui::Panel::left("settings-sidebar").exact_size(215.0).resizable(false).frame(egui::Frame::new().fill(background).inner_margin(16)).show(ui,|ui|{
     super::theme_ui::decorate(ui,ui.max_rect());
     ui.add_space(8.0);
     ui.vertical_centered(|ui|{
      if ui.add_sized([ui.available_width(),28.0],egui::Button::new(RichText::new(super::i18n::tr("Настройки", "Settings")).size(19.0).strong()).frame(false)).on_hover_text(super::i18n::tr("Закрыть настройки", "Close settings")).clicked(){close=true;}
      ui.label(RichText::new(super::i18n::tr("Ctrl+, или нажмите «Настройки», чтобы закрыть", "Press Ctrl+, or click Settings to close")).size(11.0).color(Color32::from_gray(185)));
     });
     ui.add_space(16.0);
     let search_id = ui.make_persistent_id("settings-search");
     if toggle_search {
      ui.memory_mut(|memory| {
       if memory.has_focus(search_id) {
        memory.surrender_focus(search_id);
       } else {
        memory.request_focus(search_id);
       }
      });
     }
     let search = super::ui_foundation::text_field(egui::TextEdit::singleline(&mut self.query)
      .id(search_id)
      .hint_text(super::i18n::tr("Поиск настроек…", "Search settings…")));
     ui.add_sized([ui.available_width(), 36.0], search).on_hover_text("Ctrl+T");
     if self.query.trim().is_empty() {
     let order = self.draft.as_ref().map_or(&[][..], |draft| draft.settings_section_order.as_slice());
     let shown = section_order(order);
     let keyboard_target = if direction != 0 && !shown.is_empty() {
      let position = shown.iter().position(|&index| index == self.section);
      let next = match position {
       Some(position) => (position as i32 + direction).rem_euclid(shown.len() as i32) as usize,
       None if direction < 0 => shown.len() - 1,
       None => 0,
      };
      let index = shown[next];
      if index != self.section {
       self.switch_section(index);
       root_ctx.request_repaint_of(egui::ViewportId::ROOT);
      }
      Some(index)
     } else {
      None
     };
     ui.add_space(24.0);ui.label(RichText::new(super::i18n::tr("РАЗДЕЛЫ", "WORKSPACE")).size(10.0).color(Color32::from_gray(173)));ui.add_space(8.0);
     let footer_height = ui.text_style_height(&egui::TextStyle::Body) + ui.spacing().item_spacing.y;
     egui::ScrollArea::vertical()
      .id_salt("settings-sidebar-sections")
      .max_height((ui.available_height() - footer_height).max(0.0))
      .show(ui, |ui| {
       for index in shown {
        let ((label_ru, label_en), icon) = SECTIONS[index];
        let label = super::i18n::tr(label_ru, label_en);
        let response = ui.push_id(index, |ui| {
         section_button(ui, label, icon, self.section == index, sidebar_depth, sidebar_glass)
        }).inner;
        if keyboard_target == Some(index) {
         response.scroll_to_me(None);
         if !ui.memory(|memory| memory.has_focus(search_id)) {
          response.request_focus();
         }
        }
        if response.clicked() {
         self.switch_section(index);
         root_ctx.request_repaint_of(egui::ViewportId::ROOT);
        }
       }
      });
     } else {
      ui.add_space(16.0);
      ui.label(RichText::new(super::i18n::tr("РЕЗУЛЬТАТЫ", "RESULTS")).size(10.0).color(Color32::from_gray(173)));
      ui.add_space(8.0);
      let results = search_results(&self.query);
      let footer_height = ui.text_style_height(&egui::TextStyle::Body) + ui.spacing().item_spacing.y;
      egui::ScrollArea::vertical().id_salt("settings-search-results")
       .max_height((ui.available_height() - footer_height).max(0.0)).show(ui, |ui| {
        if results.is_empty() { ui.weak(super::i18n::tr("Ничего не найдено", "No settings found")); }
        for (entry, shortcut) in results {
         let ((page_ru, page_en), _) = SECTIONS[entry.section];
         let title = super::i18n::tr(entry.ru, entry.en);
         let page = super::i18n::tr(page_ru, page_en);
         let group = super::i18n::tr(entry.group_ru, entry.group_en);
         let label = if group.is_empty() || group == title {
          format!("{}\n{}", title, page)
         } else {
          format!("{}\n{} · {}", title, page, group)
         };
         if ui.add_sized([ui.available_width(), 42.0], egui::Button::new(label).wrap()).clicked() {
          self.switch_section(entry.section);
          if entry.section == 1 {
           self.shortcut_filter = if shortcut { title.to_owned() } else { String::new() };
           self.editor = None;
          }
          scroll_to_page_top = group.is_empty();
          if !scroll_to_page_top { SettingsSection::scroll_to_group(ui.ctx(), group); }
          root_ctx.request_repaint_of(egui::ViewportId::ROOT);
         }
        }
       });
     }
     ui.with_layout(egui::Layout::bottom_up(egui::Align::Min),|ui|{ui.weak(crate::BUILD_LABEL).on_hover_text(super::i18n::tr("Ctrl+, — закрыть настройки", "Ctrl+, — close settings"));});
    });
    egui::CentralPanel::default().frame(egui::Frame::new().fill(surface).inner_margin(egui::Margin::symmetric(0, 24))).show(ui,|ui|{
     super::theme_ui::decorate(ui,ui.max_rect());
    if jump_to_actions {
     let (ru, en) = super::action_menu_ui::GROUP_LABELS;
     SettingsSection::scroll_to_group(ui.ctx(), super::i18n::tr(ru, en));
    }
    let page_scroll = egui::ScrollArea::vertical().id_salt(("settings-page", self.section)).auto_shrink([false,false]);
    let page_scroll = if scroll_to_page_top { page_scroll.vertical_scroll_offset(0.0) } else { page_scroll };
    page_scroll.show(ui,|ui|{
     egui::Frame::new().inner_margin(egui::Margin::symmetric(24, 0)).show(ui, |ui| {
      section_heading(ui, self.section, section_headers);
      if self.section != 2 && self.tab_hotkey_target.is_some() && let Some(editor)=self.editor.as_mut() {
       ui.separator();
       if let Some(intent)=editor.render(ui) && apply_editor_intent(api,editor,intent,&mut self.draft,self.tab_hotkey_target){self.editor=None;if let Some(tab)=self.tab_hotkey_target.take(){self.tab_hotkey_statuses.remove(&tab);}}
       ui.separator();
      }
      if self.section==0 {
       if let Some(draft)=self.draft.as_mut(){
        SettingsSection::group(ui,super::i18n::tr("Язык интерфейса", "Interface language"),|ui|{
         SettingsRow::show(ui,super::i18n::tr("Язык", "Language"),super::i18n::tr("Применяется автоматически.", "Applies automatically."),|ui|{
          egui::ComboBox::from_id_salt("settings-language").selected_text(match draft.language{katran::settings::Language::English=>"English",katran::settings::Language::Russian=>"Русский"}).show_ui(ui,|ui|{
           ui.selectable_value(&mut draft.language,katran::settings::Language::English,"English");
           ui.selectable_value(&mut draft.language,katran::settings::Language::Russian,"Русский");
          });
         });
        });
        SettingsSection::group(ui,super::i18n::tr("Запуск и управление", "Startup and controls"),|ui|{
         if draft.settings_summon_popover {
          let title = super::i18n::tr("Вызов Katran поверх окна", "Summon Katran over the current window");
          let title = RichText::new(title).family(egui::FontFamily::Name(super::ui_fonts::BOLD_FAMILY.into()));
          SettingsRow::show_with_title(ui, title, "", |ui| {
           let anchor = super::shortcuts_ui::binding_button(ui, Some(&draft.overlay_hotkey),
            self.tab_hotkey_target.is_none(), raised_rows)
            .on_hover_text(super::i18n::tr("Изменить сочетание", "Change shortcut"));
           let opened = anchor.clicked();
           if opened {
            self.editor = Some(super::shortcuts_ui::Editor::new(
             "overlay_hotkey",
             super::i18n::tr("Вызов Katran", "Summon Katran"),
             draft.overlay_hotkey.clone(),
            ).with_physical_keys().with_confirmation());
            root_ctx.request_repaint_of(egui::ViewportId::ROOT);
           }
           if let Some(editor) = self.editor.as_mut().filter(|editor| editor.id == "overlay_hotkey") {
            let (open, intent) = editor.show_popover(ui, &anchor, opened, Lucide::AppWindow, raised_keycaps);
            global_intent = intent;
            if !open {
             self.editor = None;
             root_ctx.request_repaint_of(egui::ViewportId::ROOT);
            }
           }
           let retry = super::i18n::tr("Повторить регистрацию", "Retry registration");
           let has_warning = self.editor.is_none()
            && !draft.overlay_hotkey.is_empty()
            && !self.overlay_status.is_empty()
            && !self.overlay_status.starts_with("Active: ")
            && !self.overlay_status.starts_with("Активно: ")
            && self.overlay_status != super::i18n::tr("Нажмите новое сочетание клавиш", "Press a new shortcut");
           let icon = if has_warning { Lucide::TriangleAlert } else { Lucide::RefreshCw };
           let button = ui.add(egui::Button::image(icon.size(14.0).image()).small());
           let button = if has_warning {
            button.on_hover_text(format!("{}\n{retry}", self.overlay_status))
           } else {
            button.on_hover_text(retry)
           };
           if button.clicked()
           {
            self.overlay_retry = true;
            root_ctx.request_repaint_of(egui::ViewportId::ROOT);
           }
          });
         } else {
         let binding=if draft.overlay_hotkey.is_empty(){super::i18n::tr("Не назначена", "Not assigned")}else{draft.overlay_hotkey.as_str()};
         SettingsRow::show(ui,super::i18n::tr("Вызов Katran поверх окна", "Summon Katran over the current window"),binding,|ui|{
          if ui.add_enabled(self.tab_hotkey_target.is_none(),egui::Button::new(super::i18n::tr("Изменить", "Change"))).clicked(){self.editor=Some(super::shortcuts_ui::Editor::new("overlay_hotkey",super::i18n::tr("Вызов Katran", "Summon Katran"),draft.overlay_hotkey.clone()).with_physical_keys());root_ctx.request_repaint_of(egui::ViewportId::ROOT);}
          if ui.add_enabled(self.tab_hotkey_target.is_none(),egui::Button::new(super::i18n::tr("Очистить", "Clear"))).clicked(){self.editor=Some(super::shortcuts_ui::Editor::new("overlay_hotkey",super::i18n::tr("Вызов Katran", "Summon Katran"),draft.overlay_hotkey.clone()).with_physical_keys());global_intent=Some(super::shortcuts_ui::Intent::Set{binding:String::new(),replace:false});}
          if ui.button(super::i18n::tr("Повторить", "Retry")).clicked(){self.overlay_retry=true;root_ctx.request_repaint_of(egui::ViewportId::ROOT);}
         });
         if !self.overlay_status.is_empty(){ui.weak(&self.overlay_status);}
         if let Some(editor)=self.editor.as_mut(){ui.separator();if let Some(intent)=editor.render(ui){global_intent=Some(intent);}ui.separator();}
         }
         SettingsRow::show(ui,super::i18n::tr("Изменение размера окна", "Window resizing"),super::i18n::tr("Можно менять размер главного окна мышью. Применяется автоматически.", "Allow resizing the main window with the mouse. Applies automatically."),|ui|{ui.checkbox(&mut draft.window_resizable,super::i18n::tr("Разрешить изменение размера", "Allow resizing"));});
         SettingsRow::show(ui,super::i18n::tr("Ускорение видео на GPU", "GPU acceleration for video"),super::i18n::tr("При отсутствии поддержки видео воспроизводится на CPU.", "Falls back to CPU when unsupported."),|ui|{if ui.checkbox(&mut draft.video_gpu_acceleration,super::i18n::tr("Использовать GPU", "Use GPU")).changed(){video_gpu_intent=Some(draft.video_gpu_acceleration);}});
         SettingsRow::show(ui,super::i18n::tr("Захват при запуске", "Capture on startup"),super::i18n::tr("По умолчанию включён. Текущий захват переключается через Actions.", "On by default. Toggle the current capture from Actions."),|ui|{ui.checkbox(&mut draft.capture_on_start,super::i18n::tr("Включать", "Enable"));});
         SettingsRow::show(ui,super::i18n::tr("Подсказка сортировки", "Sort hint"),super::i18n::tr("Показывать выбранный порядок на две секунды.", "Show the selected sort order for two seconds."),|ui|{ui.checkbox(&mut draft.sort_notifications,super::i18n::tr("Показывать", "Show"));});
         SettingsRow::show(ui,super::i18n::tr("Поиск на полке", "Shelf search"),super::i18n::tr("Обычно поле доступно мышью и через Ctrl+T. При ограничении мышь перемещает окно, а ввод включает Ctrl+T.", "Usually, use the search field with the mouse or Ctrl+T. In keyboard-only mode, the mouse moves the window and Ctrl+T opens search."),|ui|{ui.checkbox(&mut draft.search_keyboard_only,super::i18n::tr("Только через Ctrl+T", "Ctrl+T only"));});
        });
        SettingsSection::group(ui,super::i18n::tr("Ссылки", "Links"),|ui|{
         SettingsRow::show(ui,super::i18n::tr("Значки ссылок", "Link icons"),super::i18n::tr("Локальные символы работают без сети. При включении Katran загружает отсутствующие значки с публичных HTTPS-адресов и сохраняет их между запусками; если значок недоступен, остаётся локальный символ.", "Local symbols work offline. When enabled, Katran fetches missing icons from public HTTPS addresses and caches them across restarts. If an icon is unavailable, the local symbol remains."),|ui|{ui.checkbox(&mut draft.link_favicons_online,super::i18n::tr("Загружать favicon сайтов", "Load website favicons"));});
         SettingsRow::show(ui,super::i18n::tr("Обновление значков", "Refresh icons"),super::i18n::tr("После сохранения сетевой настройки повторно запрашивает значки всех сохранённых ссылок, минуя кеш. Ход обновления виден на полке.", "After saving the network setting, fetches icons for all saved links again, bypassing the cache. Progress appears on the shelf."),|ui|{
          let online=call(api,Command::GetSettings)["result"]["link_favicons_online"]==true;
          if ui.add_enabled(online,egui::Button::new(super::i18n::tr("Обновить значки сохранённых ссылок", "Refresh icons for saved links"))).clicked(){self.refresh_links_requested=true;root_ctx.request_repaint_of(egui::ViewportId::ROOT);}
         });
        });
        SettingsSection::group(ui,super::i18n::tr("Представление карточек", "Card appearance"),|ui|{
         let font_list=self.emoji_fonts.get_or_insert_with(||call(api,Command::EmojiFonts)).clone();
         let entries=font_list["result"]["fonts"].as_array();
         let selected_font=entries.and_then(|items|items.iter().find(|item|item["id"].as_str()==Some(draft.emoji_font.as_str())));
         let font_label=selected_font.and_then(|item|item["label"].as_str()).unwrap_or(super::i18n::tr("Шрифт недоступен", "Font unavailable"));
         let font_available=selected_font.is_some_and(|item|item["available"]==true);
         SettingsRow::show(ui,super::i18n::tr("Шрифт эмодзи", "Emoji font"),if font_available {super::i18n::tr("Применяется автоматически.", "Applies automatically.")} else {super::i18n::tr("Шрифт недоступен; используется системный.", "Font unavailable; using the system font.")},|ui|{
          egui::ComboBox::from_id_salt("emoji-font-picker").width(180.0).selected_text(font_label).show_ui(ui,|ui|{
           for item in entries.into_iter().flatten(){if let Some(id)=item["id"].as_str(){let label=item["label"].as_str().unwrap_or(id);let display=if item["available"]==true {label.to_owned()} else {format!("{label}{}",super::i18n::tr(" · недоступен", " · unavailable"))};ui.selectable_value(&mut draft.emoji_font,id.to_owned(),display);}}
          });
          if ui.add_enabled(self.font_picker.is_none() && self.font_job.is_none() && self.video_picker.is_none() && self.video_job.is_none() && self.picker.is_none() && self.background_job.is_none() && self.video_picker.is_none() && self.video_job.is_none() && self.font_picker.is_none() && self.font_job.is_none(),egui::Button::image_and_text(egui_lucide::Lucide::FolderOpen.size(16.0).image(),super::i18n::tr("Добавить шрифт…", "Add font…"))).clicked(){match super::theme_file_picker::start_pick_font(){Ok(receiver)=>self.font_picker=Some(receiver),Err(error)=>self.error=error}}
         });
         let tab = serde_json::from_value::<katran::interaction::ShelfTab>(call(api,Command::Interaction)["result"]["tab"].clone()).unwrap_or_default();
         if let Some(profile)=draft.tab_preferences.get_mut(&tab) {
          ui.strong(format!("{}: {}",super::i18n::tr("Текущая вкладка", "Current tab"),localized_shelf_tab(tab)));
          SettingsRow::show(ui,super::i18n::tr("Вид вкладки", "Tab view"),super::i18n::tr("Сохраняется отдельно для этой вкладки.", "Saved separately for this tab."),|ui|{ui.selectable_value(&mut profile.view,View::Gallery,super::i18n::tr("Галерея", "Gallery"));ui.selectable_value(&mut profile.view,View::List,super::i18n::tr("Поток", "Stream"));ui.selectable_value(&mut profile.view,View::Details,super::i18n::tr("Мини-поток", "Mini stream"));});
          SettingsRow::show(ui,super::i18n::tr("Столбцы галереи", "Gallery columns"),super::i18n::tr("Ctrl− / Ctrl+: число карточек в строке этой вкладки.", "Ctrl− / Ctrl+: cards per row on this tab."),|ui|{super::ui_foundation::slider(ui,true,egui::Slider::new(&mut profile.gallery_columns,1..=12));});
          SettingsRow::show(ui,super::i18n::tr("Строки потока", "Stream rows"),super::i18n::tr("Число видимых строк в потоке этой вкладки.", "Number of visible rows in this tab's stream."),|ui|{super::ui_foundation::slider(ui,true,egui::Slider::new(&mut profile.stream_rows,1..=12));});
          if matches!(tab,katran::interaction::ShelfTab::Pods|katran::interaction::ShelfTab::Links) {
           SettingsRow::show(ui,super::i18n::tr("Компактные плитки", "Compact tiles"),super::i18n::tr("Число карточек в строке этой вкладки.", "Number of cards per row on this tab."),|ui|{super::ui_foundation::slider(ui,true,egui::Slider::new(&mut profile.compact_columns,1..=12));});
          }
         }
        });
        SettingsSection::group(ui,super::i18n::tr("Папки и хранение", "Folders and storage"),|ui|{
         use katran::source_policy::SourceId;
         let tr = super::i18n::tr;
         for (source, title, text, folder) in [
          (SourceId::Sharex, tr("Папка ShareX", "ShareX folder"), &mut self.sharex_folder, &mut draft.sharex_folder),
          (SourceId::SnippingTool, tr("Папка Ножниц Windows", "Windows Snipping Tool folder"), &mut self.snipping_tool_folder, &mut draft.snipping_tool_folder),
         ] {
          SettingsRow::show(ui, title, tr("Оригиналы из этой папки появятся в Screenshots. Пустое поле отключает источник.", "Originals from this folder appear in Screenshots. Leave empty to disable this source."), |ui| {
           let response = ui.add(super::ui_foundation::text_field(egui::TextEdit::singleline(text).hint_text(tr("Папка автосохранения", "Autosave folder"))));
           path_editing |= response.has_focus();
           if response.changed() {
            *folder = (!text.trim().is_empty()).then(|| std::path::PathBuf::from(text.trim()));
           }
           if ui.add_enabled(folder.is_some(), egui::Button::new(tr("Обновить", "Refresh"))).clicked() {
            refresh_source = Some(source);
           }
          });
         }
         SettingsRow::show(ui,super::i18n::tr("Папка Downloads", "Downloads folder"),super::i18n::tr("Пустое поле использует системную папку загрузок Windows. Можно указать другую абсолютную папку.", "Leave empty to use the Windows Downloads folder, or enter another absolute path."),|ui|{
          let response=ui.add(super::ui_foundation::text_field(egui::TextEdit::singleline(&mut self.downloads_folder).hint_text(super::i18n::tr("Системная папка Downloads", "System Downloads folder"))));
          path_editing |= response.has_focus();
          if response.changed(){draft.downloads_folder=if self.downloads_folder.trim().is_empty(){None}else{Some(std::path::PathBuf::from(self.downloads_folder.trim()))};}
         });
         let mut mib=draft.quota_bytes as f64/(1024.0*1024.0);
         SettingsRow::show(ui,super::i18n::tr("Квота кэша · МиБ", "Cache quota · MiB"),super::i18n::tr("Снижение ниже текущего объёма отклоняется. Исходники не удаляются.", "Values below current usage are rejected. Source files are not deleted."),|ui|{if ui.add(egui::DragValue::new(&mut mib).range(1.0..=1048576.0)).changed(){draft.quota_bytes=(mib*1024.0*1024.0)as u64;}});
        });
       }
       ui.add_space(16.0);
       SettingsSection::group(ui,super::i18n::tr("История Folder", "Folder history"),|ui|{
       if ui.button(super::i18n::tr("Очистить историю Folder", "Clear Folder history")).clicked() {
        let r=call(api,Command::ClearFolderHistory{confirmed:false});
        if r["result"]["confirmation_required"]==true {self.confirm_history=true;} else if r["ok"]==false {self.error=r["error"]["message"].as_str().unwrap_or(super::i18n::tr("Ошибка", "Error")).into();}
       }
       if self.confirm_history {
        ui.label(RichText::new(super::i18n::tr("Действительно удалить историю?", "Clear the history?")).strong());
        ui.label(super::i18n::tr("Избранные папки и файлы сохранятся.", "Pinned folders and files will be kept."));
        ui.horizontal(|ui|{
         if ui.button(super::i18n::tr("Удалить историю", "Delete history")).clicked(){let r=call(api,Command::ClearFolderHistory{confirmed:true});self.confirm_history=false;self.error=if r["result"]["cleared"]==true {super::i18n::tr("История очищена", "History cleared").into()} else {r["error"]["message"].as_str().unwrap_or(super::i18n::tr("Ошибка", "Error")).into()};}
         if ui.button(super::i18n::tr("Отмена", "Cancel")).clicked(){self.confirm_history=false;}
        });
       }
       });
       ui.add_space(16.0);
       ui.weak(super::i18n::tr("Изменения сохраняются автоматически", "Changes save automatically"));
       if ui.button(super::i18n::tr("Сохранить настройки", "Save settings")).clicked(){explicit_save=true;}
      } else if self.section==2 {
       ui.label(super::i18n::tr("Выключенная вкладка скрывается и останавливает сбор связанных данных. Исключение: фоны рабочего стола сохраняются и при скрытой вкладке. Сохранённые данные остаются на месте.", "A disabled tab is hidden and stops collecting related data. Exception: Desktop backgrounds are still saved while its tab is hidden. Saved data stays in place."));ui.add_space(16.0);
       let result=call(api,Command::Tabs);
       let saved_hotkeys=call(api,Command::GetSettings);
       if let Some(tabs)=result["result"]["tabs"].as_array() {
        SettingsSection::group(ui,super::i18n::tr("Доступные вкладки", "Available tabs"),|ui|{
         for entry in tabs {
          let label=localized_tab_label(entry["label"].as_str().unwrap_or(""));
          let enabled=entry["enabled"]==true;
          let can_toggle=entry["can_toggle"]==true;
          if let Ok(tab)=serde_json::from_value::<katran::interaction::ShelfTab>(entry["tab"].clone()) {
           let tab_key=entry["tab"].as_str().unwrap_or("");
           let binding=saved_hotkeys["result"]["tab_hotkeys"][tab_key].as_str().unwrap_or("").to_owned();
           let status=if binding.is_empty(){super::i18n::tr("Не назначена", "Not assigned").to_owned()}else if !enabled{super::i18n::tr("Вкладка отключена; сочетание неактивно", "Tab disabled; shortcut inactive").to_owned()}else{self.tab_hotkey_statuses.get(&tab).cloned().unwrap_or_else(||super::i18n::tr("Сохранено · ожидание регистрации", "Saved · registration pending").into())};
           let visible_status = if compact_shortcuts && (binding.is_empty()
            || status.starts_with("Active: ") || status.starts_with("Активно: ")
            || status == super::i18n::tr("Запись сочетания — регистрация приостановлена", "Recording — registration suspended")
            || status == super::i18n::tr("Сохранено · ожидание регистрации", "Saved · registration pending"))
           { "" } else { status.as_str() };
           ui.push_id(tab_key, |ui| SettingsRow::show(ui,label,visible_status,|ui|{ui.horizontal(|ui|{
            let eye=ui.add_enabled(can_toggle,egui::Button::image(if enabled {egui_lucide::Lucide::Eye.size(18.0).image()} else {egui_lucide::Lucide::EyeOff.size(18.0).image()})).on_hover_text(if enabled {super::i18n::tr("Выключить вкладку", "Disable tab")} else {super::i18n::tr("Включить вкладку", "Enable tab")});
            #[cfg(test)] ui.ctx().data_mut(|d|d.insert_temp(egui::Id::new(("tab-hotkey-eye",tab_key)),eye.rect));
            if eye.clicked() {
             let response=call(api,Command::SetTabEnabled{tab,enabled:!enabled});
             if response["ok"]==true {
              tabs_changed=true;
              if let Ok(saved)=serde_json::from_value::<Settings>(call(api,Command::GetSettings)["result"].clone()) && let Some(draft)=self.draft.as_mut() {merge_tab_settings(draft,&saved);}
              self.error.clear();
             } else {self.error=response["error"]["message"].as_str().unwrap_or(super::i18n::tr("Ошибка", "Error")).into();}
            }
            let caption=if binding.is_empty(){super::i18n::tr("Назначить", "Set shortcut")}else{binding.as_str()};
            let key_button=if compact_shortcuts {
             super::shortcuts_ui::binding_button(ui, Some(&binding), self.editor.is_none(), raised_rows)
            } else {
             ui.add_enabled(self.editor.is_none(),egui::Button::new(caption))
            }.on_hover_text(super::i18n::tr("Глобальное сочетание Windows для вкладки", "Global Windows shortcut for this tab"));
            #[cfg(test)] ui.ctx().data_mut(|d|d.insert_temp(egui::Id::new(("tab-hotkey-button",tab_key)),key_button.rect));
            let opened = key_button.clicked();
            if opened {
             self.tab_hotkey_target=Some(tab);
             let editor=super::shortcuts_ui::Editor::new("tab_global_hotkey",label,binding.clone()).with_physical_keys();
             self.editor=Some(if compact_shortcuts { editor.with_confirmation() } else { editor });
             self.tab_hotkey_statuses.remove(&tab);
             root_ctx.request_repaint_of(egui::ViewportId::ROOT);
            }
            if compact_shortcuts && self.tab_hotkey_target==Some(tab) && let Some(editor)=self.editor.as_mut() {
             let (open, action) = editor.show_popover(ui, &key_button, opened, Lucide::PanelsTopLeft, raised_keycaps);
             if let Some(action) = action {
              global_intent = Some(action);
             } else if !open {
              self.editor = None;
              self.tab_hotkey_target = None;
              self.tab_hotkey_statuses.remove(&tab);
              root_ctx.request_repaint_of(egui::ViewportId::ROOT);
             }
            }
            if !binding.is_empty() && ui.add_enabled(self.editor.is_none(),egui::Button::new("×")).on_hover_text(super::i18n::tr("Снять сочетание", "Clear shortcut")).clicked() {
             self.tab_hotkey_target=Some(tab);
             self.editor=Some(super::shortcuts_ui::Editor::new("tab_global_hotkey",label,binding.clone()).with_physical_keys());
             self.tab_hotkey_statuses.remove(&tab);
             global_intent=Some(super::shortcuts_ui::Intent::Set{binding:String::new(),replace:false});
            }
           });}));
           if !compact_shortcuts && self.tab_hotkey_target==Some(tab) && let Some(editor)=self.editor.as_mut(){
            ui.separator();
            if let Some(intent)=editor.render(ui) && apply_editor_intent(api,editor,intent,&mut self.draft,self.tab_hotkey_target){self.editor=None;if let Some(tab)=self.tab_hotkey_target.take(){self.tab_hotkey_statuses.remove(&tab);}}
            ui.separator();
           }
          }
         }
        });
       }
      } else if self.section==3 {
       self.updates.show(ui,api,&updates_ctx);
      } else if self.section==4 {
       ui.label(super::i18n::tr("Тема применяется сразу. Стандартный вид остаётся доступен.", "The theme applies immediately. The standard appearance remains available."));ui.add_space(16.0);
       let response=call(api,Command::Themes);
       if response["ok"]==true {
        if let Ok(mut theme)=serde_json::from_value::<katran::theme::ThemePreferences>(response["result"]["current"].clone()) {
         SettingsSection::group(ui,super::i18n::tr("Тема и цвета", "Theme and colors"),|ui|{
          SettingsRow::show(ui,super::i18n::tr("Стандартная", "Standard"),super::i18n::tr("Привычный внешний вид Katran.", "The familiar Katran appearance."),|ui|{
           if ui.selectable_value(&mut theme.preset,katran::theme::Preset::Standard,super::i18n::tr("Выбрать", "Select")).changed(){theme_intent=Some(theme.clone());}
          });
          SettingsRow::show(ui,super::i18n::tr("Синяя", "Blue"),super::i18n::tr("Экспериментальная тема с голубыми акцентами.", "Experimental theme with blue accents."),|ui|{
           if ui.selectable_value(&mut theme.preset,katran::theme::Preset::BlueExperimental,super::i18n::tr("Выбрать", "Select")).changed(){theme_intent=Some(theme.clone());}
          });
          if selection_settings(ui,&mut theme){theme_intent=Some(theme.clone());}
          if theme.preset==katran::theme::Preset::BlueExperimental {
           SettingsRow::show(ui,super::i18n::tr("Цвет акцента", "Accent color"),super::i18n::tr("Выберите свой цвет или верните исходный.", "Choose a custom color or restore the default."),|ui|{
            let mut accent=theme.accent.unwrap_or([75,139,210]);
            if ui.color_edit_button_srgb(&mut accent).changed(){theme.accent=Some(accent);theme_intent=Some(theme.clone());}
            if ui.button(super::i18n::tr("Сбросить цвет", "Reset color")).clicked(){theme.accent=None;theme_intent=Some(theme.clone());}
           });
          }
         });
         if theme.preset==katran::theme::Preset::BlueExperimental {
          SettingsSection::group(ui,super::i18n::tr("Окно и эффекты", "Window and effects"),|ui|{
           SettingsRow::show(ui,super::i18n::tr("Компактное окно", "Compact window"),super::i18n::tr("Убрать название и крестик. Перемещение — за узкую полосу над поиском.", "Hide the title and close button. Drag the narrow strip above search to move the window."),|ui|{
            if ui.checkbox(&mut theme.compact_header,super::i18n::tr("Без шапки", "Hide title bar")).changed(){theme_intent=Some(theme.clone());}
           });
           SettingsRow::show(ui,super::i18n::tr("Стекло · эксперимент", "Glass · experimental"),super::i18n::tr("Windows 11 Acrylic. После включения полностью выйдите через трей и запустите Katran снова. При недоступности — сплошной фон.", "Windows 11 Acrylic. After enabling, quit Katran from the tray and start it again. A solid background is used if Acrylic is unavailable."),|ui|{
            if ui.checkbox(&mut theme.glass,super::i18n::tr("Включить", "Enable")).changed(){theme_intent=Some(theme.clone());}
           });
           SettingsRow::show(ui,super::i18n::tr("Стеклянные вкладки · эксперимент", "Glass tabs · experimental"),super::i18n::tr("Отдельные объёмные кнопки и движущееся выделение вашего цвета. Базовая полоска остаётся доступной; оптика может потребовать больше ресурсов.", "Separate raised buttons with a moving selection in your color. The basic tab strip remains available; optical effects may use more resources."),|ui|{
            if ui.checkbox(&mut theme.experimental_glass_tabs,super::i18n::tr("Включить", "Enable")).changed(){theme_intent=Some(theme.clone());}
           });
           if optical_settings(ui,&mut theme){theme_intent=Some(theme.clone());}
          });
          SettingsSection::group(ui,super::i18n::tr("Фон", "Background"),|ui|{
           SettingsRow::show(ui,super::i18n::tr("Фон", "Background"),super::i18n::tr("Лилии от дизайнера. Изображение загружается один раз.", "Designer lily backgrounds. The image is loaded once."),|ui|{
            if ui.selectable_label(theme.lily_background.is_none() && theme.custom_background.is_none() && theme.active_video().is_none(),super::i18n::tr("Сплошной", "Solid")).clicked(){theme.lily_background=None;theme.custom_background=None;theme.video_background=None;theme.video_enabled=Some(false);theme_intent=Some(theme.clone());}
            for i in 1..=5 {if ui.selectable_value(&mut theme.lily_background,Some(i),format!("{i}")).changed(){theme.custom_background=None;theme.video_background=None;theme.video_enabled=Some(false);theme_intent=Some(theme.clone());}}
           });
           SettingsRow::show(ui,super::i18n::tr("Собственные фоны", "Custom backgrounds"),super::i18n::tr("Копия сохраняется в Katran. Пресеты лилий остаются доступны.", "A copy is saved in Katran. Lily presets remain available."),|ui|{
            let list=self.custom_backgrounds.get_or_insert_with(||call(api,Command::ListThemeBackgrounds)).clone();
            egui::ComboBox::from_id_salt("custom-background-picker").width(180.0_f32.min(ui.available_width())).selected_text(if theme.custom_background.is_some(){super::i18n::tr("Собственный фон", "Custom background")}else{super::i18n::tr("Выбрать сохранённый", "Choose saved background")}).show_ui(ui,|ui|{
             for item in list["result"]["backgrounds"].as_array().into_iter().flatten(){
              if let Some(id)=item["id"].as_str() && ui.selectable_label(theme.custom_background.as_deref()==Some(id),item["name"].as_str().unwrap_or(super::i18n::tr("Изображение", "Image"))).clicked(){theme.custom_background=Some(id.to_owned());theme.lily_background=None;theme.video_background=None;theme.video_enabled=Some(false);theme_intent=Some(theme.clone());}
             }
            });
            if ui.add_enabled(self.picker.is_none() && self.background_job.is_none(),egui::Button::image_and_text(egui_lucide::Lucide::FolderOpen.size(16.0).image(),super::i18n::tr("Выбрать файл…", "Choose file…"))).clicked(){
                match super::theme_file_picker::start_pick_image(){Ok(receiver)=>self.picker=Some(receiver),Err(error)=>self.error=error}
            }
           });
          });
          SettingsSection::group(ui,super::i18n::tr("Видеофон", "Video background"),|ui|{
           let mut video_enabled = theme.video_is_enabled();
           SettingsRow::show(ui,super::i18n::tr("Видеофон", "Video background"),super::i18n::tr("Управляемая копия; звук не воспроизводится.", "A managed copy; audio is not played."),|ui|{
            if ui.checkbox(&mut video_enabled,super::i18n::tr("Включить", "Enable")).changed(){theme.video_enabled=Some(video_enabled);if video_enabled {theme.lily_background=None;theme.custom_background=None;}theme_intent=Some(theme.clone());}
           });
           if video_enabled {
           let media=self.media_runtime.get_or_insert_with(||call(api,Command::MediaRuntimeStatus)).clone();
           let media_available=media["ok"] == true && media["result"]["available"] == true;
           if media["ok"] == true && !media_available {
            SettingsRow::show(ui,super::i18n::tr("Компоненты видео", "Video components"),super::i18n::tr("Для работы видео требуется загрузка около 73 МиБ.", "Video playback requires a download of about 73 MiB."),|ui|{
             if ui.add_enabled(!self.background_busy(),egui::Button::new(if self.media_job.is_some(){super::i18n::tr("Подготовка…", "Preparing…")}else{super::i18n::tr("Подготовить компоненты видео", "Prepare video components")})).clicked(){
              let response=call(api,Command::BeginJob{command:Box::new(Command::EnsureMediaRuntime)});
              self.media_job=response["result"]["job_id"].as_u64().map(katran::domain_jobs::JobId);
              if response["ok"] != true || self.media_job.is_none(){self.error=response["error"]["message"].as_str().unwrap_or(super::i18n::tr("Не удалось начать подготовку компонентов видео", "Could not start preparing video components")).into();}else{self.error.clear();ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));}
             }
            });
           } else if media["ok"] != true {
           ui.weak(super::i18n::tr("Не удалось проверить компоненты видео. Откройте настройки повторно.", "Could not check video components. Reopen Settings."));
           }
           SettingsRow::show(ui,super::i18n::tr("Сглаживать стык", "Smooth loop seam"),super::i18n::tr("Короткое смешивание кадров на границе кэшированного цикла.", "Briefly blend frames at the cached loop boundary."),|ui|{
            if ui.checkbox(&mut theme.video_seam_smoothing,super::i18n::tr("Включить", "Enable")).changed(){theme_intent=Some(theme.clone());}
           });
           SettingsRow::show(ui,super::i18n::tr("Воспроизводить в фоне", "Play in background"),super::i18n::tr("Сохранять декодер активным, когда окно скрыто или свёрнуто. Увеличивает расход CPU и GPU.", "Keep the decoder active while the window is hidden or minimized. Uses more CPU and GPU."),|ui|{
            if ui.checkbox(&mut theme.video_play_hidden,super::i18n::tr("Включить", "Enable")).changed(){theme_intent=Some(theme.clone());}
           });
           ui.weak(super::i18n::tr("Короткие ролики кэшируются до 512 МиБ; длинные воспроизводятся потоком.", "Short videos are cached up to 512 MiB; longer videos stream."));
           SettingsRow::show(ui,super::i18n::tr("Файл видео", "Video file"),super::i18n::tr("Выберите сохранённое видео или добавьте файл.", "Choose a saved video or add a file."),|ui|{
            let list=self.video_backgrounds.get_or_insert_with(||call(api,Command::VideoBackgrounds)).clone();
            let selected=list["result"]["items"].as_array().and_then(|items|items.iter().find(|item|item["id"].as_str()==theme.video_background.as_deref())).and_then(|item|item["name"].as_str()).unwrap_or(super::i18n::tr("Выбрать сохранённое", "Choose saved video"));
            ui.horizontal_wrapped(|ui|{
             egui::ComboBox::from_id_salt("video-background-picker").truncate().width(180.0_f32.min(ui.available_width())).selected_text(selected).show_ui(ui,|ui|{
              for item in list["result"]["items"].as_array().into_iter().flatten(){
               if let Some(id)=item["id"].as_str() && ui.selectable_label(theme.video_background.as_deref()==Some(id),item["name"].as_str().unwrap_or(super::i18n::tr("Видео", "Video"))).clicked(){theme.video_background=Some(id.to_owned());theme.video_enabled=Some(true);theme.lily_background=None;theme.custom_background=None;theme_intent=Some(theme.clone());}
              }
             });
             if ui.add_enabled(!self.background_busy() && media_available,egui::Button::image_and_text(egui_lucide::Lucide::FolderOpen.size(16.0).image(),super::i18n::tr("Выбрать видео…", "Choose video…"))).clicked(){match super::theme_file_picker::start_pick_video(){Ok(receiver)=>self.video_picker=Some(receiver),Err(error)=>self.error=error}}
            });
           });
           }
          });
          SettingsSection::group(ui,super::i18n::tr("Декор", "Decoration"),|ui|{
           SettingsRow::show(ui,super::i18n::tr("Декоративные линии", "Decorative lines"),super::i18n::tr("Мягкий рисунок на фоне синей темы.", "A subtle pattern on the blue theme background."),|ui|{
            if ui.checkbox(&mut theme.decoration,super::i18n::tr("Показывать", "Show")).changed(){theme_intent=Some(theme.clone());}
           });
          });
         }
         SettingsSection::group(ui,super::i18n::tr("Анимации окна", "Window animations"),|ui|{
          let styles = [("none",super::i18n::tr("Без анимации", "None")),("slide_down",super::i18n::tr("Сдвиг вниз", "Slide down")),("slide_up",super::i18n::tr("Сдвиг вверх", "Slide up")),("slide_left",super::i18n::tr("Сдвиг влево", "Slide left")),("slide_right",super::i18n::tr("Сдвиг вправо", "Slide right")),("zoom",super::i18n::tr("Масштабирование", "Zoom")),("fade",super::i18n::tr("Растворение", "Fade")),("zoom_fade",super::i18n::tr("Масштабирование и растворение", "Zoom and fade"))];
          SettingsRow::show(ui,super::i18n::tr("Появление", "Show animation"),super::i18n::tr("Как окно появляется при вызове.", "How the window appears when summoned."),|ui|{
           egui::ComboBox::from_id_salt("animation-show-style")
            .selected_text(styles.iter().find(|(id,_)|*id==theme.animation_show_style).map_or(super::i18n::tr("Выбрать", "Select"),|(_,label)|*label))
            .show_ui(ui,|ui|{for (id,label) in styles {if ui.selectable_value(&mut theme.animation_show_style,id.to_owned(),label).changed(){theme_intent=Some(theme.clone());}}});
          });
          SettingsRow::show(ui,super::i18n::tr("Время появления", "Show duration"),super::i18n::tr("От 50 до 800 мс; при режиме без анимации не используется.", "From 50 to 800 ms; unused when animation is disabled."),|ui|{
           if super::ui_foundation::slider(ui,theme.animation_show_style!="none",egui::Slider::new(&mut theme.animation_show_ms,50..=800).suffix(super::i18n::tr(" мс", " ms"))).changed(){theme_intent=Some(theme.clone());}
          });
          SettingsRow::show(ui,super::i18n::tr("Исчезновение", "Hide animation"),super::i18n::tr("Как окно скрывается.", "How the window is hidden."),|ui|{
           egui::ComboBox::from_id_salt("animation-hide-style")
            .selected_text(styles.iter().find(|(id,_)|*id==theme.animation_hide_style).map_or(super::i18n::tr("Выбрать", "Select"),|(_,label)|*label))
            .show_ui(ui,|ui|{for (id,label) in styles {if ui.selectable_value(&mut theme.animation_hide_style,id.to_owned(),label).changed(){theme_intent=Some(theme.clone());}}});
          });
          SettingsRow::show(ui,super::i18n::tr("Время исчезновения", "Hide duration"),super::i18n::tr("От 50 до 800 мс; при режиме без анимации не используется.", "From 50 to 800 ms; unused when animation is disabled."),|ui|{
           if super::ui_foundation::slider(ui,theme.animation_hide_style!="none",egui::Slider::new(&mut theme.animation_hide_ms,50..=800).suffix(super::i18n::tr(" мс", " ms"))).changed(){theme_intent=Some(theme.clone());}
          });
         });
         SettingsSection::group(ui,super::i18n::tr("Прокрутка", "Scrolling"),|ui|{
          SettingsRow::show(ui,super::i18n::tr("Стеклянная полоса прокрутки", "Glass scrollbar"),super::i18n::tr("Прозрачное оформление полосы прокрутки полки.", "Transparent styling for the shelf scrollbar."),|ui|{
           if ui.checkbox(&mut theme.scrollbar_glass,super::i18n::tr("Включить", "Enable")).changed(){theme_intent=Some(theme.clone());}
          });
          SettingsRow::show(ui,super::i18n::tr("Всегда показывать полосу прокрутки", "Always show scrollbar"),super::i18n::tr("Полоса остаётся видимой, когда содержимое можно прокручивать.", "Keep the scrollbar visible whenever content can scroll."),|ui|{
           if ui.checkbox(&mut theme.scrollbar_always_visible,super::i18n::tr("Показывать", "Show")).changed(){theme_intent=Some(theme.clone());}
          });
          SettingsRow::show(ui,super::i18n::tr("Мягкая прокрутка · эксперимент", "Smooth scrolling · experimental"),super::i18n::tr("Дополнительная инерция колесика на полке. При выключении действует обычная прокрутка egui.", "Extra wheel inertia on the shelf. When disabled, standard egui scrolling is used."),|ui|{
           if ui.checkbox(&mut theme.banana_scroll,super::i18n::tr("Включить", "Enable")).changed(){theme_intent=Some(theme.clone());}
          });
          if theme.banana_scroll {
           SettingsRow::show(ui,super::i18n::tr("Скорость прокрутки", "Scroll speed"),super::i18n::tr("Длина движения от одного шага колесика.", "Distance moved per wheel step."),|ui|{
            if super::ui_foundation::slider(ui,true,egui::Slider::new(&mut theme.banana_scroll_speed,25..=300).suffix("%")).changed(){theme_intent=Some(theme.clone());}
           });
           SettingsRow::show(ui,super::i18n::tr("Инерция прокрутки", "Scroll inertia"),super::i18n::tr("Время мягкого затухания после движения.", "How long movement continues to ease out."),|ui|{
            if super::ui_foundation::slider(ui,true,egui::Slider::new(&mut theme.banana_scroll_inertia_ms,50..=1000).suffix(super::i18n::tr(" мс", " ms"))).changed(){theme_intent=Some(theme.clone());}
           });
          }
         });
        } else {ui.label(super::i18n::tr("Не удалось прочитать текущую тему.", "Could not read current theme."));}
       } else {ui.label(response["error"]["message"].as_str().unwrap_or(super::i18n::tr("Не удалось загрузить темы", "Could not load themes")));}
      } else if self.section==5 {
       if self.tags.show(ui,api){tabs_changed=true;root_ctx.request_repaint_of(egui::ViewportId::ROOT);}
      } else if self.section==6 {
       self.show_ai_components(ui,api);
      } else if self.section==7 {
       self.show_integrations(ui,api);
      } else if self.section == INTERFACE_SETTINGS_SECTION {
       if let Some(draft) = self.draft.as_mut() {
        SettingsSection::group(ui, super::i18n::tr(GALLERY_LABEL.0, GALLERY_LABEL.1), |ui| {
         gallery_animation_settings(ui, draft);
        });
        let (ru, en) = super::action_menu_ui::GROUP_LABELS;
        SettingsSection::group(ui, super::i18n::tr(ru, en), |ui| {
         self.action_menu.show(ui, &mut draft.action_menu);
        });
        SettingsSection::group(ui, super::i18n::tr("Шрифт интерфейса", "Interface font"), |ui| {
         font_changed = font_picker(ui, &mut draft.ui_font);
        });
        SettingsSection::group(ui, super::i18n::tr("Разделы настроек", "Settings sections"), |ui| {
         ui.checkbox(&mut draft.settings_section_headers, super::i18n::tr(
          "Шапки разделов по центру", "Centered section headers",
         ));
         ui.checkbox(&mut draft.settings_section_depth, super::i18n::tr(
          "Объёмные панели и линии под заголовками", "Raised panels and heading rules",
         ));
        });
        SettingsSection::group(ui, super::i18n::tr("Боковая панель", "Sidebar"), |ui| {
         ui.checkbox(
          &mut draft.settings_sidebar_depth,
          super::i18n::tr("Иконки и объём кнопок", "Icons and raised buttons"),
         );
         ui.checkbox(&mut draft.settings_sidebar_glass, super::i18n::tr(
          "Стеклянные кнопки навигации", "Glass navigation buttons",
         )).on_hover_text(super::i18n::tr(
          "Используют оптику элементов, если она включена и есть фон Катрана.",
          "Uses Element optics when enabled and a Katran background is available.",
         ));
        });
        SettingsSection::group(ui, super::i18n::tr("Порядок разделов", "Section order"), |ui| {
         edit_section_order(ui, &mut draft.settings_section_order);
        });
        SettingsSection::group(ui, super::i18n::tr("Горячие клавиши", "Shortcuts"), |ui| {
         ui.checkbox(&mut draft.settings_summon_popover, super::i18n::tr(
          "Компактный редактор сочетаний",
          "Compact shortcut editor",
         ));
         ui.add_enabled_ui(draft.settings_summon_popover, |ui| {
          let mut rows = draft.settings_raised_keycaps_in_rows.unwrap_or(draft.settings_raised_keycaps);
          let editor_changed = ui.checkbox(&mut draft.settings_raised_keycaps, super::i18n::tr(
           "Объёмные кейкапы в редакторе", "Raised keycaps in the editor",
          )).changed();
          let rows_changed = ui.checkbox(&mut rows, super::i18n::tr(
           "Объёмные кейкапы в строках настроек", "Raised keycaps in settings rows",
          )).changed();
          if editor_changed || rows_changed {
           draft.settings_raised_keycaps_in_rows = Some(rows);
          }
         });
        });
       }
      } else {
       let search = super::ui_foundation::text_field(egui::TextEdit::singleline(&mut self.shortcut_filter)
        .hint_text(super::i18n::tr("Поиск команды…", "Search commands…"))
        .desired_width(ui.available_width()));
       if ui.add(search).changed(){self.editor=None;}
       ui.add_space(6.0);
       let shortcuts:Vec<katran::shortcuts::ShortcutInfo>=serde_json::from_value(call(api,Command::Shortcuts)["result"].clone()).unwrap_or_default();
       let mut edit=None;
       SettingsSection::show(ui,|ui|{
        for shortcut in shortcuts.iter().filter(|s| !s.id.starts_with("sort_")) {
         let shortcut_label = localized_shortcut_label(&shortcut.id, &shortcut.label);
         if !shortcut_label.to_lowercase().contains(&self.shortcut_filter.to_lowercase()) { continue; }
         ui.push_id(&shortcut.id,|ui|{
          if compact_shortcuts {
           let icon = super::action_icons::icon(&shortcut.id);
           let mut intent = None;
           SettingsRow::show_with_label(ui, |ui| {
            ui.horizontal(|ui| {
             ui.add(icon.size(16.0).image().tint(ui.visuals().text_color()));
             ui.add(egui::Label::new(shortcut_label).wrap());
            });
           }, "", |ui| {
            let reset = egui::Button::image(Lucide::RotateCcw.size(15.0).image())
             .min_size(egui::vec2(32.0, 32.0))
             .corner_radius(16.0);
            if ui.add_enabled(shortcut.rebindable, reset)
             .on_hover_text(super::i18n::tr("Сбросить к исходному сочетанию", "Reset to default shortcut")).clicked()
            {
             let r = call(api, Command::SetShortcut {id: shortcut.id.clone(), binding: None, replace: false, reset: true});
             self.error = r["error"]["message"].as_str().unwrap_or_default().into();
            }
            let anchor = super::shortcuts_ui::binding_button(ui, shortcut.binding.as_deref(),
             shortcut.rebindable && self.tab_hotkey_target.is_none(), raised_rows);
            let anchor = if shortcut.rebindable {
             anchor.on_hover_text(super::i18n::tr("Изменить сочетание", "Change shortcut"))
            } else {
             anchor.on_disabled_hover_text(super::i18n::tr("Системное сочетание", "System shortcut"))
            };
            let opened = anchor.clicked();
            if opened {
             self.editor = Some(super::shortcuts_ui::Editor::new(
              &shortcut.id, shortcut_label, shortcut.binding.clone().unwrap_or_default(),
             ).with_confirmation());
            }
            if let Some(editor) = self.editor.as_mut().filter(|editor| editor.id == shortcut.id && !editor.second) {
             let (open, action) = editor.show_popover(ui, &anchor, opened, icon, raised_keycaps);
             intent = action;
             if !open { self.editor = None; }
            }
            if let Some(action) = second_shortcut_button(ui, shortcut, shortcut_label, &mut self.editor, self.tab_hotkey_target.is_none(), raised_keycaps) {
             intent = Some(action);
            }
           });
           if let (Some(editor), Some(action)) = (self.editor.as_mut(), intent)
            && apply_editor_intent(api, editor, action, &mut self.draft, self.tab_hotkey_target)
           {
            self.editor = None;
           }
           return;
          }
          let mut second_intent = None;
          SettingsRow::show(ui,shortcut_label,shortcut.binding.as_deref().unwrap_or(super::i18n::tr("Не назначено", "Not assigned")),|ui|{
           ui.add(super::action_icons::icon(&shortcut.id).size(16.0).image());
           if shortcut.rebindable {
            if ui.add_enabled(self.tab_hotkey_target.is_none(),egui::Button::new(super::i18n::tr("Изменить", "Change"))).clicked(){edit=Some(shortcut.clone());}
            if ui.button(super::i18n::tr("Сбросить", "Reset")).clicked(){let r=call(api,Command::SetShortcut{id:shortcut.id.clone(),binding:None,replace:false,reset:true});if r["ok"]==false{self.error=r["error"]["message"].as_str().unwrap_or(super::i18n::tr("Ошибка", "Error")).into();}}
            second_intent = second_shortcut_button(ui, shortcut, shortcut_label, &mut self.editor, self.tab_hotkey_target.is_none(), raised_keycaps);
           }else{ui.weak(super::i18n::tr("Системное сочетание", "System shortcut"));}
          });
          if let (Some(editor), Some(intent)) = (self.editor.as_mut(), second_intent)
              && apply_editor_intent(api, editor, intent, &mut self.draft, self.tab_hotkey_target) {
           self.editor=None;
          }
          if self.editor.as_ref().is_some_and(|e|e.id==shortcut.id && !e.second) && let Some(editor)=self.editor.as_mut() {
           ui.separator();if let Some(intent)=editor.render(ui) && apply_editor_intent(api,editor,intent,&mut self.draft,self.tab_hotkey_target){self.editor=None;if let Some(tab)=self.tab_hotkey_target.take(){self.tab_hotkey_statuses.remove(&tab);}}ui.separator();
          }
         });
        }
       });
       if let Some(s)=edit {let label=localized_shortcut_label(&s.id,&s.label).to_owned();self.editor=Some(super::shortcuts_ui::Editor::new(s.id,label,s.binding.unwrap_or_default()));}
      }
      if !self.error.is_empty(){super::ui_foundation::message(ui,&self.error,false);}
     });
     });
     SettingsSection::clear_scroll_target(ui.ctx());
    });
   });
  });
        if let Some(requested) = video_gpu_intent {
            match save_video_gpu_preference(api, requested) {
                Ok(value) => {
                    if let Some(draft) = self.draft.as_mut() {
                        draft.video_gpu_acceleration = value;
                    }
                    if let Some(object) = draft_before
                        .as_mut()
                        .and_then(serde_json::Value::as_object_mut)
                    {
                        if value {
                            object.insert(
                                "video_gpu_acceleration".into(),
                                serde_json::Value::Bool(true),
                            );
                        } else {
                            object.remove("video_gpu_acceleration");
                        }
                    }
                    self.error.clear();
                }
                Err(error) => {
                    if let Some(draft) = self.draft.as_mut() {
                        draft.video_gpu_acceleration = !requested;
                    }
                    self.error = error;
                }
            }
        }
        if let Some(theme) = theme_intent {
            let previous = call(api, Command::Themes)["result"]["current"]["glass"]
                .as_bool()
                .unwrap_or(false);
            let changed = previous != theme.glass;
            self.error = match apply_theme(api, &mut self.draft, theme) {
                Ok(()) => {
                    if changed {
                        self.restart_confirmation = true;
                    }
                    String::new()
                }
                Err(error) => error,
            };
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        }
        if let Some(intent) = global_intent
            && let Some(editor) = self.editor.as_mut()
            && apply_editor_intent(api, editor, intent, &mut self.draft, self.tab_hotkey_target)
        {
            self.editor = None;
            if let Some(tab) = self.tab_hotkey_target.take() {
                self.tab_hotkey_statuses.remove(&tab);
            }
            ctx.request_repaint();
        }
        let draft_after = self
            .draft
            .as_ref()
            .and_then(|draft| serde_json::to_value(draft).ok());
        if draft_before != draft_after {
            self.pending_save = Some(Instant::now() + AUTOSAVE_DELAY);
        }
        let save_now = explicit_save
            || font_changed
            || refresh_source.is_some()
            || close
            || (!path_editing
                && self
                    .pending_save
                    .is_some_and(|deadline| Instant::now() >= deadline));
        if save_now {
            if let Some(draft) = self.draft.as_ref() {
                match save_general_settings(api, draft) {
                    Ok((saved, resize_changed)) => {
                        self.pending_save = None;
                        super::i18n::set(saved.language);
                        if font_changed {
                            super::ui_fonts::apply(ctx, saved.ui_font);
                        }
                        if resize_changed {
                            ctx.send_viewport_cmd_to(
                                egui::ViewportId::ROOT,
                                egui::ViewportCommand::Resizable(saved.window_resizable),
                            );
                        }
                        if let Some(source_id) = refresh_source {
                            let result = call(api, Command::RescanSource { source_id });
                            self.error = if result["ok"] == true {
                                super::i18n::tr(
                                    "Обновление снимков запущено",
                                    "Screenshot refresh started",
                                )
                                .into()
                            } else {
                                result["error"]["message"]
                                    .as_str()
                                    .unwrap_or("Refresh failed")
                                    .into()
                            };
                        } else if explicit_save {
                            self.error =
                                super::i18n::tr("Настройки сохранены", "Settings saved").into();
                        } else {
                            self.error.clear();
                        }
                        ctx.request_repaint_of(egui::ViewportId::ROOT);
                    }
                    Err(error) => {
                        if font_changed && let Some(draft) = self.draft.as_mut() {
                            draft.ui_font = draft_before
                                .as_ref()
                                .and_then(|value| {
                                    serde_json::from_value(value["ui_font"].clone()).ok()
                                })
                                .unwrap_or_default();
                        }
                        self.pending_save = None;
                        self.error = error;
                        close = false;
                    }
                }
            }
        } else if let Some(deadline) = self.pending_save.filter(|_| !path_editing) {
            ctx.request_repaint_after(deadline.saturating_duration_since(Instant::now()));
        }
        if close && !self.tags.flush(api) {
            close = false;
        }
        if close {
            call(api, Command::CloseSettings);
            self.draft = None;
            self.pending_save = None;
            self.custom_backgrounds = None;
            self.sharex_folder.clear();
            self.snipping_tool_folder.clear();
            self.downloads_folder.clear();
            self.editor = None;
            ctx.request_repaint();
            self.requested_section = None;
        }
        tabs_changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ai_cards_only_launch_explicit_clicked_component() {
        use std::sync::{Arc, Mutex};
        struct Pending;
        impl katran::ai_components::Installation for Pending {
            fn finished(&mut self) -> katran::Result<bool> {
                Ok(false)
            }
        }
        struct Fake(Arc<Mutex<Vec<serde_json::Value>>>);
        impl katran::ai_components::Launcher for Fake {
            fn launch(
                &mut self,
                request: &std::path::Path,
                _: &std::path::Path,
            ) -> katran::Result<Box<dyn katran::ai_components::Installation>> {
                let data = std::fs::read(request).unwrap();
                self.0
                    .lock()
                    .unwrap()
                    .push(serde_json::from_slice(&data).unwrap());
                Ok(Box::new(Pending))
            }
        }
        let root = tempfile::tempdir().unwrap();
        let bundle = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(bundle.path().join("scripts/ai-components")).unwrap();
        std::fs::write(
            bundle.path().join("scripts/ai-components/terminal.ps1"),
            "# test only",
        )
        .unwrap();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut api = Service::open(root.path(), 10000).unwrap();
        api.set_ai_component_launcher(Box::new(Fake(calls.clone())), bundle.path().into());
        let mut state = State::default();
        let ctx = egui::Context::default();
        for _ in 0..3 {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1000.0, 1000.0),
                    )),
                    ..Default::default()
                },
                |ui| state.show_ai_components(ui, &mut api),
            );
            out.textures_delta.clear();
        }
        assert!(calls.lock().unwrap().is_empty());
        assert_eq!(
            state.ai_components.as_ref().unwrap()["components"]
                .as_array()
                .unwrap()
                .len(),
            5
        );
        for component in ["translate", "upscale"] {
            assert!(ctx.data(|data| {
                data.get_temp::<egui::Rect>(egui::Id::new(("ai-install", component)))
                    .is_some()
            }));
        }
        let rect: egui::Rect = ctx.data(|data| {
            data.get_temp(egui::Id::new(("ai-install", "folder")))
                .unwrap()
        });
        let pos = rect.center();
        for pressed in [true, false] {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1000.0, 1000.0),
                    )),
                    events: vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                    ..Default::default()
                },
                |ui| state.show_ai_components(ui, &mut api),
            );
            out.textures_delta.clear();
        }
        let calls = calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0]["component"], "folder");
        assert_eq!(calls[0]["action"], "install");
    }
    #[test]
    fn tab_hotkey_button_is_right_of_eye_and_does_not_toggle_tab() {
        use katran::interaction::ShelfTab;
        let root = tempfile::tempdir().unwrap();
        let mut api = Service::open(root.path(), 10000).unwrap();
        let mut prefs: Settings =
            serde_json::from_value(call(&mut api, Command::GetSettings)["result"].clone()).unwrap();
        prefs.settings_summon_popover = true;
        assert_eq!(
            call(&mut api, Command::SetSettings { settings: prefs })["ok"],
            true
        );
        call(&mut api, Command::ShowTabSettings);
        let ctx = egui::Context::default();
        ctx.set_embed_viewports(true);
        super::super::ui_style::install(&ctx);
        let mut state = State::default();
        // The embedded settings viewport performs an initial sizing pass; use
        // settled geometry before synthesizing the click.
        for _ in 0..3 {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                state.show(ui.ctx(), &mut api);
            });
            out.textures_delta.clear();
        }
        let (eye, button): (egui::Rect, egui::Rect) = ctx.data(|data| {
            (
                data.get_temp(egui::Id::new(("tab-hotkey-eye", "images")))
                    .unwrap(),
                data.get_temp(egui::Id::new(("tab-hotkey-button", "images")))
                    .unwrap(),
            )
        });
        assert!(button.left() >= eye.right());
        let before = call(&mut api, Command::Tabs)["result"]["tabs"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["tab"] == "images")
            .unwrap()["enabled"]
            .clone();
        let pos = button.center();
        for pressed in [true, false] {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    events: vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                    ..Default::default()
                },
                |ui| {
                    state.show(ui.ctx(), &mut api);
                },
            );
            out.textures_delta.clear();
        }
        assert_eq!(state.tab_hotkey_target, Some(ShelfTab::Images));
        assert!(
            state
                .editor
                .as_ref()
                .is_some_and(|editor| editor.uses_confirmation())
        );
        assert_eq!(
            call(&mut api, Command::Tabs)["result"]["tabs"]
                .as_array()
                .unwrap()
                .iter()
                .find(|entry| entry["tab"] == "images")
                .unwrap()["enabled"],
            before
        );
        for (key, modifiers) in [
            (egui::Key::F9, egui::Modifiers::CTRL),
            (egui::Key::Enter, egui::Modifiers::NONE),
        ] {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    events: vec![egui::Event::Key {
                        key,
                        physical_key: Some(key),
                        pressed: true,
                        repeat: false,
                        modifiers,
                    }],
                    ..Default::default()
                },
                |ui| {
                    state.show(ui.ctx(), &mut api);
                },
            );
            out.textures_delta.clear();
            let saved = call(&mut api, Command::GetSettings);
            if key == egui::Key::F9 {
                assert!(saved["result"]["tab_hotkeys"]["images"].is_null());
                assert!(state.tab_hotkey_target.is_some());
            } else {
                assert_eq!(saved["result"]["tab_hotkeys"]["images"], "Ctrl+F9");
                assert!(state.tab_hotkey_target.is_none());
            }
        }
    }
    #[test]
    fn tab_hotkey_recording_keeps_target_across_section_change() {
        use katran::interaction::ShelfTab;
        let root = tempfile::tempdir().unwrap();
        let mut api = Service::open(root.path(), 10000).unwrap();
        call(&mut api, Command::ShowTabSettings);
        let ctx = egui::Context::default();
        ctx.set_embed_viewports(true);
        super::super::ui_style::install(&ctx);
        let mut state = State {
            section: 0,
            requested_section: Some(2),
            tab_hotkey_target: Some(ShelfTab::Text),
            editor: Some(
                super::super::shortcuts_ui::Editor::new("tab_global_hotkey", "Text", "")
                    .with_physical_keys(),
            ),
            ..Default::default()
        };
        let mut output = ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::R,
                    physical_key: Some(egui::Key::R),
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::ALT,
                }],
                ..Default::default()
            },
            |ui| {
                state.show(ui.ctx(), &mut api);
            },
        );
        output.textures_delta.clear();
        assert_eq!(
            call(&mut api, Command::GetSettings)["result"]["tab_hotkeys"]["text"],
            "Alt+R"
        );
        assert!(state.editor.is_none() && state.tab_hotkey_target.is_none());
    }
    #[test]
    fn tab_shortcut_editor_sets_rebinds_clears_and_keeps_disabled_tab_disabled() {
        use katran::interaction::ShelfTab;
        let root = tempfile::tempdir().unwrap();
        let mut api = Service::open(root.path(), 10000).unwrap();
        let mut draft = Some(
            serde_json::from_value::<Settings>(
                call(&mut api, Command::GetSettings)["result"].clone(),
            )
            .unwrap(),
        );
        let stale = draft.clone().unwrap();
        assert_eq!(
            call(
                &mut api,
                Command::SetTabEnabled {
                    tab: ShelfTab::Text,
                    enabled: false
                }
            )["ok"],
            true
        );
        let mut editor = super::super::shortcuts_ui::Editor::new("tab_global_hotkey", "Text", "")
            .with_physical_keys();
        let set = |binding: &str| super::super::shortcuts_ui::Intent::Set {
            binding: binding.into(),
            replace: false,
        };
        assert!(apply_editor_intent(
            &mut api,
            &mut editor,
            set("Ctrl Shift V"),
            &mut draft,
            Some(ShelfTab::Text)
        ));
        assert_eq!(
            call(&mut api, Command::GetSettings)["result"]["tab_hotkeys"]["text"],
            "Ctrl+Shift+V"
        );
        assert!(apply_editor_intent(
            &mut api,
            &mut editor,
            set("Alt 7"),
            &mut draft,
            Some(ShelfTab::Text)
        ));
        assert_eq!(
            call(&mut api, Command::GetSettings)["result"]["tab_hotkeys"]["text"],
            "Alt+7"
        );
        save_general_settings(&mut api, &stale).unwrap();
        assert_eq!(
            call(&mut api, Command::GetSettings)["result"]["tab_hotkeys"]["text"],
            "Alt+7"
        );
        assert_eq!(
            call(&mut api, Command::Tabs)["result"]["tabs"]
                .as_array()
                .unwrap()
                .iter()
                .find(|entry| entry["tab"] == "text")
                .unwrap()["enabled"],
            false
        );
        assert!(!apply_editor_intent(
            &mut api,
            &mut editor,
            set("Alt 7"),
            &mut draft,
            Some(ShelfTab::Images)
        ));
        assert!(call(&mut api, Command::GetSettings)["result"]["tab_hotkeys"]["images"].is_null());
        assert!(!apply_editor_intent(
            &mut api,
            &mut editor,
            set("Q"),
            &mut draft,
            Some(ShelfTab::Text)
        ));
        assert_eq!(
            call(&mut api, Command::GetSettings)["result"]["tab_hotkeys"]["text"],
            "Alt+7"
        );
        assert!(apply_editor_intent(
            &mut api,
            &mut editor,
            set(""),
            &mut draft,
            Some(ShelfTab::Text)
        ));
        assert!(call(&mut api, Command::GetSettings)["result"]["tab_hotkeys"]["text"].is_null());
    }
    #[test]
    fn folder_gpu_checkbox_updates_and_persists_setting() {
        let root = tempfile::tempdir().unwrap();
        let mut api = Service::open(root.path(), 10000).unwrap();
        let mut draft: Settings =
            serde_json::from_value(call(&mut api, Command::GetSettings)["result"].clone()).unwrap();
        assert!(!draft.folder_ai_gpu);
        let ctx = egui::Context::default();
        let mut rect = egui::Rect::NOTHING;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            rect = folder_gpu_checkbox(ui, &mut draft.folder_ai_gpu).rect
        });
        output.textures_delta.clear();
        let pos = rect.center();
        for pressed in [true, false] {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events: vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                    ..Default::default()
                },
                |ui| {
                    folder_gpu_checkbox(ui, &mut draft.folder_ai_gpu);
                },
            );
            output.textures_delta.clear();
        }
        assert!(draft.folder_ai_gpu);
        save_general_settings(&mut api, &draft).unwrap();
        drop(api);
        let mut reopened = Service::open(root.path(), 10000).unwrap();
        assert_eq!(
            call(&mut reopened, Command::GetSettings)["result"]["folder_ai_gpu"],
            true
        );
    }
    #[test]
    fn automatic_save_uses_domain_settings_and_preserves_concurrent_tab_changes() {
        let root = tempfile::tempdir().unwrap();
        let mut api = Service::open(root.path(), 10000).unwrap();
        let mut draft: Settings =
            serde_json::from_value(call(&mut api, Command::GetSettings)["result"].clone()).unwrap();
        draft.search_keyboard_only = true;
        let mut concurrent = draft.clone();
        concurrent.search_keyboard_only = false;
        concurrent
            .hidden_tabs
            .push(katran::interaction::ShelfTab::Pods);
        assert_eq!(
            call(
                &mut api,
                Command::SetSettings {
                    settings: concurrent
                }
            )["ok"],
            true
        );
        save_general_settings(&mut api, &draft).unwrap();
        let saved: Settings =
            serde_json::from_value(call(&mut api, Command::GetSettings)["result"].clone()).unwrap();
        assert!(saved.search_keyboard_only);
        assert!(
            saved
                .hidden_tabs
                .contains(&katran::interaction::ShelfTab::Pods)
        );
    }
    #[test]
    fn general_overlay_recording_runs_through_settings_viewport_and_persists() {
        let root = tempfile::tempdir().unwrap();
        let mut api = Service::open(root.path(), 10000).unwrap();
        call(&mut api, Command::ShowSettings);
        let ctx = egui::Context::default();
        ctx.set_embed_viewports(true);
        super::super::ui_style::install(&ctx);
        let mut state = State {
            editor: Some(
                super::super::shortcuts_ui::Editor::new("overlay_hotkey", "Вызов Katran", "")
                    .with_physical_keys(),
            ),
            ..Default::default()
        };
        let mut out = ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::R,
                    physical_key: Some(egui::Key::R),
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::ALT,
                }],
                ..Default::default()
            },
            |ui| {
                state.show(ui.ctx(), &mut api);
            },
        );
        out.textures_delta.clear();
        assert!(state.editor.is_none());
        assert!(!state.is_recording_overlay());
        assert_eq!(
            call(&mut api, Command::GetSettings)["result"]["overlay_hotkey"],
            "Alt R"
        );
        assert_eq!(state.draft.as_ref().unwrap().overlay_hotkey, "Alt R");
    }
    use katran::interaction::ShelfTab;

    #[test]
    fn pending_native_picker_does_not_block_dispatcher_or_change_theme() {
        let root = tempfile::tempdir().unwrap();
        let mut api = Service::open(root.path(), 10000).unwrap();
        let (sender, receiver) = std::sync::mpsc::channel();
        let mut state = State {
            picker: Some(receiver),
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let before = call(&mut api, Command::Themes);
        state.tick_background(&mut api, &ctx);
        assert!(state.picker.is_some());
        let result = call(
            &mut api,
            Command::IngestBytes {
                name: "capture.png".into(),
                bytes: vec![1, 2, 3],
                source: "synthetic".into(),
            },
        );
        assert_eq!(result["ok"], true);
        assert_eq!(call(&mut api, Command::Themes), before);
        sender.send(Ok(None)).unwrap();
        state.tick_background(&mut api, &ctx);
        assert!(state.picker.is_none());
    }
    #[test]
    fn ctrl_comma_closes_settings_and_is_consumed() {
        let root = tempfile::tempdir().unwrap();
        let mut api = Service::open(root.path(), 10000).unwrap();
        call(&mut api, Command::ShowSettings);
        let ctx = egui::Context::default();
        ctx.set_embed_viewports(true);
        super::super::ui_style::install(&ctx);
        let mut state = State::default();
        let mut out = ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::Comma,
                    physical_key: Some(egui::Key::Comma),
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::CTRL,
                }],
                ..Default::default()
            },
            |ui| {
                state.show(ui.ctx(), &mut api);
            },
        );
        out.textures_delta.clear();
        assert_eq!(
            call(&mut api, Command::Interaction)["result"]["settings_open"],
            false
        );
    }
    #[test]
    fn video_gpu_save_preserves_newer_tab_preferences() {
        let root = tempfile::tempdir().unwrap();
        let mut api = Service::open(root.path(), 1_000_000).unwrap();
        let mut draft: Settings =
            serde_json::from_value(call(&mut api, Command::GetSettings)["result"].clone()).unwrap();
        draft.video_gpu_acceleration = true;
        call(
            &mut api,
            Command::SetTabEnabled {
                tab: ShelfTab::Text,
                enabled: true,
            },
        );
        save_video_gpu_preference(&mut api, draft.video_gpu_acceleration).unwrap();
        save_general_settings(&mut api, &Settings::default()).unwrap();
        let current = call(&mut api, Command::GetSettings);
        assert_eq!(current["result"]["video_gpu_acceleration"], true);
        assert_eq!(current["result"]["text_enabled"], true);
    }

    #[test]
    fn general_draft_preserves_newer_tab_changes() {
        let mut draft = Settings {
            gallery_columns: 7,
            capture_on_start: true,
            ..Settings::default()
        };
        let current = Settings {
            tab_order: vec![ShelfTab::Downloads, ShelfTab::Images, ShelfTab::Screenshots],
            hidden_tabs: vec![ShelfTab::Images, ShelfTab::Downloads],
            downloads_enabled: false,
            text_enabled: true,
            links_enabled: true,
            tables_enabled: true,
            sort: katran::sorting::SortSpec {
                mode: katran::sorting::SortMode::Origin,
                reverse: true,
                seed: 42,
            },
            ..Settings::default()
        };
        merge_tab_settings(&mut draft, &current);
        assert_eq!(draft.tab_order, current.tab_order);
        assert_eq!(draft.hidden_tabs, current.hidden_tabs);
        assert!(!draft.downloads_enabled);
        assert!(draft.text_enabled);
        assert!(draft.links_enabled);
        assert!(draft.tables_enabled);
        assert_eq!(draft.sort, current.sort);
        assert_eq!(draft.gallery_columns, 7);
        assert!(draft.capture_on_start);
    }

    #[test]
    fn theme_applies_immediately_without_saving_unrelated_draft_fields() {
        use katran::theme::{Preset, ThemePreferences};
        let root = tempfile::tempdir().unwrap();
        let mut api = Service::open(root.path(), 1_000_000).unwrap();
        let saved: Settings =
            serde_json::from_value(call(&mut api, Command::GetSettings)["result"].clone()).unwrap();
        let mut draft = Some(Settings {
            gallery_columns: 7,
            ..saved.clone()
        });
        let blue = ThemePreferences {
            preset: Preset::BlueExperimental,
            accent: Some([40, 100, 220]),
            decoration: false,
            lily_background: None,
            custom_background: None,
            glass: false,
            compact_header: false,
            optical_strength: 0,
            ..Default::default()
        };
        apply_theme(&mut api, &mut draft, blue.clone()).unwrap();
        let current: Settings =
            serde_json::from_value(call(&mut api, Command::GetSettings)["result"].clone()).unwrap();
        assert_eq!(current.theme, blue);
        assert_eq!(current.gallery_columns, saved.gallery_columns);
        assert_eq!(draft.as_ref().unwrap().gallery_columns, 7);
        assert_eq!(draft.as_ref().unwrap().theme, blue);
        let mut stale = Settings {
            gallery_columns: 9,
            ..saved
        };
        merge_tab_settings(&mut stale, &current);
        assert_eq!(stale.theme, blue);
        assert_eq!(stale.gallery_columns, 9);
        call(&mut api, Command::SetSettings { settings: stale });
        assert_eq!(
            call(&mut api, Command::Themes)["result"]["current"]["preset"],
            "blue_experimental"
        );
        apply_theme(&mut api, &mut draft, ThemePreferences::default()).unwrap();
        assert_eq!(
            call(&mut api, Command::Themes)["result"]["current"]["preset"],
            "standard"
        );
    }

    #[test]
    fn global_recorder_saves_only_binding_and_keeps_draft_changes() {
        use super::super::shortcuts_ui::{Editor, Intent};
        let root = tempfile::tempdir().unwrap();
        let mut api = Service::open(root.path(), 1_000_000).unwrap();
        let saved: Settings =
            serde_json::from_value(call(&mut api, Command::GetSettings)["result"].clone()).unwrap();
        let mut draft = Some(Settings {
            gallery_columns: 7,
            ..saved.clone()
        });
        let mut editor = Editor::new("overlay_hotkey", "Вызов Katran", "");
        assert!(!apply_global_hotkey(
            &mut api,
            &mut editor,
            Intent::Set {
                binding: "A".into(),
                replace: false
            },
            &mut draft
        ));
        assert_eq!(
            call(&mut api, Command::GetSettings)["result"]["overlay_hotkey"],
            ""
        );
        assert!(apply_global_hotkey(
            &mut api,
            &mut editor,
            Intent::Set {
                binding: "Alt R".into(),
                replace: false
            },
            &mut draft
        ));
        let stored = call(&mut api, Command::GetSettings);
        assert_eq!(stored["result"]["overlay_hotkey"], "Alt R");
        assert_eq!(stored["result"]["gallery_columns"], saved.gallery_columns);
        assert_eq!(draft.as_ref().unwrap().gallery_columns, 7);
        assert_eq!(draft.as_ref().unwrap().overlay_hotkey, "Alt R");
        assert!(apply_global_hotkey(
            &mut api,
            &mut editor,
            Intent::Cancel,
            &mut draft
        ));
        assert_eq!(
            call(&mut api, Command::GetSettings)["result"]["overlay_hotkey"],
            "Alt R"
        );
        assert!(apply_global_hotkey(
            &mut api,
            &mut editor,
            Intent::Set {
                binding: String::new(),
                replace: false
            },
            &mut draft
        ));
        assert_eq!(
            call(&mut api, Command::GetSettings)["result"]["overlay_hotkey"],
            ""
        );
        assert_eq!(draft.as_ref().unwrap().gallery_columns, 7);
        assert!(draft.unwrap().overlay_hotkey.is_empty());
    }

    #[test]
    fn global_editor_consumes_chord_and_escape_and_retry_is_one_shot() {
        use super::super::shortcuts_ui::{Editor, Intent};
        let ctx = egui::Context::default();
        let mut editor = Editor::new("overlay_hotkey", "Вызов Katran", "Alt R");
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            assert!(editor.input(ui.ctx()).is_none());
        });
        output.textures_delta.clear();
        let input = egui::RawInput {
            events: vec![
                egui::Event::Key {
                    key: egui::Key::R,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::ALT,
                },
                egui::Event::Text("r".into()),
            ],
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            assert!(matches!(editor.input(ui.ctx()), Some(Intent::Set { binding, .. }) if binding == "Alt R"));
            assert!(ui.ctx().input(|i| i.events.is_empty()));
        });
        output.textures_delta.clear();
        let ctx = egui::Context::default();
        let mut editor = Editor::new("overlay_hotkey", "Вызов Katran", "Alt R");
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            editor.input(ui.ctx());
        });
        output.textures_delta.clear();
        let input = egui::RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            assert!(matches!(editor.input(ui.ctx()), Some(Intent::Cancel)));
            assert!(ui.ctx().input(|i| i.events.is_empty()));
        });
        output.textures_delta.clear();
        let mut state = State {
            overlay_retry: true,
            ..Default::default()
        };
        assert!(state.take_overlay_retry());
        assert!(!state.take_overlay_retry());
    }
}
#[cfg(test)]
mod optical_layout_tests {
    use super::*;
    #[test]
    fn optical_options_fit_and_are_hidden_when_disabled() {
        for scale in [1.0, 1.5, 2.0] {
            for width in [320.0, 580.0, 900.0] {
                for enabled in [false, true] {
                    let ctx = egui::Context::default();
                    ctx.set_pixels_per_point(scale);
                    super::super::ui_style::install(&ctx);
                    let mut theme = katran::theme::ThemePreferences {
                        optical_strength: if enabled { 65 } else { 0 },
                        ..Default::default()
                    };
                    let mut allocated = egui::Rect::NOTHING;
                    let mut boundary = egui::Rect::NOTHING;
                    let mut output = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::vec2(width + 32.0, 1600.0),
                            )),
                            ..Default::default()
                        },
                        |ui| {
                            ui.set_width(width);
                            ui.set_max_width(width);
                            boundary = ui.max_rect();
                            optical_settings(ui, &mut theme);
                            allocated = ui.min_rect();
                        },
                    );
                    output.textures_delta.clear();
                    assert!(
                        allocated.right() <= boundary.right() + 1.0,
                        "width={width}, scale={scale}: {allocated:?} exceeds {boundary:?}"
                    );
                    for title in [
                        "Сила эффекта",
                        "Преломление",
                        "Размытие",
                        "Краевые блики",
                        "Разделение цветов",
                    ] {
                        let visible = output.shapes.iter().any(
                            |s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()==title),
                        );
                        assert_eq!(visible, enabled, "{title}, width={width}, scale={scale}");
                    }
                }
            }
        }
    }
}
