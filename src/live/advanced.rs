use super::*;
use crate::player::Player;

#[derive(Default)]
pub(super) struct Controls {
    pub(super) pip: bool,
    pub(super) controls: bool,
    search: String,
    results: Vec<usize>,
}
fn source_search(channels: &[Channel], query: &str) -> Vec<usize> {
    let query = query.to_lowercase();
    let terms: Vec<_> = query.split_whitespace().collect();
    if terms.is_empty() {
        return vec![];
    }
    channels
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            let text = format!("{} {} {}", c.name, c.group, c.now).to_lowercase();
            terms.iter().all(|word| text.contains(word)).then_some(i)
        })
        .collect()
}
fn paint(ui: &Ui, rect: Rect, t: Option<&TextureHandle>) {
    ui.painter().rect_filled(rect, 8, Color32::BLACK);
    if let Some(t) = t {
        let s = t.size_vec2();
        let r = Rect::from_center_size(
            rect.center(),
            s * (rect.width() / s.x).min(rect.height() / s.y),
        );
        ui.painter().image(
            t.id(),
            r,
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
    }
}
fn tracks(ui: &mut Ui, p: &Player, kind: &str, key: &str, title: &str) {
    let selected = p.property(key).unwrap_or_default();
    let mut options = vec![];
    let count = p.number("track-list/count").unwrap_or(0.) as usize;
    for i in 0..count.min(128) {
        let get = |suffix: &str| {
            p.property(&format!("track-list/{i}/{suffix}"))
                .unwrap_or_default()
        };
        if get("type") != kind {
            continue;
        }
        let id = get("id");
        let lang = get("lang");
        let language = match lang.as_str() {
            "eng" | "en" => "English",
            "fra" | "fre" | "fr" => "French",
            "spa" | "es" => "Spanish",
            "deu" | "ger" | "de" => "German",
            "ita" | "it" => "Italian",
            "por" | "pt" => "Portuguese",
            "ara" | "ar" => "Arabic",
            "fas" | "per" | "fa" => "Persian",
            "und" => "",
            _ => &lang,
        };
        let name = get("title");
        let label = if language.is_empty() && name.is_empty() {
            format!("Track {id}")
        } else if language.is_empty() {
            name
        } else if name.is_empty() || name.eq_ignore_ascii_case(language) {
            language.to_owned()
        } else {
            format!("{language} · {name}")
        };
        options.push((id, label));
    }
    let label = options
        .iter()
        .find(|(id, _)| id == &selected)
        .map(|(_, s)| s.as_str())
        .unwrap_or(if options.is_empty() {
            "Unavailable"
        } else {
            "Off"
        });
    ui.strong(title);
    ui.add_enabled_ui(!options.is_empty(), |ui| {
        ComboBox::from_id_salt(key)
            .width(ui.available_width().max(60.))
            .truncate()
            .selected_text(label)
            .show_ui(ui, |ui| {
                if ui.selectable_label(selected == "no", "Off").clicked() {
                    p.send(&["set", key, "no"]);
                }
                for (id, name) in options.iter().cloned() {
                    if ui.selectable_label(selected == id, name).clicked() {
                        p.send(&["set", key, &id]);
                    }
                }
            });
    });
}
impl App {
    pub(crate) fn refresh_source_search(&mut self) {
        self.live.tools.results = source_search(&self.channels, &self.live.tools.search);
    }
    pub(super) fn toggle_pip(&mut self, ctx: &Context) {
        if self.live.fullscreen {
            self.live.fullscreen = false;
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
        }
        self.live.tools.pip = !self.live.tools.pip;
    }
    pub(super) fn shortcuts(&mut self, ctx: &Context) {
        if self.playing.is_empty()
            || self.key_editor.is_some()
            || self.show_channels
            || self.show_table
            || self.profile.is_some()
            || self.live.tools.controls
            || ctx.wants_keyboard_input()
        {
            return;
        }
        let bindings = self.shortcuts_map.map(|n| settings::KEYS[n]);
        let key = |k| ctx.input(|i| i.modifiers.is_none() && i.key_pressed(k));
        if key(bindings[3]) {
            self.toggle_pip(ctx)
        }
        if key(bindings[1]) {
            if let Some(p) = self.player.as_ref() {
                p.send(&["cycle", "mute"]);
            }
        }
        if self.live.tools.pip {
            return;
        }
        if key(bindings[2]) {
            self.live.fullscreen = !self.live.fullscreen;
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.live.fullscreen));
        }
        if let Some(p) = self.player.as_ref() {
            if key(Key::ArrowUp) || key(Key::ArrowDown) {
                let step = if key(Key::ArrowUp) { 5. } else { -5. };
                let vol = (p.number("volume").unwrap_or(100.) + step)
                    .round()
                    .clamp(0., 100.) as u8;
                p.send(&["set", "volume", &vol.to_string()]);
                p.send(&["set", "mute", "no"]);
                self.live.volume_hint = Some((ctx.input(|i| i.time), vol));
            }
            if key(bindings[0]) {
                p.send(&["cycle", "pause"]);
            }
            if key(Key::ArrowLeft) || key(Key::ArrowRight) {
                if let Some(now) = p.seconds() {
                    let step = self.playback.skip_secs as f64;
                    p.seek(now + if key(Key::ArrowLeft) { -step } else { step });
                }
            }
            if key(bindings[4]) {
                go_live(p)
            }
        }
    }
    pub(crate) fn advanced(&mut self, ctx: &Context) {
        if self.playing.is_empty() {
            return;
        }
        if self.live.tools.pip {
            let mut close = false;
            ctx.show_viewport_immediate(
                ViewportId::from_hash_of("sports-pip"),
                ViewportBuilder::default()
                    .with_icon(style::shared_icon(self.mark))
                    .with_title("SportsHub · Picture in picture")
                    .with_decorations(false)
                    .with_resizable(true)
                    .with_inner_size([480., 270.])
                    .with_min_inner_size([240., 135.])
                    .with_always_on_top(),
                |sub, _| {
                    #[cfg(debug_assertions)]
                    if std::env::args().any(|a| a == "--pip-test")
                        && self.start.elapsed().as_secs() >= 3
                    {
                        let _ = fs::write(
                            "pip-check.txt",
                            format!(
                                "native={} size={:?} texture={:?}",
                                sub.viewport_id() != ViewportId::ROOT,
                                sub.screen_rect().size(),
                                self.live.texture.as_ref().map(|t| t.size())
                            ),
                        );
                    }
                    close =
                        sub.input(|i| i.viewport().close_requested() || i.key_pressed(Key::Escape));
                    style::video_resize(sub);
                    CentralPanel::default()
                        .frame(Frame::NONE.fill(Color32::BLACK))
                        .show(sub, |ui| {
                            let r = ui.max_rect();
                            paint(ui, r, self.live.texture.as_ref());
                            let drag = ui.interact(
                                r.shrink(6.),
                                Id::new("pip-drag"),
                                Sense::click_and_drag(),
                            );
                            if drag.drag_started_by(PointerButton::Primary) {
                                sub.send_viewport_cmd(ViewportCommand::StartDrag);
                            }
                            if drag.double_clicked() {
                                close = true;
                            }
                            let fade = sub.animate_bool_with_time(
                                Id::new("pip-dock"),
                                sub.pointer_hover_pos().is_some(),
                                0.16,
                            );
                            if fade > 0. {
                                ui.multiply_opacity(fade);
                                let dock = Rect::from_center_size(
                                    r.center_bottom() - vec2(0., 24. + 6. * fade),
                                    vec2(155., 40.),
                                );
                                ui.painter()
                                    .rect_filled(dock, 20, Color32::from_black_alpha(202));
                                ui.painter().rect_stroke(
                                    dock,
                                    20,
                                    Stroke::new(1_f32, Color32::from_white_alpha(46)),
                                    StrokeKind::Inside,
                                );
                                for (i, (glyph, tip)) in [
                                    (if self.paused { 0xe768 } else { 0xe769 }, "Play / pause"),
                                    (0xe8a7, "Return to player"),
                                    (0xe711, "Close picture in picture"),
                                ]
                                .into_iter()
                                .enumerate()
                                {
                                    let center = dock.center() + vec2((i as f32 - 1.) * 49., 0.);
                                    let hit = ui.interact(
                                        Rect::from_center_size(center, Vec2::splat(34.)),
                                        Id::new(("pip-button", i)),
                                        Sense::click(),
                                    );
                                    if hit.hovered() {
                                        ui.painter().circle_filled(
                                            center,
                                            16.,
                                            Color32::from_white_alpha(35),
                                        );
                                    }
                                    ui.painter().text(
                                        center,
                                        Align2::CENTER_CENTER,
                                        char::from_u32(glyph).unwrap(),
                                        FontId::new(15., FontFamily::Name("Icons".into())),
                                        Color32::WHITE,
                                    );
                                    if hit
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .on_hover_text(tip)
                                        .clicked()
                                    {
                                        match i {
                                            0 => {
                                                if let Some(p) = &self.player {
                                                    p.send(&["cycle", "pause"]);
                                                }
                                            }
                                            1 => {
                                                close = true;
                                                ctx.send_viewport_cmd_to(
                                                    ViewportId::ROOT,
                                                    ViewportCommand::Focus,
                                                );
                                            }
                                            _ => {
                                                self.stop_video();
                                            }
                                        }
                                    }
                                }
                            }
                        });
                },
            );
            if close {
                self.live.tools.pip = false;
            }
        }
        if self.live.tools.controls {
            let screen = ctx.screen_rect();
            let w = (screen.width() - 68.).min(394.);
            let accent = self.accent();
            let id = Id::new("playback-controls");
            let modal = Modal::new(id)
                .area(Modal::default_area(id).anchor(Align2::RIGHT_CENTER, vec2(-16., 0.)))
                .backdrop_color(Color32::from_black_alpha(54))
                .frame(
                    Frame::NONE
                        .fill(Color32::from_rgba_unmultiplied(13, 16, 23, 236))
                        .corner_radius(20)
                        .stroke(Stroke::new(1_f32, Color32::from_white_alpha(40)))
                        .inner_margin(16),
                )
                .show(ctx, |ui| {
                    ui.set_width(w);
                    style::form_spacing(ui);
                    style::glass_controls(ui);
                    ui.horizontal(|ui| {
                        ui.heading("Streams");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .button(RichText::new("×").size(18.))
                                .on_hover_text("Close · Esc")
                                .clicked()
                            {
                                self.live.tools.controls = false;
                            }
                        });
                    });
                    let tools = &mut self.live.tools;
                    let changed = ui
                        .horizontal(|ui| {
                            let clear = !tools.search.is_empty();
                            let width = ui.available_width() - if clear { 62. } else { 0. };
                            let field = ui.add_sized(
                                [width, 34.],
                                TextEdit::singleline(&mut tools.search)
                                    .hint_text("Search channels and programs")
                                    .margin(style::FIELD_MARGIN),
                            );
                            if clear && ui.button("Clear").clicked() {
                                tools.search.clear();
                                true
                            } else {
                                field.changed()
                            }
                        })
                        .inner;
                    if changed {
                        tools.results = source_search(&self.channels, &tools.search);
                    }
                    let search = !tools.search.trim().is_empty();
                    let count = if search {
                        tools.results.len()
                    } else {
                        self.live.queue.len()
                    };
                    ui.horizontal(|ui| {
                        ui.weak(if search {
                            "Search results"
                        } else {
                            "Match sources"
                        });
                        ui.colored_label(accent, count.to_string());
                    });
                    let mut chosen = None;
                    let mut switch = None;
                    let height = (screen.height() - 252.).clamp(48., 310.);
                    let minimum = if search { height.min(200.) } else { 44. };
                    let mut list = ScrollArea::vertical()
                        .id_salt(("streams", search))
                        .max_height(height)
                        .min_scrolled_height(minimum)
                        .auto_shrink([false, true]);
                    if changed {
                        list = list.vertical_scroll_offset(0.);
                    }
                    if count == 0 {
                        ui.allocate_ui(vec2(w, minimum), |ui| {
                            ui.weak("No matches. Try a different channel name.");
                        });
                    } else {
                        list.show_rows(ui, 44., count, |ui, range| {
                            ui.set_min_height(minimum);
                            for n in range {
                                let c = if search {
                                    self.channels.get(tools.results[n])
                                } else {
                                    self.live.queue.get(n)
                                };
                                let Some(c) = c else { continue };
                                let active = if search {
                                    self.live
                                        .queue
                                        .get(self.live.index)
                                        .is_some_and(|a| a.url == c.url)
                                } else {
                                    n == self.live.index
                                };
                                if source_row(ui, c, active, accent, search)
                                    && (!active || self.live.exhausted)
                                {
                                    if search {
                                        chosen = Some(tools.results[n]);
                                    } else {
                                        switch = Some(n);
                                    }
                                }
                            }
                        });
                    }
                    if let Some(index) = switch {
                        self.live.index = index;
                        self.live.retries = 0;
                        self.live.tools.controls = false;
                        self.tune();
                    }
                    if let Some(i) = chosen {
                        let c = self.channels[i].clone();
                        if let Some(index) = self.live.queue.iter().position(|a| a.url == c.url) {
                            self.live.index = index;
                        } else {
                            self.live.fixture = None;
                            self.live.teams = None;
                            self.live.queue.insert(0, c);
                            self.live.index = 0;
                        }
                        self.live.retries = 0;
                        self.live.tools.search.clear();
                        self.live.tools.results.clear();
                        self.live.tools.controls = false;
                        self.tune();
                    }
                    if let Some(p) = &self.player {
                        ui.separator();
                        ui.columns(2, |cols| {
                            tracks(&mut cols[0], p, "audio", "aid", "Audio");
                            tracks(&mut cols[1], p, "sub", "sid", "Subtitles");
                        });
                    }
                });
            if modal.should_close() {
                self.live.tools.controls = false;
            }
        }
    }
    #[cfg(debug_assertions)]
    pub(crate) fn demo_controls(&mut self) {
        if std::env::args().any(|a| a == "--search-test") {
            self.live.tools.search = "blue".into();
            self.refresh_source_search();
        }
        self.live.tools.controls = true;
    }
    #[cfg(debug_assertions)]
    pub(crate) fn demo_pip(&mut self, ctx: &Context) {
        self.toggle_pip(ctx)
    }
}
fn go_live(p: &Player) {
    if let Some((_, end)) = p.range() {
        p.seek(end);
        p.send(&["set", "pause", "no"]);
    }
}
#[test]
fn searches_entire_playlist() {
    let mut channels = vec![Channel::default(); 20];
    channels[17].name = "Sky Sports".into();
    channels[17].group = "UK".into();
    channels[17].now = "Arsenal".into();
    assert_eq!(source_search(&channels, "arsenal UK sky"), vec![17]);
    assert!(source_search(&channels, "  ").is_empty());
    assert!(source_search(&channels, "missing").is_empty());
}

fn source_row(ui: &mut Ui, c: &Channel, active: bool, accent: Color32, search: bool) -> bool {
    let (r, hit) = ui.allocate_exact_size(vec2(ui.available_width() - 10., 44.), Sense::click());
    hit.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, active, &c.name));
    let t = ui
        .ctx()
        .animate_bool_with_time(hit.id, hit.hovered(), style::motion(ui, 0.14));
    let p = ui.painter_at(r);
    p.rect_filled(
        r,
        11,
        if active {
            accent.gamma_multiply(0.17)
        } else {
            Color32::from_white_alpha((5. + 15. * t) as u8)
        },
    );
    let center = r.left_center() + vec2(21., 0.);
    if active {
        for (x, h) in [(-5., 4.), (0., 8.), (5., 5.)] {
            p.rect_filled(
                Rect::from_center_size(center + vec2(x, 0.), vec2(2.8, h * 2.)),
                2,
                accent,
            );
        }
    } else {
        p.add(Shape::convex_polygon(
            vec![
                center + vec2(-4., -6.),
                center + vec2(6., 0.),
                center + vec2(-4., 6.),
            ],
            Color32::from_white_alpha(180),
            Stroke::NONE,
        ));
    }
    let quality = variant(&c.name).1;
    let tag = if active {
        "Selected"
    } else if quality == "Auto" {
        ""
    } else {
        quality
    };
    let mut name = c.name.trim();
    if !tag.is_empty() {
        let chip = Rect::from_center_size(
            r.right_center() - vec2(if active { 44. } else { 32. }, 0.),
            vec2(if active { 68. } else { 44. }, 23.),
        );
        p.rect_filled(
            chip,
            7,
            if active {
                accent.gamma_multiply(0.13)
            } else {
                Color32::from_black_alpha(70)
            },
        );
        p.text(
            chip.center(),
            Align2::CENTER_CENTER,
            tag,
            FontId::proportional(12.),
            if active { accent } else { Color32::WHITE },
        );
        if !active {
            if let Some((title, last)) = name.rsplit_once(' ') {
                if last.eq_ignore_ascii_case(tag) && !title.trim().is_empty() {
                    name = title;
                }
            }
        }
    }
    let detail = search && !c.now.is_empty();
    let width = r.width()
        - if tag.is_empty() {
            48.
        } else if active {
            128.
        } else {
            102.
        };
    let line = |text: &str, y: f32, size: f32, color: Color32| {
        let mut job = eframe::egui::text::LayoutJob::simple_singleline(
            text.to_owned(),
            FontId::proportional(size),
            color,
        );
        job.wrap = eframe::egui::text::TextWrapping::truncate_at_width(width);
        let g = ui.fonts(|f| f.layout_job(job));
        p.galley(r.left_center() + vec2(40., y - g.size().y / 2.), g, color);
    };
    line(name, if detail { -8. } else { 0. }, 14., Color32::WHITE);
    if detail {
        line(&c.now, 9., 12., Color32::LIGHT_GRAY);
    }
    hit.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(&c.name)
        .clicked()
}
