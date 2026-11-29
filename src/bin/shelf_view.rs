use super::i18n::tr;
use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
enum PreviewDrag {
    Pan,
    Export,
}

pub(super) fn card_outline(ctx: &egui::Context, selected: bool) -> Option<egui::Stroke> {
    selected.then(|| {
        egui::Stroke::new(
            2.0,
            theme_ui::color(
                ctx,
                theme_ui::Role::SelectionOutline,
                Color32::from_gray(180),
            ),
        )
    })
}

pub(super) fn paint_cursor(ui: &egui::Ui, rect: egui::Rect) {
    let tip = rect.right_bottom() - egui::vec2(5.0, 5.0);
    let color = theme_ui::color(ui.ctx(), theme_ui::Role::Accent, Color32::from_gray(220));
    ui.painter().line_segment(
        [tip - egui::vec2(10.0, 0.0), tip],
        egui::Stroke::new(2.0, color),
    );
    ui.painter().line_segment(
        [tip - egui::vec2(0.0, 10.0), tip],
        egui::Stroke::new(2.0, color),
    );
}

fn preview_drag(factor: f64) -> PreviewDrag {
    if factor > 1.0 {
        PreviewDrag::Pan
    } else {
        PreviewDrag::Export
    }
}

fn latched_preview_drag(
    previous: Option<PreviewDrag>,
    started: bool,
    factor: f64,
) -> Option<PreviewDrag> {
    if started {
        Some(preview_drag(factor))
    } else {
        previous
    }
}

fn preview_pan_command(
    primary_pan: bool,
    middle_pan: bool,
    delta: Vec2,
    viewport: katran::preview_view::Size,
    fitted: katran::preview_view::Size,
) -> Option<Command> {
    (primary_pan || middle_pan).then_some(Command::PanPreview {
        delta: katran::preview_view::Point {
            x: delta.x,
            y: delta.y,
        },
        viewport,
        fitted,
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct PodsPreviewLayout {
    canvas: Vec2,
    metadata_height: f32,
}

fn pods_preview_layout(width: f32, height: f32) -> PodsPreviewLayout {
    let canvas_height = (height * 0.42).clamp(0.0, 300.0);
    PodsPreviewLayout {
        canvas: Vec2::new(width.max(0.0), canvas_height),
        metadata_height: (height - canvas_height).max(0.0),
    }
}

fn stream_row_height(viewport: f32, rows: u8, gap: f32) -> f32 {
    ((viewport - gap * f32::from(rows.saturating_sub(1))) / f32::from(rows.max(1))).max(72.0)
}

fn shelf_scrollbar_style(gap: f32) -> egui::style::ScrollStyle {
    let mut scroll = egui::style::ScrollStyle::solid();
    scroll.bar_width = gap;
    scroll.bar_inner_margin = gap;
    // The panel already provides the matching 12 pt window-edge inset.
    scroll.bar_outer_margin = 0.0;
    scroll.handle_min_length = gap * 3.0;
    scroll.floating = true;
    scroll.floating_width = gap;
    // Keep space for the card gap, scrollbar and matching window-edge gap.
    scroll.floating_allocated_width =
        scroll.bar_inner_margin + scroll.bar_width + scroll.bar_outer_margin;
    scroll.dormant_handle_opacity = 1.0;
    scroll.active_handle_opacity = 1.0;
    scroll.dormant_background_opacity = 1.0;
    scroll.active_background_opacity = 1.0;
    scroll
}

fn shelf_content_width(available_width: f32, reserved_scrollbar_width: f32) -> f32 {
    (available_width - reserved_scrollbar_width).max(1.0)
}

pub(super) fn double_click_delay() -> f64 {
    #[cfg(windows)]
    {
        let milliseconds =
            unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime() };
        f64::from(milliseconds) / 1000.0
    }
    #[cfg(not(windows))]
    {
        0.5
    }
}

pub(super) struct Click {
    id: i64,
    position: egui::Pos2,
    revision: Value,
    view_generation: Value,
    activation_serial: Value,
    selection: Value,
    cursor: Value,
    deadline: f64,
    second_press_in_time: bool,
    defer_replace: bool,
}

impl Click {
    fn near(&self, position: egui::Pos2, ctx: &egui::Context) -> bool {
        let distance = ctx.options(|options| options.input_options.max_click_dist);
        self.position.distance_sq(position) <= distance * distance
    }

    fn matches_view(&self, state: &Value) -> bool {
        self.view_generation == state["view_generation"]
            && self.activation_serial == state["activation_serial"]
            && self.selection == state["selected"]
            && self.cursor == state["cursor"]
            && state["preview"].is_null()
    }
}

impl Shelf {
    pub(super) fn shelf_item_click(
        &mut self,
        event: &Value,
        response: &egui::Response,
        ctx: &egui::Context,
    ) {
        let primary = egui::PointerButton::Primary;
        if !response.clicked_by(primary)
            || self.api.is_none()
            || self.modal_owns_input()
            || self.overlay_ui.pending
        {
            return;
        }
        let Some(id) = event["id"].as_i64() else {
            return;
        };
        let Some(position) = response.interact_pointer_pos() else {
            return;
        };
        let (now, modifiers) = ctx.input(|input| {
            let modifiers = input
                .events
                .iter()
                .rev()
                .find_map(|event| match event {
                    egui::Event::PointerButton {
                        pos,
                        button,
                        pressed: false,
                        modifiers,
                    } if *button == primary && *pos == position => Some(*modifiers),
                    _ => None,
                })
                .unwrap_or(input.modifiers);
            (input.time, modifiers)
        });
        let previous = self.shelf_click.take();
        let plain = modifiers.is_none();
        if plain
            && previous.is_some_and(|click| {
                click.id == id
                    && click.revision == event["revision"]
                    && (now <= click.deadline || click.second_press_in_time)
                    && click.near(position, ctx)
                    && click.matches_view(&self.state)
            })
        {
            self.run("paste_previous".into(), ctx);
            return;
        }

        // A first click on a selected group member might start a double click.
        // Leave the selection intact until the click interval has elapsed.
        let defer_replace = plain
            && self.state["selected"]
                .as_array()
                .is_some_and(|selection| selection.len() > 1 && selection.contains(&event["id"]));
        if !defer_replace {
            self.state = self.call(Command::Select {
                id,
                mode: mode(modifiers),
            });
        }
        if plain
            && self.state["selected"]
                .as_array()
                .is_some_and(|selection| selection.contains(&event["id"]))
        {
            self.shelf_click = Some(Click {
                id,
                position,
                revision: event["revision"].clone(),
                view_generation: self.state["view_generation"].clone(),
                activation_serial: self.state["activation_serial"].clone(),
                selection: self.state["selected"].clone(),
                cursor: self.state["cursor"].clone(),
                deadline: now + self.shelf_double_click_delay,
                second_press_in_time: false,
                defer_replace,
            });
        }
    }

    fn settle_shelf_click(&mut self, ctx: &egui::Context, visible: &[Value]) {
        let Some(mut click) = self.shelf_click.take() else {
            return;
        };
        let (now, focused, second_press) = ctx.input(|input| {
            let pointer = &input.pointer;
            let second_press = pointer.button_down(egui::PointerButton::Primary)
                && pointer.could_any_button_be_click()
                && pointer
                    .press_start_time()
                    .is_some_and(|time| time <= click.deadline);
            (
                input.time,
                input.focused,
                pointer.press_origin().filter(|_| second_press),
            )
        });
        if !focused
            || self.modal_owns_input()
            || self.overlay_ui.pending
            || !click.matches_view(&self.state)
        {
            return;
        }
        if second_press.is_some_and(|position| click.near(position, ctx)) {
            click.second_press_in_time = true;
            self.shelf_click = Some(click);
            return;
        }
        if now < click.deadline {
            if click.defer_replace {
                ctx.request_repaint_after(Duration::from_secs_f64(click.deadline - now));
            }
            self.shelf_click = Some(click);
            return;
        }
        if click.defer_replace
            && self.api.is_some()
            && visible
                .iter()
                .any(|event| event["id"] == click.id && event["revision"] == click.revision)
        {
            self.state = self.call(Command::Select {
                id: click.id,
                mode: SelectionMode::Replace,
            });
        }
    }

    pub(super) fn shelf_view(
        &mut self,
        root: &mut egui::Ui,
        ctx: &egui::Context,
        visible: &[Value],
        gallery: bool,
        columns: usize,
    ) {
        self.images.begin_frame();
        if self.state["view"] != "details" || !self.state["preview"].is_null() {
            self.details_metadata.reset();
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme_ui::color(
                        ctx,
                        theme_ui::Role::Background,
                        Color32::TRANSPARENT,
                    ))
                    .inner_margin(12),
            )
            .show(root, |ui| {
                if self.state["tab"] == "downloads" && self.sources.downloads_over_limit {
                    ui.label(tr(
                        "В папке Downloads больше 20 000 записей. Это предел Katran, включая файлы и папки во вложенных папках. Пожалуйста, разберите свою свалку или выберите папку поменьше.",
                        "Downloads contains more than 20,000 entries, the Katran limit (including files and folders in subfolders). Please tidy up your pile or choose a smaller folder.",
                    ));
                    ui.add_space(8.0);
                }
                if let Some(id) = self.state["preview"].as_i64() {
                    if let Some(event) = visible.iter().find(|e| e["id"] == id) {
                        if is_notion_row(event) {
                            self.show_notion_folder_reader(ui);
                        } else if let Some(target) = super::media_preview_ui::target(event, &self.state, true) {
                            if let Some(api) = self.api.as_mut() {
                                self.media_preview.show_with_poster(ui, &target, event, &mut self.images, &mut |command| api.execute(Request { api_version: 1, request_id: "media-ui".into(), command }));
                            } else { ui.weak(tr("Видео временно недоступно", "Video temporarily unavailable")); }
                        } else if self.state["tab"] == "pods" && event["kind"] == "text_fragment" {
                            let revision = event["revision"].as_str().unwrap_or("");
                            if self.api.is_some() && self.pods_ui.description_needed(id, revision) {
                                let description = self.call(Command::DescribePod { id });
                                self.pods_ui.set_description(id, revision, description);
                            }
                            let description =
                                self.pods_ui.description().cloned().unwrap_or(Value::Null);
                            let mut full_event = event.clone();
                            if let Some(text) = description["text"].as_str() {
                                full_event["text_preview"] = Value::String(text.to_owned());
                            }
                            let width = ui.available_width();
                            let height = ui.available_height().max(32.0);
                            let layout = pods_preview_layout(width, height);
                            ui.vertical_centered(|ui| {
                                let (canvas, _) =
                                    ui.allocate_exact_size(layout.canvas, egui::Sense::hover());
                                #[cfg(test)]
                                ctx.data_mut(|data| {
                                    data.insert_temp(egui::Id::new("pod-preview-canvas"), canvas)
                                });
                                self.pods_ui.paint(ui, &full_event, canvas);
                                egui::ScrollArea::vertical()
                                    .id_salt("pods-metadata")
                                    .max_height(layout.metadata_height)
                                    .show(ui, |ui| {
                                        ui.set_width(width);
                                        ui.vertical_centered(|ui| {
                                            ui.heading(
                                                description["name"].as_str().unwrap_or("Pods"),
                                            );
                                            if description.is_null() {
                                                ui.label(tr(
                                                    "Метаданные недоступны",
                                                    "Metadata unavailable",
                                                ));
                                            } else {
                                                ui.label(format!(
                                                    "UTF-8: {} {} · UTF-16: {}",
                                                    description["utf8_bytes"],
                                                    tr("байт", "bytes"),
                                                    description["utf16_units"]
                                                ));
                                                if let Some(points) =
                                                    description["codepoints"].as_array()
                                                {
                                                    for point in points {
                                                        ui.label(format!(
                                                            "{} · {}",
                                                            point["codepoint"]
                                                                .as_str()
                                                                .unwrap_or(""),
                                                            point["name"].as_str().unwrap_or("")
                                                        ));
                                                        ui.weak(
                                                            point["utf8"].as_str().unwrap_or(""),
                                                        );
                                                    }
                                                }
                                                if description["metadata_truncated"] == true {
                                                    ui.weak(tr(
                                                        "Показана часть метаданных",
                                                        "Only part of the metadata is shown",
                                                    ));
                                                }
                                            }
                                        });
                                    });
                            });
                        } else if event["kind"] == "table_fragment" {
                            if let Some(api) = self.api.as_mut() {
                                self.table_preview.show(ui, event, api);
                            }
                        } else if (self.state["tab"] == "text" && event["kind"] == "text_fragment")
                            || (self.state["tab"] == "pages" && event["name"].as_str().is_some_and(|name| katran::file_types::is_markdown(std::path::Path::new(name))))
                        {
                            let preferences = self.text_reader_preferences();
                            let preferences = self.text_preview.reader_draft.unwrap_or(preferences);
                            if !self.modal_owns_input() && !super::search_or_text_edit_focused(ctx) {
                                super::workspace_ui::arm_selection_copy(ctx, false);
                            }
                            self.pods_ui.begin_frame();
                            self.text_preview.show_reader(ui, event, preferences, &mut self.pods_ui);
                            self.pods_ui.end_frame();
                            if let Some(target) = self.text_preview.attachment_request.take() {
                                self.call(Command::OpenPageAttachment { id, target });
                            }
                        } else if matches!(
                            event["kind"].as_str(),
                            Some("text_fragment" | "link_fragment")
                        ) || katran::file_types::is_markdown(std::path::Path::new(
                            event["name"].as_str().unwrap_or(""),
                        )) {
                            self.text_preview.show(ui, event);
                        } else {
                            let width = ui.available_width();
                            let height = ui.available_height();
                            let (title, _) = ui
                                .allocate_exact_size(Vec2::new(width, 32.0), egui::Sense::hover());
                            let name = event["name"].as_str().unwrap_or(tr("Изображение", "Image"));
                            let mut job = egui::text::LayoutJob::simple_singleline(
                                name.into(),
                                egui::FontId::proportional(16.0),
                                Color32::from_gray(235),
                            );
                            job.wrap.max_width = title.width();
                            job.wrap.max_rows = 1;
                            job.wrap.overflow_character = Some('…');
                            let galley = ui.fonts_mut(|f| f.layout_job(job));
                            let position = title.center() - galley.size() / 2.0;
                            ui.painter_at(title)
                                .galley(position, galley, Color32::from_gray(235));
                            let (canvas, response) = ui.allocate_exact_size(
                                Vec2::new(width, (height - 40.0).max(32.0)),
                                egui::Sense::click_and_drag(),
                            );
                            let mut image_rect = None;
                            let drag_id = response.id.with(("preview-drag", id));
                            // Resolve the gesture even while a background job owns the API
                            // or the preview texture is loading. Neither may enable export.
                            let factor =
                                self.state["preview_view"]["factor"].as_f64().unwrap_or(1.0);
                            let started = response.drag_started_by(egui::PointerButton::Primary);
                            let intent = ctx.data_mut(|data| {
                                let intent = latched_preview_drag(
                                    data.get_temp::<PreviewDrag>(drag_id),
                                    started,
                                    factor,
                                );
                                if let Some(intent) = intent {
                                    data.insert_temp(drag_id, intent);
                                }
                                intent
                            });
                            let mut export_started =
                                started && intent == Some(PreviewDrag::Export) && factor <= 1.0;
                            if self.api.is_some()
                                && let Some(size) = self.images.fitted_preview_size(event, canvas)
                            {
                                use katran::preview_view::{Point, Size};
                                let viewport = Size {
                                    width: canvas.width(),
                                    height: canvas.height(),
                                };
                                let fitted = Size {
                                    width: size.x,
                                    height: size.y,
                                };
                                if response.hovered() {
                                    let (wheel, center_zoom, cursor) = ui.input(|i| {
                                        (
                                            i.smooth_scroll_delta().y,
                                            i.zoom_delta(),
                                            i.pointer.hover_pos(),
                                        )
                                    });
                                    if wheel.abs() > 0.01
                                        && let Some(cursor) = cursor
                                    {
                                        self.state = self.call(Command::ZoomPreview {
                                            multiplier: (wheel * 0.003).exp(),
                                            anchor: Point {
                                                x: cursor.x - canvas.min.x,
                                                y: cursor.y - canvas.min.y,
                                            },
                                            viewport,
                                            fitted,
                                        });
                                    }
                                    if (center_zoom - 1.0).abs() > 0.001 {
                                        self.state = self.call(Command::ZoomPreview {
                                            multiplier: center_zoom,
                                            anchor: Point {
                                                x: viewport.width / 2.0,
                                                y: viewport.height / 2.0,
                                            },
                                            viewport,
                                            fitted,
                                        });
                                    }
                                }
                                let factor =
                                    self.state["preview_view"]["factor"].as_f64().unwrap_or(1.0);
                                export_started &= factor <= 1.0;
                                let primary_pan = response.dragged_by(egui::PointerButton::Primary)
                                    && intent == Some(PreviewDrag::Pan);
                                let middle_pan = response.dragged_by(egui::PointerButton::Middle);
                                if let Some(command) = preview_pan_command(
                                    primary_pan,
                                    middle_pan,
                                    ctx.input(|i| i.pointer.delta()),
                                    viewport,
                                    fitted,
                                ) {
                                    self.state = self.call(command);
                                }
                                if primary_pan || middle_pan {
                                    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
                                } else if response.hovered()
                                    && preview_drag(factor) == PreviewDrag::Pan
                                {
                                    ctx.set_cursor_icon(egui::CursorIcon::Grab);
                                }
                                let geometry =
                                    self.call(Command::PreviewGeometry { viewport, fitted });
                                if let (Some(left), Some(top), Some(width), Some(height)) = (
                                    geometry["left"].as_f64(),
                                    geometry["top"].as_f64(),
                                    geometry["width"].as_f64(),
                                    geometry["height"].as_f64(),
                                ) {
                                    image_rect = Some(egui::Rect::from_min_size(
                                        canvas.min + Vec2::new(left as f32, top as f32),
                                        Vec2::new(width as f32, height as f32),
                                    ));
                                }
                            }
                            if !ctx.input(|i| i.pointer.button_down(egui::PointerButton::Primary)) {
                                ctx.data_mut(|data| data.remove::<PreviewDrag>(drag_id));
                            }
                            self.images.paint_preview(ui, event, canvas, image_rect);
                            if export_started {
                                self.start_drag(vec![id], ctx);
                            }
                            if let Some(index) = visible.iter().position(|e| e["id"] == id) {
                                let neighbors = [
                                    index.checked_sub(1),
                                    index.checked_add(1).filter(|n| *n < visible.len()),
                                ];
                                for neighbor in neighbors.into_iter().flatten() {
                                    self.images.prefetch(ctx, &visible[neighbor], 1400);
                                }
                            }
                        }
                    }
                } else if self.state["tab"] == "pages" && visible.is_empty() {
                    self.images.clear_preview_geometry();
                    if self.query.trim().is_empty() {
                        ui.add_space(20.0);
                        ui.vertical_centered(|ui| {
                            ui.heading("Pages");
                            ui.label(tr(
                                "Выбери заметки в Text и нажми Ctrl+K → Перенести в Pages.",
                                "Select notes in Text and use Ctrl+K → Move to Pages.",
                            ));
                            if ui.button(tr("Открыть папку Pages", "Open Pages folder")).clicked() {
                                self.call(Command::ShowPagesFolder);
                            }
                        });
                    } else {
                        ui.label(tr("Страницы не найдены.", "No pages found."));
                    }
                } else if self.state["tab"] == "translate" && visible.is_empty() {
                    self.images.clear_preview_geometry();
                    ui.label(tr("Здесь появятся готовые переводы изображений.", "Completed image translations will appear here."));
                } else if self.state["view"] == "details" {
                    self.details_view(ui, ctx, visible);
                } else {
                    self.images.clear_preview_geometry();
                    if visible.is_empty() {
                        ui.label(tr(
                            "Полка пуста. Ctrl K → Включить захват, затем скопируйте изображение.",
                            "The shelf is empty. Ctrl K → Enable capture, then copy an image.",
                        ));
                    }
                    let gap = gallery_card::GAP;
                    ui.spacing_mut().item_spacing = Vec2::splat(gap);
                    let pods = self.state["tab"] == "pods";
                    let links = self.state["tab"] == "links";
                    let compact = gallery && (pods || links);
                    let theme = ctx
                        .data(|data| {
                            data.get_temp::<katran::theme::ThemePreferences>(egui::Id::new(
                                "katran-theme-preferences",
                            ))
                        })
                        .unwrap_or_default();
                    // Reserve a separate lane for the handle so it never covers a card.
                    ui.style_mut().spacing.scroll = shelf_scrollbar_style(gap);
                    let scroll = &mut ui.style_mut().spacing.scroll;
                    // The floating bar uses a full, fixed lane when visible.
                    // Its handle has the same width on hover, so neither the
                    // cards nor the handle move sideways during scrolling.
                    let reserved_scrollbar_width = scroll.floating_allocated_width;
                    if theme.scrollbar_glass || theme_ui::is_blue(ctx) {
                        scroll.foreground_color = true;
                        let visuals = &mut ui.style_mut().visuals;
                        visuals.extreme_bg_color = if theme.scrollbar_glass {
                            Color32::from_rgba_unmultiplied(230, 240, 255, 24)
                        } else {
                            Color32::from_rgba_unmultiplied(90, 140, 205, 38)
                        };
                        let accent = if theme.scrollbar_glass {
                            Color32::from_rgba_unmultiplied(225, 240, 255, 145)
                        } else {
                            theme_ui::color(
                                ctx,
                                theme_ui::Role::Accent,
                                Color32::from_rgb(107, 174, 255),
                            )
                        };
                        visuals.widgets.inactive.fg_stroke.color = accent.gamma_multiply(0.7);
                        visuals.widgets.hovered.fg_stroke.color = accent;
                        visuals.widgets.active.fg_stroke.color = accent;
                    }
                    let scroll_id = ui.make_persistent_id(egui::IdSalt::new("shelf-scroll"));
                    let activity_id = scroll_id.with("activity");
                    let offset = egui::scroll_area::State::load(ctx, scroll_id)
                        .map_or(0.0, |state| state.offset.y);
                    let (now, wheel, pointer_inside, pointer_down) = ctx.input(|input| {
                        (
                            input.time,
                            input.smooth_scroll_delta().y,
                            input
                                .pointer
                                .hover_pos()
                                .is_some_and(|pos| ui.max_rect().contains(pos)),
                            input.pointer.any_down(),
                        )
                    });
                    let (last_offset, mut last_activity) = ctx.data(|data| {
                        data.get_temp::<(f32, f64)>(activity_id)
                            .unwrap_or((offset, f64::NEG_INFINITY))
                    });
                    if (pointer_inside && wheel.abs() > 0.01) || (offset - last_offset).abs() > 0.01
                    {
                        last_activity = now;
                    }
                    let active = now - last_activity < 0.8;
                    if active && pointer_down {
                        last_activity = now;
                    }
                    ctx.data_mut(|data| data.insert_temp(activity_id, (offset, last_activity)));
                    if !theme.scrollbar_always_visible && active {
                        ctx.request_repaint_after(std::time::Duration::from_millis(850));
                    }
                    let visibility = if theme.scrollbar_always_visible || active {
                        egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded
                    } else {
                        egui::scroll_area::ScrollBarVisibility::AlwaysHidden
                    };
                    let full_width = ui.available_width().max(1.0);
                    let dimensions = |width: f32| {
                        let layout = katran::compact_layout::compact_layout(
                            width,
                            columns,
                            gap,
                            48.0,
                            f32::INFINITY,
                        );
                        let cell_width = if compact {
                            layout.tile_width
                        } else if gallery {
                            ((width - gap * (columns - 1) as f32) / columns as f32).max(1.0)
                        } else {
                            width.max(80.0)
                        };
                        let height = if compact {
                            cell_width
                        } else if gallery {
                            cell_width + 54.0
                        } else {
                            stream_row_height(ui.available_height(), self.stream_rows, gap)
                        };
                        (layout, cell_width, height)
                    };
                    // Keep card geometry stable across filters; egui still draws the thumb only
                    // when this reserved lane is needed for overflow.
                    let inner_width = shelf_content_width(full_width, reserved_scrollbar_width);
                    let (compact_layout, cell_width, height) = dimensions(inner_width);
                    let grouped = self.state["tab"] == "pods" && self.state["emoji_catalogue"] == true;
                    let layout = category_divider::layout(visible, columns, height, gap, grouped);
                    let banana = scroll_inertia_ui::begin(ui, scroll_id, &theme, self.scroll);
                    let mut area = egui::ScrollArea::vertical()
                        .id_salt("shelf-scroll")
                        .auto_shrink([false, false])
                        .scroll_bar_visibility(visibility);
                    if self.scroll
                        && let Some(index) =
                            visible.iter().position(|e| e["id"] == self.state["cursor"])
                    {
                        let offset = egui::scroll_area::State::load(ctx, scroll_id)
                            .map_or(0.0, |state| state.offset.y);
                        if let Some(row) = layout.rows.iter().find(|row| matches!(&row.kind, category_divider::Kind::Cards(range) if range.contains(&index))) {
                            area = area.vertical_scroll_offset(ensure_visible_offset(offset, ui.available_height(), row.top, row.height));
                        }
                    }
                    self.scroll = false;
                    self.pods_ui.begin_frame();
                    let _area_output = area.show_viewport(ui, |ui, viewport| {
                        ui.set_max_width(inner_width);
                        let (content, _) = ui.allocate_exact_size(egui::vec2(inner_width, layout.height), egui::Sense::hover());
                        for (row, item) in layout.rows.iter().enumerate() {
                            if item.top + item.height < viewport.top() || item.top > viewport.bottom() { continue; }
                            let rect = egui::Rect::from_min_size(content.min + egui::vec2(0.0, item.top), egui::vec2(inner_width, item.height));
                            match &item.kind {
                                category_divider::Kind::Divider { level, label } => {
                                    let style = if *level == "group" { 16.0 } else { 12.0 };
                                    ui.painter().text(rect.left_center() + egui::vec2(4.0, 0.0), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(style), Color32::from_gray(if *level == "group" { 235 } else { 170 }));
                                    ui.painter().line_segment([rect.left_bottom(), rect.right_bottom()], egui::Stroke::new(1.0, Color32::from_white_alpha(28)));
                                }
                                category_divider::Kind::Cards(range) => {
                            let entrance = self.gallery_entrance.for_row(item.top, viewport.top(), item.height);
                            ui.scope_builder(egui::UiBuilder::new().id_salt(("shelf-row", row)).max_rect(rect), |ui| ui.horizontal(|ui| {
                                #[cfg(test)]
                                if compact && row == 0 {
                                    ctx.data_mut(|data| {
                                        data.insert_temp(
                                            egui::Id::new("test-compact-row"),
                                            ui.max_rect(),
                                        )
                                    });
                                }
                                if compact && compact_layout.inset > 0.5 {
                                    ui.add_space(compact_layout.inset);
                                }
                                for event in &visible[range.clone()] {
                                    let criterion =
                                        sorting_ui::criterion(event, &self.state["sort"]);
                                    let id = event["id"].as_i64().unwrap();
                                    let selected = self.state["selected"]
                                        .as_array()
                                        .is_some_and(|s| s.contains(&Value::from(id)));
                                    let cursor = self.state["cursor"] == id;
                                    let (rect, response) = ui.allocate_exact_size(
                                        egui::vec2(cell_width, height),
                                        egui::Sense::click_and_drag(),
                                    );
                                    #[cfg(test)]
                                    ctx.data_mut(|data| {
                                        let mut rects = data
                                            .get_temp::<Vec<egui::Rect>>(egui::Id::new(
                                                "test-shelf-card-rects",
                                            ))
                                            .unwrap_or_default();
                                        rects.push(rect);
                                        data.insert_temp(
                                            egui::Id::new("test-shelf-card-rects"),
                                            rects,
                                        );
                                    });
                                    #[cfg(test)]
                                    if compact {
                                        ctx.data_mut(|data| {
                                            data.insert_temp(
                                                egui::Id::new("test-pod-tile-rect"),
                                                rect,
                                            );
                                            let mut rects = data
                                                .get_temp::<Vec<egui::Rect>>(egui::Id::new(
                                                    "test-compact-rects",
                                                ))
                                                .unwrap_or_default();
                                            rects.push(rect);
                                            data.insert_temp(
                                                egui::Id::new("test-compact-rects"),
                                                rects,
                                            );
                                        });
                                    }
                                    ui.painter().rect_filled(
                                        rect,
                                        8.0,
                                        theme_ui::color(
                                            ctx,
                                            if selected {
                                                theme_ui::Role::Selection
                                            } else {
                                                theme_ui::Role::Surface
                                            },
                                            Color32::from_gray(if selected { 74 } else { 46 }),
                                        ),
                                    );
                                    theme_ui::paint_selected_optical(ui, rect, 8.0, selected);
                                    if let Some(slot) =
                                        self.tag_material_cache.assignments.get(&id).and_then(|n| {
                                            self.tag_material_cache
                                                .slots
                                                .iter()
                                                .find(|slot| slot.number == *n)
                                        })
                                    {
                                        // Texture remains on the card surface, outside the image and text content.
                                        super::tag_material_ui::paint(ui, rect, slot);
                                    }
                                    if pods && compact {
                                        self.pods_ui.paint_gallery(ui, event, rect.shrink(6.0), entrance);
                                    } else if links && compact && event["source"] == "link_collection" {
                                        self.images.paint_at(ui, event, rect.shrink(6.0), 320);
                                    } else if links && compact {
                                        self.link_cards.paint(ui, event, rect.shrink(6.0));
                                    } else if gallery {
                                        let zones = gallery_card::geometry(rect);
                                        if self.state["tab"] == "pods" {
                                            self.pods_ui.paint_gallery(ui, event, zones.image, entrance);
                                        } else if event["kind"] == "table_fragment" {
                                            table_preview_ui::paint_card(ui, event, zones.image);
                                        } else if matches!(
                                            event["kind"].as_str(),
                                            Some("text_fragment" | "link_fragment")
                                        ) {
                                            text_preview_ui::paint_card(ui, event, zones.image);
                                        } else {
                                            self.images.paint_gallery(ui, event, zones.image, entrance);
                                        }
                                        let title = if let Some(name) =
                                            event["properties"]["display_name"].as_str()
                                        {
                                            name.to_owned()
                                        } else if is_notion_row(event) {
                                            event["name"].as_str().unwrap_or("").to_owned()
                                        } else if event["kind"] == "table_fragment" {
                                            table_preview_ui::card_title(event)
                                        } else if matches!(
                                            event["kind"].as_str(),
                                            Some("text_fragment" | "link_fragment")
                                        ) {
                                            text_preview_ui::card_title(event)
                                        } else {
                                            event["name"]
                                                .as_str()
                                                .unwrap_or(tr("Файл", "File"))
                                                .to_owned()
                                        };
                                        gallery_card::text(
                                            ui,
                                            zones.name,
                                            &title,
                                            14.0,
                                            self.tag_material_cache
                                                .assignments
                                                .get(&id)
                                                .and_then(|n| {
                                                    self.tag_material_cache
                                                        .slots
                                                        .iter()
                                                        .find(|slot| slot.number == *n)
                                                })
                                                .map(super::tag_material_ui::title_color)
                                                .unwrap_or(Color32::from_gray(235)),
                                        );
                                        let origin: katran::origin::Origin =
                                            serde_json::from_value(event["origin"].clone())
                                                .unwrap_or_default();
                                        let origin_label = origin.label().unwrap_or_else(|| {
                                            tr("Источник не определён", "Unknown source").into()
                                        });
                                        let mut label = criterion.as_ref().map_or_else(
                                            || origin_label.clone(),
                                            |criterion| {
                                                if self.state["sort"]["mode"] == "origin" {
                                                    criterion.clone()
                                                } else {
                                                    format!("{criterion} · {origin_label}")
                                                }
                                            },
                                        );
                                        if let Some(slot) =
                                            self.tag_material_cache.assignments.get(&id).and_then(
                                                |n| {
                                                    self.tag_material_cache
                                                        .slots
                                                        .iter()
                                                        .find(|slot| slot.number == *n)
                                                },
                                            )
                                        {
                                            label = format!("{} · {}", slot.name, label);
                                        }
                                        ui.painter_at(zones.origin).rect_filled(
                                            zones.origin,
                                            4.0,
                                            theme_ui::color(
                                                ctx,
                                                theme_ui::Role::Raised,
                                                Color32::from_gray(55),
                                            ),
                                        );
                                        gallery_card::text(
                                            ui,
                                            zones.origin.shrink2(Vec2::new(5.0, 0.0)),
                                            &label,
                                            12.0,
                                            Color32::from_rgb(183, 200, 203),
                                        );
                                    } else {
                                        let image_height = (rect.height() - 20.0).max(1.0);
                                        let image = egui::Rect::from_min_size(
                                            rect.min + Vec2::splat(10.0),
                                            Vec2::new(
                                                (image_height * 1.4667).min(176.0),
                                                image_height,
                                            ),
                                        );
                                        if self.state["tab"] == "pods" {
                                            self.pods_ui.paint(ui, event, image);
                                        } else if links && event["source"] != "link_collection" {
                                            let icon = egui::Rect::from_min_size(
                                                image.min,
                                                Vec2::splat(image.height()),
                                            );
                                            self.link_cards.paint(ui, event, icon);
                                        } else if event["kind"] == "table_fragment" {
                                            table_preview_ui::paint_card(ui, event, image);
                                        } else if matches!(
                                            event["kind"].as_str(),
                                            Some("text_fragment" | "link_fragment")
                                        ) {
                                            text_preview_ui::paint_card(ui, event, image);
                                        } else {
                                            self.images.paint_at(ui, event, image, 320);
                                        }
                                        let left = image.right() + 16.0;
                                        let width = (rect.right() - left - 10.0).max(1.0);
                                        let origin: katran::origin::Origin =
                                            serde_json::from_value(event["origin"].clone())
                                                .unwrap_or_default();
                                        let lines = [
                                            if event["source"] == "link_collection" {
                                                event["properties"]["display_name"].as_str()
                                                    .unwrap_or(tr("Коллекция ссылок", "Link collection"))
                                                    .to_owned()
                                            } else if links {
                                                event["properties"]["display_name"]
                                                    .as_str()
                                                    .filter(|name| !name.trim().is_empty())
                                                    .map(str::to_owned)
                                                    .or_else(|| {
                                                        event["text_preview"]
                                                            .as_str()
                                                            .and_then(|url| {
                                                                url::Url::parse(url).ok()
                                                            })
                                                            .and_then(|url| {
                                                                url.host_str().map(str::to_owned)
                                                            })
                                                    })
                                                    .unwrap_or_else(|| {
                                                        tr("Ссылка", "Link").to_owned()
                                                    })
                                            } else if let Some(name) =
                                                event["properties"]["display_name"].as_str()
                                            {
                                                name.to_owned()
                                            } else if is_notion_row(event) {
                                                event["name"].as_str().unwrap_or("").to_owned()
                                            } else if event["kind"] == "table_fragment" {
                                                table_preview_ui::card_title(event)
                                            } else if matches!(
                                                event["kind"].as_str(),
                                                Some("text_fragment" | "link_fragment")
                                            ) {
                                                text_preview_ui::card_title(event)
                                            } else {
                                                event["name"]
                                                    .as_str()
                                                    .unwrap_or(tr("Файл", "File"))
                                                    .to_owned()
                                            },
                                            if links {
                                                event["text_preview"]
                                                    .as_str()
                                                    .unwrap_or("")
                                                    .to_owned()
                                            } else {
                                                criterion.clone().unwrap_or_else(|| {
                                                    event["source"]
                                                        .as_str()
                                                        .unwrap_or("")
                                                        .to_owned()
                                                })
                                            },
                                            {
                                                let origin = origin.label().unwrap_or_else(|| {
                                                    tr("Источник не определён", "Unknown source")
                                                        .into()
                                                });
                                                self.tag_material_cache
                                                    .assignments
                                                    .get(&id)
                                                    .and_then(|n| {
                                                        self.tag_material_cache
                                                            .slots
                                                            .iter()
                                                            .find(|slot| slot.number == *n)
                                                    })
                                                    .map(|slot| {
                                                        format!("{} · {}", slot.name, origin)
                                                    })
                                                    .unwrap_or(origin)
                                            },
                                            if event["available"] == false {
                                                tr("Исходник недоступен", "Original unavailable")
                                            } else if event["storage"] == "cached" {
                                                tr("Временная копия", "Temporary copy")
                                            } else {
                                                tr("Исходный файл", "Original file")
                                            }
                                            .to_owned(),
                                        ];
                                        for (index, line) in lines.iter().enumerate() {
                                            if rect.top() + 12.0 + index as f32 * 28.0 + 24.0
                                                > rect.bottom()
                                            {
                                                break;
                                            }
                                            let r = egui::Rect::from_min_size(
                                                egui::pos2(
                                                    left,
                                                    rect.top() + 12.0 + index as f32 * 28.0,
                                                ),
                                                Vec2::new(width, 24.0),
                                            );
                                            gallery_card::text(
                                                ui,
                                                r,
                                                line,
                                                if index == 0 { 14.0 } else { 12.0 },
                                                Color32::from_gray(if index == 0 {
                                                    235
                                                } else {
                                                    180
                                                }),
                                            );
                                        }
                                    }
                                    if let Some(stroke) = card_outline(ctx, selected) {
                                        ui.painter().rect_stroke(
                                            rect,
                                            8.0,
                                            stroke,
                                            egui::StrokeKind::Inside,
                                        );
                                    }
                                    if cursor {
                                        paint_cursor(ui, rect);
                                    }
                                    if event["properties"]["pinned"] == true {
                                        let color = self
                                            .tag_material_cache
                                            .assignments
                                            .get(&id)
                                            .and_then(|n| {
                                                self.tag_material_cache
                                                    .slots
                                                    .iter()
                                                    .find(|slot| slot.number == *n)
                                            })
                                            .map(super::tag_material_ui::color)
                                            .unwrap_or(Color32::from_rgb(236, 159, 72));
                                        let dot = rect.left_top() + egui::vec2(9.0, 9.0);
                                        ui.painter().circle_filled(dot, 4.0, color);
                                        ui.painter().circle_stroke(
                                            dot,
                                            4.0,
                                            egui::Stroke::new(1.0, Color32::from_black_alpha(115)),
                                        );
                                    }
                                    let origin: katran::origin::Origin =
                                        serde_json::from_value(event["origin"].clone())
                                            .unwrap_or_default();
                                    let tag_name = self
                                        .tag_material_cache
                                        .assignments
                                        .get(&id)
                                        .and_then(|n| {
                                            self.tag_material_cache
                                                .slots
                                                .iter()
                                                .find(|slot| slot.number == *n)
                                        })
                                        .map(|slot| format!("{}: {}", tr("Тег", "Tag"), slot.name))
                                        .unwrap_or_default();
                                    let response = response.on_hover_text(format!(
                                        "{}\n{}\n{}\n{}",
                                        event["name"].as_str().unwrap_or(tr("Файл", "File")),
                                        origin.label().unwrap_or_else(|| tr(
                                            "Источник не определён",
                                            "Unknown source"
                                        )
                                        .into()),
                                        criterion.as_deref().unwrap_or(""),
                                        tag_name
                                    ));
                                    if response.drag_started() {
                                        if !selected {
                                            self.state = self.call(Command::Select {
                                                id,
                                                mode: katran::interaction::SelectionMode::Replace,
                                            });
                                        }
                                        let ids = self.state["selected"]
                                            .as_array()
                                            .into_iter()
                                            .flatten()
                                            .filter_map(Value::as_i64)
                                            .collect();
                                        self.start_drag(ids, ctx);
                                    }
                                    self.open_item_actions(id, &response, ctx);
                                    self.shelf_item_click(event, &response, ctx);
                                }
                            }));
                                }
                            }
                        }
                        if let Some(banana) = banana { banana.apply(ui, layout.height); }
                    });
                    self.pods_ui.end_frame();
                    #[cfg(test)]
                    ctx.data_mut(|data| {
                        data.insert_temp(
                            egui::Id::new("test-shelf-scroll-overflow"),
                            _area_output.content_size.y > _area_output.inner_rect.height(),
                        );
                    });
                }
            });
        self.settle_shelf_click(ctx, visible);
        self.images.end_frame(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use katran::preview_view::{Point, Size};

    #[test]
    fn shelf_click_selects_one_and_double_click_pastes_the_ordered_group() {
        use katran::{
            interaction::{ShelfTab, View},
            overlay,
        };
        use std::sync::{Arc, Mutex};

        fn target(hwnd: u64) -> overlay::Target {
            overlay::Target {
                hwnd,
                pid: hwnd as u32,
                process_started: hwnd,
            }
        }
        struct Receiver {
            foreground: u64,
            pasted: Arc<Mutex<Vec<(overlay::Target, u32)>>>,
        }
        impl overlay::Host for Receiver {
            fn foreground(&mut self) -> overlay::Result<u64> {
                Ok(self.foreground)
            }
            fn identity(&mut self, hwnd: u64) -> overlay::Result<overlay::Target> {
                Ok(target(hwnd))
            }
            fn work_area(&mut self, _: u64) -> overlay::Result<overlay::WorkArea> {
                unreachable!()
            }
            fn wait_modifiers_released(&mut self) -> overlay::Result<()> {
                Ok(())
            }
            fn activate(&mut self, hwnd: u64) -> overlay::Result<()> {
                self.foreground = hwnd;
                Ok(())
            }
            fn send_paste(
                &mut self,
                expected: overlay::Target,
                sequence: u32,
            ) -> overlay::Result<()> {
                self.pasted.lock().unwrap().push((expected, sequence));
                Ok(())
            }
            fn foreground_visit(
                &mut self,
                _: u64,
            ) -> overlay::Result<Option<overlay::ForegroundVisit>> {
                Ok(Some(overlay::ForegroundVisit {
                    target: Some(target(7)),
                    owner_foreground: self.foreground == 8,
                    visit_epoch: 1,
                }))
            }
        }
        struct Clipboard(Arc<Mutex<Vec<String>>>);
        impl katran::text_fragments::ClipboardSink for Clipboard {
            fn write(&self, text: &str) -> katran::Result<u32> {
                self.0.lock().unwrap().push(text.to_owned());
                Ok(77)
            }
        }

        for view in [View::Gallery, View::List, View::Details] {
            let root = tempfile::tempdir().unwrap();
            let mut app = super::super::tests::test_shelf(root.path());
            let pasted = Arc::new(Mutex::new(Vec::new()));
            let clipboard = Arc::new(Mutex::new(Vec::new()));
            app.native_window = 8;
            app.shelf_double_click_delay = 0.62;
            let api = app.api.as_mut().unwrap();
            api.set_overlay_host(Box::new(Receiver {
                foreground: 8,
                pasted: pasted.clone(),
            }));
            api.set_text_clipboard_sink(Box::new(Clipboard(clipboard.clone())));
            app.call(Command::SetTabEnabled {
                tab: ShelfTab::Pods,
                enabled: true,
            });
            let ids = ["🐄", "🦈"].map(|text| {
                app.call(Command::IngestText {
                    text: text.into(),
                    source: "test".into(),
                })["id"]
                    .as_i64()
                    .unwrap()
            });
            app.state = app.call(Command::SetTab {
                tab: ShelfTab::Pods,
            });
            app.state = app.call(Command::SetView { view });
            app.refresh();
            let visible = app.events.clone();
            app.state = app.call(Command::SetVisible {
                ids: visible
                    .iter()
                    .filter_map(|event| event["id"].as_i64())
                    .collect(),
            });
            let select_group = |app: &mut Shelf| {
                app.state = app.call(Command::Select {
                    id: ids[0],
                    mode: SelectionMode::Replace,
                });
                app.state = app.call(Command::Select {
                    id: ids[1],
                    mode: SelectionMode::Toggle,
                });
            };
            select_group(&mut app);

            let ctx = egui::Context::default();
            let frame = |app: &mut Shelf, time, events| {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        time: Some(time),
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(900.0, 680.0),
                        )),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        let gallery = view == View::Gallery;
                        app.shelf_view(ui, &ctx, &visible, gallery, if gallery { 4 } else { 1 });
                    },
                );
                output.textures_delta.clear();
            };
            frame(&mut app, 0.0, vec![]);
            let pos = ctx.data(|data| {
                if view == View::Details {
                    data.get_temp::<egui::Rect>(egui::Id::new(("test-details-card", ids[0])))
                        .unwrap()
                        .center()
                } else {
                    let index = visible
                        .iter()
                        .position(|event| event["id"] == ids[0])
                        .unwrap();
                    data.get_temp::<Vec<egui::Rect>>(egui::Id::new("test-shelf-card-rects"))
                        .unwrap()[index]
                        .center()
                }
            });
            let click = |app: &mut Shelf, time, duration, modifiers| {
                frame(
                    app,
                    time,
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed: true,
                            modifiers,
                        },
                    ],
                );
                frame(
                    app,
                    time + duration,
                    vec![egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers,
                    }],
                );
            };
            let plain = egui::Modifiers::NONE;
            click(&mut app, 1.0, 0.01, plain);
            assert!(app.shelf_click.is_some(), "{view:?}");
            frame(&mut app, 1.35, vec![]);
            assert_eq!(app.selected_ids(), ids, "{view:?}");
            frame(&mut app, 1.7, vec![]);
            assert_eq!(app.selected_ids(), [ids[0]], "{view:?}");
            assert!(!app.overlay_ui.pending);

            app.state = app.call(Command::Select {
                id: ids[1],
                mode: SelectionMode::Replace,
            });
            click(&mut app, 2.0, 0.01, egui::Modifiers::CTRL);
            let group = [ids[1], ids[0]];
            assert_eq!(app.selected_ids(), group, "{view:?}");
            click(&mut app, 2.1, 0.01, plain);
            assert_eq!(app.selected_ids(), group, "{view:?}");
            match view {
                // A pair inside Windows' delay but outside egui's default.
                View::Gallery => click(&mut app, 2.56, 0.01, plain),
                // The preceding Ctrl+click is close enough to form an egui triple.
                View::List => click(&mut app, 2.2, 0.01, plain),
                // The second press is timely even if its release arrives later.
                View::Details => click(&mut app, 2.71, 0.05, plain),
            }
            assert!(app.overlay_ui.pending, "{view:?}: {}", app.message);
            assert_eq!(app.selected_ids(), group, "{view:?}");
            let deadline = Instant::now() + Duration::from_secs(3);
            loop {
                let result = app.call(Command::CompletePastePrevious { owner_window: 8 });
                if result["state"] != "copying" {
                    assert_eq!(result["state"], "sent", "{view:?}: {}", app.message);
                    break;
                }
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(5));
            }
            assert_eq!(*clipboard.lock().unwrap(), ["🦈🐄"], "{view:?}");
            assert_eq!(*pasted.lock().unwrap(), [(target(7), 77)], "{view:?}");
        }
    }

    #[test]
    fn pods_preview_metadata_layout_keeps_canvas_full_width_and_scroll_bounded() {
        for (width, height) in [(320.0, 360.0), (960.0, 680.0)] {
            let root = tempfile::tempdir().unwrap();
            let mut app = super::super::tests::test_shelf(root.path());
            app.call(Command::SetTabEnabled {
                tab: katran::interaction::ShelfTab::Pods,
                enabled: true,
            });
            let event = app.call(Command::IngestText {
                text: "🐄".into(),
                source: "test".into(),
            });
            let id = event["id"].as_i64().unwrap();
            app.call(Command::SetTab {
                tab: katran::interaction::ShelfTab::Pods,
            });
            app.call(Command::SetVisible { ids: vec![id] });
            app.call(Command::Select {
                id,
                mode: SelectionMode::Replace,
            });
            app.state = app.call(Command::TogglePreview);
            let title = "UNICODE NAME ".repeat(4);
            app.pods_ui.set_description(
                id,
                event["revision"].as_str().unwrap(),
                serde_json::json!({
                    "text": "🐄", "name": title, "utf8_bytes": 4, "utf16_units": 2,
                    "codepoints": [], "metadata_truncated": false
                }),
            );
            let ctx = egui::Context::default();
            let mut layout = None;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, height),
                    )),
                    ..Default::default()
                },
                |ui| {
                    layout = Some(pods_preview_layout(
                        (ui.available_width() - 24.0).max(0.0),
                        (ui.available_height() - 24.0 - 30.0).max(32.0),
                    ));
                    app.shelf_view(ui, &ctx, std::slice::from_ref(&event), true, 9);
                },
            );
            output.textures_delta.clear();
            let layout = layout.expect("preview layout measured");
            let canvas = ctx
                .data(|data| data.get_temp::<egui::Rect>(egui::Id::new("pod-preview-canvas")))
                .expect("actual canvas");
            assert!(
                (canvas.center().x - width / 2.0).abs() <= 2.0,
                "canvas must use the centered content width"
            );
            assert!(layout.canvas.y <= 300.0);
            assert!(layout.metadata_height >= 0.0);
            fn find_text(shape: &egui::Shape, needle: &str) -> Option<egui::Rect> {
                match shape {
                    egui::Shape::Text(text) if text.galley.text().contains(needle) => {
                        Some(text.visual_bounding_rect())
                    }
                    egui::Shape::Vec(shapes) => {
                        shapes.iter().find_map(|shape| find_text(shape, needle))
                    }
                    _ => None,
                }
            }
            let title_rect = output
                .shapes
                .iter()
                .find_map(|shape| find_text(&shape.shape, "UNICODE NAME"))
                .expect("long metadata title should be painted");
            let summary_rect = output
                .shapes
                .iter()
                .find_map(|shape| find_text(&shape.shape, "UTF-8: 4 байт · UTF-16: 2"))
                .expect("UTF summary should be painted");
            let center_x = width / 2.0;
            assert!(
                (title_rect.center().x - center_x).abs() <= 2.0,
                "title should be centered at width {width}: {title_rect:?}"
            );
            assert!(
                (summary_rect.center().x - center_x).abs() <= 2.0,
                "summary should be centered at width {width}: {summary_rect:?}"
            );
            assert!(
                title_rect.top() >= canvas.bottom(),
                "title must follow canvas at width {width}"
            );
            assert!(
                summary_rect.top() >= title_rect.bottom(),
                "summary must follow title at width {width}"
            );
            output.textures_delta.clear();
        }
    }

    #[test]
    fn pods_tiles_are_square_without_text_plaques() {
        let root = tempfile::tempdir().unwrap();
        let mut app = super::super::tests::test_shelf(root.path());
        app.state = serde_json::json!({"tab":"pods","selected":[],"cursor":1,"preview":null,"sort":{"mode":"arrival"}});
        let event = serde_json::json!({"id":1,"kind":"text_fragment","name":"SENTINEL TITLE","text_preview":"🐄","origin":{"source_app":"SENTINEL ORIGIN"},"source":"SENTINEL SOURCE","properties":{"pinned":false},"revision":"r1"});
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(960.0, 680.0),
                )),
                ..Default::default()
            },
            |ui| app.shelf_view(ui, &ctx, std::slice::from_ref(&event), true, 9),
        );
        fn has_sentinel(shape: &egui::Shape) -> bool {
            match shape {
                egui::Shape::Text(t) => t.galley.text().contains("SENTINEL"),
                egui::Shape::Vec(shapes) => shapes.iter().any(has_sentinel),
                _ => false,
            }
        }
        let labelled = output.shapes.iter().any(|s| has_sentinel(&s.shape));
        output.textures_delta.clear();
        let tile = ctx
            .data(|data| data.get_temp::<egui::Rect>(egui::Id::new("test-pod-tile-rect")))
            .expect("Pods tile allocated");
        assert!(!labelled, "tile must not paint title or origin");
        assert_eq!(tile.width(), tile.height());
        assert!(tile.width() <= 96.0);
    }
    #[test]
    fn links_tiles_are_compact_and_hide_raw_url() {
        let root = tempfile::tempdir().unwrap();
        let mut app = super::super::tests::test_shelf(root.path());
        app.state = serde_json::json!({"tab":"links","selected":[],"cursor":1,"preview":null,"sort":{"mode":"arrival"}});
        let event = serde_json::json!({"id":1,"kind":"link_fragment","name":"SENTINEL TITLE","text_preview":"https://example.com/SENTINEL-PATH","origin":{"source_app":"SENTINEL ORIGIN"},"source":"SENTINEL SOURCE","properties":{"pinned":false},"revision":"r1"});
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(960.0, 680.0),
                )),
                ..Default::default()
            },
            |ui| app.shelf_view(ui, &ctx, std::slice::from_ref(&event), true, 9),
        );
        fn has_sentinel(shape: &egui::Shape) -> bool {
            match shape {
                egui::Shape::Text(t) => t.galley.text().contains("SENTINEL"),
                egui::Shape::Vec(shapes) => shapes.iter().any(has_sentinel),
                _ => false,
            }
        }
        assert!(!output.shapes.iter().any(|s| has_sentinel(&s.shape)));
        output.textures_delta.clear();
        let tile = ctx
            .data(|data| data.get_temp::<egui::Rect>(egui::Id::new("test-pod-tile-rect")))
            .expect("compact Links tile allocated");
        assert_eq!(tile.width(), tile.height());
        assert!(tile.width() <= 96.0);
    }
    #[test]
    fn links_stream_shows_name_and_address_in_wide_row() {
        let root = tempfile::tempdir().unwrap();
        let mut app = super::super::tests::test_shelf(root.path());
        app.state = serde_json::json!({"tab":"links","view":"list","selected":[],"cursor":1,"preview":null,"sort":{"mode":"arrival"}});
        let event = serde_json::json!({"id":1,"kind":"link_fragment","text_preview":"https://app.notion.com/p/katran","properties":{"pinned":true,"display_name":"Katran project"},"revision":"r1"});
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(960.0, 680.0),
                )),
                ..Default::default()
            },
            |ui| app.shelf_view(ui, &ctx, std::slice::from_ref(&event), false, 1),
        );
        let painted = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(" ");
        assert!(painted.contains("Katran project"), "{painted}");
        assert!(
            painted.contains("https://app.notion.com/p/katran"),
            "{painted}"
        );
        output.textures_delta.clear();
    }
    #[test]
    fn compact_link_row_fills_width_with_equal_side_margins() {
        let root = tempfile::tempdir().unwrap();
        let mut app = super::super::tests::test_shelf(root.path());
        app.state = serde_json::json!({"tab":"links","selected":[],"cursor":1,"preview":null,"sort":{"mode":"arrival"}});
        let events: Vec<_> = (1..=9).map(|id| serde_json::json!({"id":id,"kind":"link_fragment","text_preview":"https://example.com","properties":{"pinned":false},"revision":"r1"})).collect();
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(960.0, 680.0),
                )),
                ..Default::default()
            },
            |ui| app.shelf_view(ui, &ctx, &events, true, 9),
        );
        output.textures_delta.clear();
        let row = ctx
            .data(|data| data.get_temp::<egui::Rect>(egui::Id::new("test-compact-row")))
            .unwrap();
        let rects = ctx
            .data(|data| data.get_temp::<Vec<egui::Rect>>(egui::Id::new("test-compact-rects")))
            .unwrap();
        assert_eq!(rects.len(), 9);
        let left = rects.first().unwrap().left() - row.left();
        let right = row.right() - rects.last().unwrap().right();
        assert!(
            (left - right).abs() < 3.0,
            "left={left}, right={right}, row={row:?}"
        );
    }

    #[test]
    fn image_cards_keep_geometry_between_full_and_pinned_filters() {
        fn render_cards(events: &[Value]) -> (Vec<egui::Rect>, bool) {
            let root = tempfile::tempdir().unwrap();
            let mut app = super::super::tests::test_shelf(root.path());
            app.state = serde_json::json!({
                "tab":"images",
                "selected":[],
                "cursor":1,
                "preview":null,
                "sort":{"mode":"arrival"}
            });
            let ctx = egui::Context::default();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(960.0, 680.0),
                    )),
                    ..Default::default()
                },
                |ui| app.shelf_view(ui, &ctx, events, true, 4),
            );
            output.textures_delta.clear();
            let rects = ctx
                .data(|data| {
                    data.get_temp::<Vec<egui::Rect>>(egui::Id::new("test-shelf-card-rects"))
                })
                .expect("image cards allocated");
            let overflow = ctx
                .data(|data| data.get_temp::<bool>(egui::Id::new("test-shelf-scroll-overflow")))
                .expect("scroll overflow measured");
            (rects, overflow)
        }

        let all_events: Vec<_> = (1..=24)
            .map(|id| {
                serde_json::json!({
                    "id":id,
                    "kind":"image",
                    "name":format!("synthetic-{id}.png"),
                    "revision":"synthetic-revision",
                    "properties":{"pinned":id == 1 || id == 13},
                    "origin":{}
                })
            })
            .collect();
        let pinned_events: Vec<_> = all_events
            .iter()
            .filter(|event| event["properties"]["pinned"] == true)
            .cloned()
            .collect();

        let (full_rects, full_overflows) = render_cards(&all_events);
        let (pinned_rects, pinned_overflows) = render_cards(&pinned_events);

        assert!(full_overflows, "full list should need scrolling");
        assert!(!pinned_overflows, "small pinned list should fit");
        assert_eq!(pinned_rects.len(), 2);
        assert_eq!(&full_rects[..pinned_rects.len()], pinned_rects.as_slice());
    }

    #[test]
    fn selected_cards_have_independent_outline_even_without_cursor() {
        let ctx = egui::Context::default();
        theme_ui::apply(
            &ctx,
            &katran::theme::ThemePreferences {
                preset: katran::theme::Preset::BlueExperimental,
                accent: Some([220, 30, 30]),
                selection: Some([20, 210, 70]),
                selection_intensity: 0,
                ..Default::default()
            },
        );
        let stroke = card_outline(&ctx, true).unwrap();
        assert_eq!(stroke.width, 2.0);
        assert_eq!(stroke.color, Color32::from_rgb(20, 210, 70));
        assert!(card_outline(&ctx, false).is_none());
    }
    #[test]
    fn pods_preview_loads_full_description_through_dispatcher() {
        let root = tempfile::tempdir().unwrap();
        let mut app = super::super::tests::test_shelf(root.path());
        app.call(Command::SetTabEnabled {
            tab: katran::interaction::ShelfTab::Pods,
            enabled: true,
        });
        let event = app.call(Command::IngestText {
            text: "🐄".into(),
            source: "test".into(),
        });
        let id = event["id"].as_i64().unwrap();
        app.call(Command::SetTab {
            tab: katran::interaction::ShelfTab::Pods,
        });
        app.call(Command::SetVisible { ids: vec![id] });
        app.call(Command::Select {
            id,
            mode: SelectionMode::Replace,
        });
        app.state = app.call(Command::TogglePreview);
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(960.0, 680.0),
                )),
                ..Default::default()
            },
            |ui| app.shelf_view(ui, &ctx, std::slice::from_ref(&event), true, 9),
        );
        output.textures_delta.clear();
        let value = app.pods_ui.description().expect("description requested");
        assert_eq!(value["text"], "🐄");
        assert_eq!(value["codepoints"][0]["codepoint"], "U+1F404");
        assert!(value["name"].as_str().is_some_and(|name| !name.is_empty()));
    }
    #[test]
    fn preview_primary_drag_only_exports_at_fitted_scale() {
        assert_eq!(preview_drag(1.0), PreviewDrag::Export);
        assert_eq!(preview_drag(1.000001), PreviewDrag::Pan);
        assert_eq!(preview_drag(1.01), PreviewDrag::Pan);
        assert_eq!(preview_drag(16.0), PreviewDrag::Pan);
    }

    #[test]
    fn drag_intent_stays_latched_when_zoom_changes() {
        let pan = latched_preview_drag(None, true, 2.0);
        assert_eq!(pan, Some(PreviewDrag::Pan));
        assert_eq!(latched_preview_drag(pan, false, 1.0), pan);
        let export = latched_preview_drag(None, true, 1.0);
        assert_eq!(export, Some(PreviewDrag::Export));
        assert_eq!(latched_preview_drag(export, true, 2.0), pan);
    }

    #[test]
    fn zoomed_preview_without_texture_never_starts_export() {
        // Reproduce dragging before the texture is available, with and without
        // Ctrl and while the dispatcher is temporarily owned by a worker.
        for ctrl in [false, true] {
            for busy in [false, true] {
                let root = tempfile::tempdir().unwrap();
                let mut app = super::super::tests::test_shelf(root.path());
                app.call(Command::SetTab {
                    tab: katran::interaction::ShelfTab::Images,
                });
                app.call(Command::IngestBytes {
                    name: "synthetic.png".into(),
                    bytes: vec![1],
                    source: "test".into(),
                });
                app.refresh();
                app.state = app.call(Command::SetVisible {
                    ids: app
                        .events
                        .iter()
                        .map(|event| event["id"].as_i64().unwrap())
                        .collect(),
                });
                app.state = app.call(Command::TogglePreview);
                let size = Size {
                    width: 200.0,
                    height: 200.0,
                };
                app.state = app.call(Command::ZoomPreview {
                    multiplier: 1.01,
                    anchor: Point { x: 100.0, y: 100.0 },
                    viewport: size,
                    fitted: size,
                });
                assert!(app.state["preview_view"]["factor"].as_f64().unwrap() > 1.0);
                let held_api = if busy { app.api.take() } else { None };
                let ctx = egui::Context::default();
                let modifiers = egui::Modifiers {
                    ctrl,
                    ..Default::default()
                };
                for events in [
                    vec![egui::Event::PointerMoved(egui::pos2(200.0, 200.0))],
                    vec![egui::Event::PointerButton {
                        pos: egui::pos2(200.0, 200.0),
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers,
                    }],
                    vec![egui::Event::PointerMoved(egui::pos2(260.0, 240.0))],
                ] {
                    let visible = app.events.clone();
                    let input = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            Vec2::new(900.0, 680.0),
                        )),
                        events,
                        ..Default::default()
                    };
                    let mut output =
                        ctx.run_ui(input, |ui| app.shelf_view(ui, &ctx, &visible, true, 4));
                    output.textures_delta.clear();
                    assert!(
                        app.job.is_none(),
                        "zoomed drag must not prepare a native export"
                    );
                    assert!(app.native_drag.is_none());
                }
                drop(held_api);
            }
        }
    }

    #[test]
    fn grab_and_middle_drag_route_to_the_domain_pan_api() {
        let root = tempfile::tempdir().unwrap();
        let mut api = Service::open(root.path(), 1024).unwrap();
        let mut call = |command| {
            let result = api.execute(Request {
                api_version: 1,
                request_id: "grab-test".into(),
                command,
            });
            assert_eq!(result["ok"], true, "{result}");
            result["result"].clone()
        };
        let event = call(Command::IngestBytes {
            name: "synthetic.png".into(),
            bytes: vec![1],
            source: "test".into(),
        });
        call(Command::SetVisible {
            ids: vec![event["id"].as_i64().unwrap()],
        });
        call(Command::TogglePreview);
        let viewport = Size {
            width: 200.0,
            height: 200.0,
        };
        let fitted = viewport;
        call(Command::ZoomPreview {
            multiplier: 2.0,
            anchor: Point { x: 100.0, y: 100.0 },
            viewport,
            fitted,
        });
        for (primary, middle, expected) in [(true, false, 30.0), (false, true, 60.0)] {
            let command =
                preview_pan_command(primary, middle, Vec2::new(30.0, -20.0), viewport, fitted)
                    .unwrap();
            let state = call(command);
            assert_eq!(state["preview_view"]["offset"]["x"], expected);
        }
        // Export and idle input produce no pan command (and no native drag is invoked).
        assert!(preview_pan_command(false, false, Vec2::splat(50.0), viewport, fitted).is_none());
        let state =
            call(preview_pan_command(true, false, Vec2::splat(1000.0), viewport, fitted).unwrap());
        assert_eq!(state["preview_view"]["offset"]["x"], 100.0);
        assert_eq!(state["preview_view"]["offset"]["y"], 100.0);
        assert!(!root.path().join("drag-cache").exists());
    }
}

#[cfg(test)]
mod density_geometry_tests {
    use super::{shelf_content_width, shelf_scrollbar_style, stream_row_height};

    #[test]
    fn scrollbar_and_card_have_matching_inner_and_outer_gaps() {
        let gap = super::gallery_card::GAP;
        let scroll = shelf_scrollbar_style(gap);
        let outer_width = 1000.0;
        let card_right = shelf_content_width(outer_width, scroll.floating_allocated_width);
        let scrollbar_left = outer_width - scroll.bar_outer_margin - scroll.bar_width;
        let scrollbar_right = outer_width - scroll.bar_outer_margin;

        assert_eq!(scroll.bar_inner_margin, gap);
        assert_eq!(scroll.bar_outer_margin, 0.0);
        assert_eq!(scrollbar_left - card_right, gap);
        assert_eq!(outer_width - scrollbar_right, 0.0);
    }

    #[test]
    fn stream_rows_fill_viewport_at_each_density() {
        for rows in 1..=7 {
            let height = stream_row_height(600.0, rows, 8.0);
            assert!((height * f32::from(rows) + 8.0 * f32::from(rows - 1) - 600.0).abs() < 0.01);
        }
        assert_eq!(stream_row_height(300.0, 12, 8.0), 72.0);
    }
}
