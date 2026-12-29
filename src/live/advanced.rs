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
            let w = (ctx.screen_rect().width() - 72.).min(456.);
            let modal = Modal::new(Id::new("playback-controls"))
                .backdrop_color(Color32::from_black_alpha(85))
                .frame(
                    Frame::NONE
                        .fill(self.paper())
                        .corner_radius(16)
                        .stroke(Stroke::new(1_f32, Color32::from_white_alpha(32)))
                        .inner_margin(18),
                )
                .show(ctx, |ui| {
                    ui.set_width(w);
                    style::form_spacing(ui);
                    ui.horizontal(|ui| {
                        ui.heading("Playback");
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
                    ui.separator();
                    ScrollArea::vertical()
                        .id_salt("playback-options")
                        .min_scrolled_height((ctx.screen_rect().height() - 136.).clamp(100., 340.))
                        .max_height((ctx.screen_rect().height() - 136.).clamp(100., 520.))
                        .scroll_bar_visibility(
                            eframe::egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
                        )
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.set_width(w - 12.);
                            let mut choice = self.live.index;
                            ui.strong("Stream source");
                            ComboBox::from_id_salt("stream-menu")
                                .width(ui.available_width())
                                .truncate()
                                .selected_text(&self.playing)
                                .height(176.)
                                .show_ui(ui, |ui| {
                                    ui.set_max_width(w - 36.);
                                    ui.style_mut().wrap_mode = Some(TextWrapMode::Wrap);
                                    for (i, c) in self.live.queue.iter().enumerate() {
                                        ui.selectable_value(&mut choice, i, &c.name);
                                    }
                                })
                                .response
                                .on_hover_text(&self.playing);
                            if choice != self.live.index {
                                self.live.index = choice;
                                self.live.retries = 0;
                                self.tune();
                            }
                            let tools = &mut self.live.tools;
                            let field = ui.add(
                                TextEdit::singleline(&mut tools.search)
                                    .hint_text("Search all channels and programs")
                                    .desired_width(f32::INFINITY)
                                    .margin(style::FIELD_MARGIN),
                            );
                            if field.changed() {
                                tools.results = source_search(&self.channels, &tools.search);
                            }
                            let mut chosen = None;
                            if !tools.search.trim().is_empty() {
                                if tools.results.is_empty() {
                                    ui.weak("No matching channels");
                                } else {
                                    let mut list = ScrollArea::vertical()
                                        .id_salt("manual-sources")
                                        .max_height(160.);
                                    if field.changed() {
                                        list = list.vertical_scroll_offset(0.);
                                    }
                                    list.show_rows(
                                        ui,
                                        ui.spacing().interact_size.y,
                                        tools.results.len(),
                                        |ui, range| {
                                            for n in range {
                                                let idx = tools.results[n];
                                                if let Some(c) = self.channels.get(idx) {
                                                    let label = if c.now.is_empty() {
                                                        c.name.clone()
                                                    } else {
                                                        format!("{}  ·  {}", c.name, c.now)
                                                    };
                                                    if ui
                                                        .add_sized(
                                                            [
                                                                ui.available_width(),
                                                                ui.spacing().interact_size.y,
                                                            ],
                                                            Button::new(&label).truncate(),
                                                        )
                                                        .on_hover_text(&label)
                                                        .clicked()
                                                    {
                                                        chosen = Some(idx);
                                                    }
                                                }
                                            }
                                        },
                                    );
                                }
                            }
                            if let Some(i) = chosen {
                                let c = self.channels[i].clone();
                                if let Some(index) =
                                    self.live.queue.iter().position(|a| a.url == c.url)
                                {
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
                                ui.add_space(4.);
                                ui.columns(2, |cols| {
                                    tracks(&mut cols[0], p, "audio", "aid", "Audio");
                                    tracks(&mut cols[1], p, "sub", "sid", "Subtitles");
                                });
                            }
                        });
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
