use super::*;
use crate::player::Player;

pub(super) struct Tile {
    channel: Channel,
    player: Player,
    texture: Option<TextureHandle>,
    started: Instant,
}
#[derive(Default)]
pub(super) struct Controls {
    pub(super) extra: Vec<Tile>,
    pub(super) audio: usize,
    pub(super) pip: bool,
    pub(super) controls: bool,
    search: String,
    pub(super) picker: bool,

    error: String,
}
fn tiles(rect: Rect, n: usize) -> Vec<Rect> {
    let cols = 2.;
    let rows = if n > 2 { 2. } else { 1. };
    let size = vec2(rect.width() / cols, rect.height() / rows);
    (0..n)
        .map(|i| {
            Rect::from_min_size(
                rect.min + vec2((i % 2) as f32 * size.x, (i / 2) as f32 * size.y),
                size,
            )
            .shrink(4.)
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
    pub(super) fn active_player(&self) -> Option<&Player> {
        let i = self.live.tools.audio;
        if i == 0 {
            self.player.as_ref()
        } else {
            self.live.tools.extra.get(i - 1).map(|t| &t.player)
        }
    }
    fn listen(&mut self, i: usize) {
        if let Some(p) = self.active_player() {
            p.send(&["set", "mute", "yes"]);
        }
        self.live.tools.audio = i;
        if let Some(p) = self.active_player() {
            p.send(&["set", "mute", "no"]);
        }
    }
    pub(super) fn toggle_pip(&mut self, ctx: &Context) {
        if self.live.fullscreen {
            self.live.fullscreen = false;
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
        }
        self.live.tools.pip = !self.live.tools.pip;
        self.live.collapsed = self.live.tools.pip;
        if self.live.tools.pip && self.live.tools.audio != 0 {
            self.listen(0);
        }
    }
    pub(super) fn shortcuts(&mut self, ctx: &Context) {
        if self.playing.is_empty()
            || self.show_channels
            || self.show_table
            || self.profile.is_some()
            || self.live.tools.controls
            || self.live.tools.picker
            || ctx.wants_keyboard_input()
        {
            return;
        }
        let key = |k| ctx.input(|i| i.modifiers.is_none() && i.key_pressed(k));
        if key(Key::P) {
            self.toggle_pip(ctx)
        }
        if key(Key::M) {
            if let Some(p) = self.active_player() {
                p.send(&["cycle", "mute"]);
            }
        }
        if self.live.collapsed {
            return;
        }
        if key(Key::F) {
            self.live.fullscreen = !self.live.fullscreen;
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.live.fullscreen));
        }
        if let Some(p) = self.player.as_ref() {
            if key(Key::Space) {
                p.send(&["cycle", "pause"]);
            }
            if key(Key::ArrowLeft) || key(Key::ArrowRight) {
                if let Some(now) = p.seconds() {
                    p.seek(now + if key(Key::ArrowLeft) { -10. } else { 10. });
                }
            }
            if key(Key::L) {
                go_live(p)
            }
        }
    }
    pub(super) fn update_tiles(&mut self, ctx: &Context) {
        for tile in &mut self.live.tools.extra {
            if let Some(frame) = tile.player.frame(640, 360) {
                if let Some(tex) = &mut tile.texture {
                    tex.set(frame, TextureOptions::LINEAR)
                } else {
                    tile.texture = Some(ctx.load_texture("tile", frame, TextureOptions::LINEAR))
                }
            }
        }
    }
    fn add_tile(&mut self, c: Channel) {
        let tools = &mut self.live.tools;
        if tools.extra.len() >= 3
            || self.live.queue[self.live.index].url == c.url
            || tools.extra.iter().any(|t| t.channel.url == c.url)
        {
            tools.error = "Already open or grid full".into();
            return;
        }
        if let Some(p) = Player::new() {
            p.send(&["set", "mute", "yes"]);
            if p.send(&["loadfile", &c.url, "replace"]) {
                tools.extra.push(Tile {
                    channel: c,
                    player: p,
                    texture: None,
                    started: Instant::now(),
                });
                tools.picker = false;
                tools.error.clear();
                tools.controls = false;
                tools.pip = false;
                self.live.collapsed = false;
                return;
            }
        }
        tools.error = "Could not start this channel".into();
    }
    pub(super) fn grid_video(&mut self, ui: &mut Ui) {
        let mut sound = None;
        let mut remove = None;
        for (i, r) in tiles(
            ui.available_rect_before_wrap(),
            self.live.tools.extra.len() + 1,
        )
        .into_iter()
        .enumerate()
        {
            let (tex, label, unavailable) = if i == 0 {
                (
                    self.live.texture.as_ref(),
                    &self.playing,
                    self.live.exhausted,
                )
            } else {
                let t = &self.live.tools.extra[i - 1];
                (
                    t.texture.as_ref(),
                    &t.channel.name,
                    t.started.elapsed().as_secs() > 2 && t.player.flag("idle-active") == Some(true),
                )
            };
            paint(ui, r, tex);
            if unavailable {
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    "Stream unavailable",
                    FontId::proportional(17.),
                    Color32::LIGHT_RED,
                );
            }
            if self.live.tools.audio == i {
                ui.painter()
                    .rect_stroke(r, 8, Stroke::new(2_f32, M), StrokeKind::Inside);
            }
            let mut bar = ui.new_child(UiBuilder::new().id_salt(i).max_rect(r.shrink(8.)));
            bar.painter().rect_filled(
                Rect::from_min_size(
                    bar.max_rect().min - vec2(2., 2.),
                    vec2(bar.max_rect().width() + 4., 38.),
                ),
                14,
                Color32::from_black_alpha(175),
            );
            bar.horizontal(|ui| {
                if ui
                    .selectable_label(self.live.tools.audio == i, "Audio")
                    .clicked()
                {
                    sound = Some(i)
                }
                if i > 0 && ui.button("Remove").clicked() {
                    remove = Some(i)
                }
                ui.add(Label::new(RichText::new(label).background_color(BG)).truncate());
            });
        }
        if let Some(i) = sound {
            self.listen(i)
        }
        if let Some(i) = remove {
            if self.live.tools.audio == i {
                self.listen(0)
            } else if self.live.tools.audio > i {
                self.live.tools.audio -= 1
            }
            self.live.tools.extra.remove(i - 1);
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
                    .with_icon(style::shared_icon())
                    .with_title("SportsHub · Picture in picture")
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
                    CentralPanel::default().frame(Frame::NONE).show(sub, |ui| {
                        paint(ui, ui.max_rect(), self.live.texture.as_ref());
                        if ui.input(|i| {
                            i.pointer.any_click()
                                && i.pointer.button_double_clicked(PointerButton::Primary)
                        }) {
                            close = true
                        }
                    });
                },
            );
            if close {
                self.live.tools.pip = false;
                self.live.collapsed = false;
            }
        }
        if self.live.tools.controls {
            let w = (ctx.screen_rect().width() - 72.).min(456.);
            let modal = Modal::new(Id::new("playback-controls"))
                .backdrop_color(Color32::from_black_alpha(85))
                .frame(
                    Frame::NONE
                        .fill(style::rgb(0x17191e))
                        .corner_radius(16)
                        .stroke(Stroke::new(1_f32, Color32::from_white_alpha(32)))
                        .inner_margin(18),
                )
                .show(ctx, |ui| {
                    ui.set_width(w);
                    ui.spacing_mut().item_spacing = vec2(12., 8.);
                    ui.spacing_mut().button_padding = vec2(11., 7.);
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
                        .min_scrolled_height((ctx.screen_rect().height() - 136.).clamp(100., 416.))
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
                            if let Some(p) = &self.player {
                                ui.add_space(4.);
                                ui.columns(2, |cols| {
                                    tracks(&mut cols[0], p, "audio", "aid", "Audio");
                                    tracks(&mut cols[1], p, "sub", "sid", "Subtitles");
                                });
                                ui.add_space(5.);
                                ui.separator();
                                let mut hw = p.property("hwdec").as_deref() != Some("no");
                                ui.horizontal_wrapped(|ui| {
                                    if ui.checkbox(&mut hw, "Hardware decoding").changed() {
                                        p.send(&[
                                            "set",
                                            "hwdec",
                                            if hw { "auto-copy" } else { "no" },
                                        ]);
                                    }
                                    let mode = p
                                        .property("hwdec-current")
                                        .filter(|v| v != "no")
                                        .unwrap_or_else(|| "Software".into());
                                    ui.weak(mode);
                                });
                                if let (Some((start, end)), Some(now)) = (p.range(), p.seconds()) {
                                    ui.separator();
                                    ui.horizontal_wrapped(|ui| {
                                        ui.strong("Live buffer");
                                        ui.weak(format!("{:.0}s behind live", (end - now).max(0.)));
                                    });
                                    ui.horizontal_wrapped(|ui| {
                                        if ui.button("−10 s").clicked() {
                                            p.seek((now - 10.).max(start));
                                        }
                                        if ui.button("+10 s").clicked() {
                                            p.seek((now + 10.).min(end));
                                        }
                                        if ui.button("Go live").clicked() {
                                            go_live(p);
                                        }
                                    });
                                }
                                ui.separator();
                                ui.horizontal(|ui| {
                                    ui.strong("Multiview");
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui
                                            .add_enabled(
                                                self.live.tools.extra.len() < 3,
                                                Button::new(
                                                    RichText::new("+ Add stream")
                                                        .color(self.base()),
                                                )
                                                .fill(self.accent()),
                                            )
                                            .clicked()
                                        {
                                            self.live.tools.controls = false;
                                            self.live.tools.picker = true;
                                            self.live.tools.search.clear();
                                        }
                                    });
                                });
                                ui.collapsing("Keyboard shortcuts", |ui| {
                                    for (key, action) in [
                                        ("Space", "Play / pause"),
                                        ("M", "Mute"),
                                        ("F", "Fullscreen"),
                                        ("P", "Picture in picture"),
                                        ("←   →", "Seek"),
                                        ("L", "Go live"),
                                    ] {
                                        ui.horizontal(|ui| {
                                            ui.add_sized(
                                                [68., 22.],
                                                Label::new(RichText::new(key).color(self.accent())),
                                            );
                                            ui.label(action);
                                        });
                                    }
                                });
                            }
                        });
                });
            if modal.should_close() {
                self.live.tools.controls = false;
            }
        }
        if self.live.tools.picker {
            let mut choice = None;
            let modal = Modal::new(Id::new("add-channel")).show(ctx, |ui| {
                ui.set_width((ctx.screen_rect().width() - 80.).min(510.));
                ui.heading("Add a channel");
                ui.label("Each additional channel uses a separate provider connection.");
                ui.text_edit_singleline(&mut self.live.tools.search);
                ui.colored_label(Color32::LIGHT_RED, &self.live.tools.error);
                let q = self.live.tools.search.to_lowercase();
                let rows: Vec<_> = self
                    .channels
                    .iter()
                    .filter(|c| c.name.to_lowercase().contains(&q))
                    .collect();
                ScrollArea::vertical()
                    .max_height(ctx.screen_rect().height() * 0.48)
                    .show_rows(ui, 32., rows.len(), |ui, range| {
                        for i in range {
                            if ui
                                .add_sized(
                                    [ui.available_width(), 32.],
                                    Button::new(&rows[i].name).truncate(),
                                )
                                .clicked()
                            {
                                choice = Some(rows[i].clone())
                            }
                        }
                    });
                if ui.button("Cancel").clicked() {
                    self.live.tools.picker = false;
                }
            });
            if modal.should_close() {
                self.live.tools.picker = false;
            }
            if let Some(c) = choice {
                self.add_tile(c);
            }
        }
    }
    #[cfg(debug_assertions)]
    pub(crate) fn demo_controls(&mut self) {
        self.live.tools.controls = true;
    }
    #[cfg(debug_assertions)]
    pub(crate) fn demo_pip(&mut self, ctx: &Context) {
        self.toggle_pip(ctx)
    }
    #[cfg(debug_assertions)]
    pub(crate) fn demo_tile(&mut self, c: Channel) {
        self.add_tile(c);
        self.live.tools.controls = true;
    }
}
fn go_live(p: &Player) {
    if let Some((_, end)) = p.range() {
        p.seek(end);
        p.send(&["set", "pause", "no"]);
    }
}
#[test]
fn grid_bounds() {
    let area = Rect::from_min_size(Pos2::ZERO, vec2(800., 450.));
    for n in 2..=4 {
        let boxes = tiles(area, n);
        for (i, r) in boxes.iter().enumerate() {
            assert!(area.contains_rect(*r));
            assert!(!boxes[..i].iter().any(|b| b.intersects(*r)))
        }
    }
}
