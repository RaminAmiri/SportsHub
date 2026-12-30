use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Section {
    General,
    Sports,
    Playback,
    Iptv,
    Appearance,
    About,
}
const SECTIONS: [(Section, &str, u32); 6] = [
    (Section::General, "General", 0xe713),
    (Section::Sports, "Sports & leagues", 0xe8fd),
    (Section::Playback, "Playback", 0xe768),
    (Section::Iptv, "IPTV & guide", 0xe7f4),
    (Section::Appearance, "Appearance", 0xe790),
    (Section::About, "About", 0xe946),
];

const RELEASES:&[(&str,&str)]=&[
    ("0.67.0","Choose a sport and search for your club across competitions in the new translucent team editor."),
    ("0.66.0","Follow clubs in My Teams and see one featured match per team. The completed launch logo now holds for a second."),
    ("0.65.0","Your chosen logo unfolds from S to H at launch. Click or press Esc to skip. Reduced motion keeps the logo still."),
    ("0.64.0","Appearance uses translucent panels. Open Streams in the player to switch sources, search channels or change audio and subtitles."),
    ("0.63.0","Solar Flare is now the default logo. Settings panels and switches pick up your ambient colours."),
    ("0.62.0","Choose your SportsHub logo from ten styles in Appearance."),
    ("0.61.0","Choose recovery, stream quality and language preferences. See playback statistics and adjust video framing."),
    ("0.60.0","View release notes, check for updates and copy diagnostic information without sharing account details."),
    ("0.59.0","Remap keyboard shortcuts and customize the live buffer."),
    ("0.58.0","Preview themes and personalize motion, card size and colours."),
    ("0.57.0","Grouped desktop, match and storage preferences."),
    ("0.56.0","Animated competition ordering and switches."),
];
#[test]
fn current_release_first() {
    assert_eq!(RELEASES[0].0, env!("CARGO_PKG_VERSION"));
}
const HIDE: [(u64, &str); 5] = [
    (1500, "1.5 seconds"),
    (2800, "2.8 seconds"),
    (5000, "5 seconds"),
    (8000, "8 seconds"),
    (0, "Always visible"),
];
const SKIP: [(u64, &str); 4] = [
    (5, "5 seconds"),
    (10, "10 seconds"),
    (15, "15 seconds"),
    (30, "30 seconds"),
];
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Playback {
    pub wheel: bool,
    pub double_full: bool,
    pub remember: bool,
    pub volume: u8,
    pub hud_ms: u64,
    pub skip_secs: u64,
}
impl Playback {
    pub fn load(v: &Value) -> Self {
        let option = |key: &str, items: &[(u64, &str)]| {
            items
                .iter()
                .find(|row| Some(row.0) == v[key].as_u64())
                .unwrap_or(&items[1])
                .0
        };
        Self {
            wheel: v["wheel"].as_bool().unwrap_or(false),
            double_full: v["double_full"].as_bool().unwrap_or(true),
            remember: v["remember_volume"].as_bool().unwrap_or(false),
            volume: v["volume"].as_u64().unwrap_or(100).min(100) as u8,
            hud_ms: option("hud_ms", &HIDE),
            skip_secs: option("skip_secs", &SKIP),
        }
    }
    pub fn show_controls(self, elapsed: f64) -> bool {
        self.hud_ms == 0 || elapsed * 1000. < self.hud_ms as f64
    }
}
#[test]
fn playback_preferences() {
    let old = Playback::load(&Value::Null);
    assert!(old.show_controls(2.7) && !old.show_controls(2.8));
    assert_eq!(old.skip_secs, 10);
    assert!(old.double_full && !old.remember && !old.wheel);
    assert_eq!(Playback::load(&json!({"volume":200})).volume, 100);
    let saved = Playback::load(&json!({"hud_ms":0,"skip_secs":15}));
    assert!(saved.show_controls(100.));
    assert_eq!(saved.skip_secs, 15);
    assert!(Playback::load(&json!({"hud_ms":1,"skip_secs":999})) == old);
}
fn preference(ui: &mut Ui, name: &str, value: &mut u64, items: &[(u64, &str)]) {
    setting_row(ui, name, "", |ui| {
        ComboBox::from_id_salt(name)
            .width(134.)
            .selected_text(
                items
                    .iter()
                    .find(|row| row.0 == *value)
                    .unwrap_or(&items[1])
                    .1,
            )
            .show_ui(ui, |ui| {
                for &(n, label) in items {
                    ui.selectable_value(value, n, label);
                }
            });
    });
}
impl App {
    pub(super) fn settings(&mut self, ui: &mut Ui) {
        style::form_spacing(ui);
        style::glass_controls(ui);
        ui.spacing_mut().interact_size.y = 36.;
        ui.spacing_mut().button_padding = vec2(12., 8.);
        ui.visuals_mut().widgets.inactive.corner_radius = CornerRadius::same(9);
        ui.visuals_mut().widgets.hovered.corner_radius = CornerRadius::same(9);
        ui.visuals_mut().widgets.active.corner_radius = CornerRadius::same(9);
        let before = self.section;
        let wide = ui.available_width() >= 850. && ui.available_height() > 360.;
        let title = |s| SECTIONS.iter().find(|r| r.0 == s).unwrap().1;
        if wide {
            let r = ui.available_rect_before_wrap();
            let split = r.left() + 222.;
            ui.painter().vline(
                split,
                r.y_range(),
                Stroke::new(1_f32, Color32::from_white_alpha(21)),
            );
            let nav = Rect::from_min_max(r.min + vec2(4., 12.), pos2(split - 14., r.bottom()));
            ui.scope_builder(UiBuilder::new().max_rect(nav), |ui| {
                ui.add_space(2.);
                ui.horizontal(|ui| {
                    ui.add_space(7.);
                    ui.heading("Settings");
                });
                ui.add_space(10.);

                if let Some(index) = SECTIONS.iter().position(|row| row.0 == self.section) {
                    let offset = ui.ctx().animate_value_with_time(
                        Id::new("settings-rail"),
                        index as f32,
                        0.18,
                    );
                    let origin = ui.next_widget_position() + vec2(0., 44. * offset);
                    ui.painter().rect_filled(
                        Rect::from_min_size(origin, vec2(nav.width(), 40.)),
                        11,
                        self.accent().gamma_multiply(0.085),
                    );
                    ui.painter().rect_filled(
                        Rect::from_min_size(origin + vec2(1., 10.), vec2(3., 20.)),
                        2,
                        self.accent(),
                    );
                }
                ui.spacing_mut().item_spacing.y = 4.;
                for (id, name, icon) in SECTIONS {
                    let selected = self.section == id;
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(nav.width(), 40.), Sense::click());
                    let p = ui.painter();
                    let glow = ui.ctx().animate_bool_with_time(
                        response.id,
                        selected || response.hovered(),
                        0.16,
                    );
                    if glow > 0. {
                        p.rect_filled(
                            rect,
                            12,
                            Color32::from_white_alpha(
                                ((if selected { 7. } else { 3. }) * glow) as u8,
                            ),
                        );
                    }
                    let color = if selected {
                        self.accent()
                    } else {
                        Color32::from_gray(208)
                    };
                    p.text(
                        rect.left_center() + vec2(22., 0.),
                        Align2::CENTER_CENTER,
                        char::from_u32(icon).unwrap(),
                        FontId::new(18., FontFamily::Name("Icons".into())),
                        color,
                    );
                    p.text(
                        rect.left_center() + vec2(43., 0.),
                        Align2::LEFT_CENTER,
                        name,
                        FontId::proportional(15.),
                        color,
                    );
                    if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        self.section = id;
                    }
                }
            });
            let body = Rect::from_min_max(
                pos2(split + 30., r.top() + 14.),
                pos2(
                    (split
                        + if matches!(self.section, Section::Sports | Section::Appearance) {
                            1370.
                        } else {
                            920.
                        })
                    .min(r.right() - 8.),
                    r.bottom(),
                ),
            );
            ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.heading(title(self.section));
                    if self.section == Section::Sports {
                        ui.weak(format!("{} selected", self.selection.enabled.len()));
                    }
                });
                ui.add_space(15.);
                self.transition(ui, before);
            });
        } else {
            ui.horizontal(|ui| {
                ui.heading("Settings");
                ui.add_space(4.);
                ComboBox::from_id_salt("settings-section")
                    .width(184.)
                    .selected_text(title(self.section))
                    .show_ui(ui, |ui| {
                        for (id, name, _) in SECTIONS {
                            ui.selectable_value(&mut self.section, id, name);
                        }
                    });
            });
            ui.separator();
            self.transition(ui, before);
        }
        if self.section == Section::Playback {
            if let Some(mut edit) = self.key_editor {
                let mut close = false;
                let old = self.shortcuts_map;
                let ctx = ui.ctx();
                let modal = Modal::new(Id::new("shortcut-editor"))
                    .frame(
                        Frame::NONE
                            .fill(self.paper())
                            .inner_margin(18)
                            .corner_radius(16),
                    )
                    .show(ctx, |ui| {
                        ui.set_width((ctx.screen_rect().width() - 62.).min(330.));
                        ui.heading(ACTIONS[edit.action]);
                        ui.add_space(6.);
                        if let Some((other, key)) = edit.conflict {
                            ui.label(format!(
                                "{} is assigned to {}. Swap it with {}?",
                                KEYS[key].name(),
                                ACTIONS[other],
                                KEYS[self.shortcuts_map[edit.action]].name()
                            ));
                            if ui.button("Swap shortcuts").clicked() {
                                self.shortcuts_map.swap(edit.action, other);
                                close = true;
                            }
                        } else {
                            let pulse = ui.input(|i| (i.time * 5.).sin() as f32 * 0.2 + 0.8);
                            ui.colored_label(
                                self.accent().gamma_multiply(pulse),
                                "Press a letter or Space",
                            );
                            ctx.request_repaint_after(Duration::from_millis(35));
                            if edit.invalid {
                                ui.label("Use A–Z or Space without modifiers.");
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            close = true;
                        }
                    });
                if modal.should_close() {
                    close = true;
                }
                if !close && ui.input(|i| i.focused) {
                    if let Some((key, plain)) = ui.input(|i| {
                        i.events.iter().find_map(|e| match e {
                            Event::Key {
                                key,
                                pressed: true,
                                repeat: false,
                                modifiers,
                                ..
                            } => Some((*key, modifiers.is_none())),
                            _ => None,
                        })
                    }) {
                        if key == Key::Escape {
                            close = true;
                        } else if key != Key::Enter {
                            close = edit.assign(&mut self.shortcuts_map, key, plain);
                        }
                    }
                }
                self.key_editor = (!close).then_some(edit);
                if old != self.shortcuts_map {
                    self.save_config();
                }
            }
        } else {
            self.key_editor = None;
        }
        if self.section != before {
            if before == Section::Iptv && !self.saving_source {
                self.reset_editor();
            }
            self.reveal = false;
        }
    }

    fn transition(&mut self, ui: &mut Ui, before: Section) {
        let now = ui.input(|i| i.time);
        let key = ui.id().with("section-enter");
        let start = ui.data_mut(|d| {
            if before != self.section {
                d.insert_temp(key, now);
            }
            d.get_temp::<f64>(key).unwrap_or(now - 1.)
        });
        let t = ((now - start) / self.ambient.duration(0.19) as f64).clamp(0., 1.) as f32;
        let gap = (1. - t).powi(3);
        if t < 1. {
            ui.ctx().request_repaint();
        }
        let rect = ui.available_rect_before_wrap();
        let mut page = ui.new_child(UiBuilder::new().max_rect(rect.translate(vec2(9. * gap, 0.))));
        page.shrink_clip_rect(rect);
        page.set_opacity(1. - gap * 0.75);
        self.settings_body(&mut page);
    }
    fn player_preferences(&mut self, ui: &mut Ui) {
        let accent = self.accent();
        let old = self.playback;
        group(ui, "Player controls", accent, |ui| {
            preference(ui, "Hide controls", &mut self.playback.hud_ms, &HIDE);
            preference(ui, "Skip interval", &mut self.playback.skip_secs, &SKIP);
            ui.separator();
            toggle_row(
                ui,
                "Double-click for fullscreen",
                "",
                &mut self.playback.double_full,
            );
            toggle_row(ui, "Scroll to adjust volume", "", &mut self.playback.wheel);
            toggle_row(
                ui,
                "Remember volume",
                "Restore the last level when SportsHub opens.",
                &mut self.playback.remember,
            );
        });
        if old != self.playback {
            self.save_config();
        }
        group(ui, "Streaming", accent, |ui| {
            let detail = self
                .player
                .as_ref()
                .filter(|_| !self.playing.is_empty())
                .map(|p| {
                    format!(
                        "Active decoder · {}",
                        p.property("hwdec-current")
                            .filter(|m| m != "no")
                            .unwrap_or_else(|| "Software".into())
                    )
                })
                .unwrap_or_else(|| "Use the GPU when available.".into());
            if toggle_row(ui, "Hardware decoding", &detail, &mut self.hardware) {
                if let Some(p) = &self.player {
                    p.send(&[
                        "set",
                        "hwdec",
                        if self.hardware { "auto-copy" } else { "no" },
                    ]);
                }
                self.save_config();
            }
            ui.separator();
            let old = self.buffer_seconds;
            ui.horizontal(|ui| {
                ui.strong("Live buffer");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.colored_label(accent, format!("{} seconds", self.buffer_seconds));
                });
            });
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.x = 4.;
                let w = ((ui.available_width() - 16.) / 5.).floor();
                ui.horizontal(|ui| {
                    for n in [5, 10, 20, 30, 60] {
                        if ui
                            .add_sized(
                                [w, 32.],
                                SelectableLabel::new(n == self.buffer_seconds, format!("{n}s")),
                            )
                            .clicked()
                        {
                            self.buffer_seconds = n;
                        }
                    }
                });
            });
            ui.scope(|ui| {
                ui.spacing_mut().interact_size.y = 20.;
                ui.spacing_mut().slider_width = ui.available_width() - 2.;
                ui.add(
                    Slider::new(&mut self.buffer_seconds, 5..=120)
                        .show_value(false)
                        .trailing_fill(true),
                );
            });
            if old != self.buffer_seconds {
                if let Some(p) = &self.player {
                    p.configure_buffer(self.buffer_seconds);
                }
                ui.data_mut(|d| d.insert_temp(Id::new("buffer-changed"), true));
            }
            if !ui.input(|i| i.pointer.any_down())
                && ui
                    .data_mut(|d| d.remove_temp::<bool>(Id::new("buffer-changed")))
                    .unwrap_or(false)
            {
                self.save_config();
            }
            if let Some((p, start, end, now)) = self
                .player
                .as_ref()
                .filter(|_| !self.playing.is_empty())
                .and_then(|p| {
                    let (start, end) = p.range()?;
                    Some((p, start, end, p.seconds()?))
                })
            {
                ui.weak(format!(
                    "{:.0}s buffered  ·  {:.0}s behind live",
                    end - start,
                    (end - now).max(0.)
                ));
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_sized(
                            [76., ui.spacing().interact_size.y],
                            Button::new(format!("−{} s", self.playback.skip_secs)),
                        )
                        .clicked()
                    {
                        p.seek((now - self.playback.skip_secs as f64).max(start));
                    }
                    if ui
                        .add_sized(
                            [76., ui.spacing().interact_size.y],
                            Button::new(format!("+{} s", self.playback.skip_secs)),
                        )
                        .clicked()
                    {
                        p.seek((now + self.playback.skip_secs as f64).min(end));
                    }
                    if ui.button("Go live").clicked() {
                        p.seek(end);
                        p.send(&["set", "pause", "no"]);
                    }
                });
            } else {
                ui.colored_label(
                    Color32::from_gray(186),
                    "How far ahead to buffer when the stream allows it.",
                );
            }
        });
        let old = self.stream;
        group(ui, "Stream recovery", accent, |ui| {
            toggle_row(
                ui,
                "Retry automatically",
                "Try a failed stream once more.",
                &mut self.stream.retry,
            );
            toggle_row(
                ui,
                "Switch sources",
                "Try another matching stream after failure.",
                &mut self.stream.fallback,
            );
            toggle_row(
                ui,
                "Remember working source",
                "Prefer a working channel variant until you quit.",
                &mut self.stream.remember,
            );
            stream_option(ui, "Quality", &mut self.stream.quality, &live::QUALITY);
        });
        group(ui, "Audio & video", accent, |ui| {
            stream_option(ui, "Audio", &mut self.stream.audio, &live::LANG);
            let mut subs = live::LANG;
            subs[0] = "Off";
            stream_option(ui, "Subtitles", &mut self.stream.sub, &subs);
            stream_option(
                ui,
                "Framing",
                &mut self.stream.frame,
                &["Fit", "Fill", "Stretch"],
            );
            toggle_row(
                ui,
                "Playback statistics",
                "Show resolution, frame rate, bitrate and dropped frames.",
                &mut self.stream.stats,
            );
            ui.weak("Quality and language preferences apply on the next stream when available.");
        });
        if old != self.stream {
            if !self.stream.remember {
                self.successful.clear();
            }
            self.save_config();
        }
    }
    fn keyboard_preferences(&mut self, ui: &mut Ui) {
        let accent = self.accent();
        group(ui, "Keyboard shortcuts", accent, |ui| {
            ui.label("Click a key to change it.");
            for (i, label) in ACTIONS.iter().enumerate() {
                setting_row(ui, label, "", |ui| {
                    let active = self.key_editor.is_some_and(|e| e.action == i);
                    let btn =
                        Button::new(RichText::new(KEYS[self.shortcuts_map[i]].name()).strong())
                            .corner_radius(8)
                            .stroke(Stroke::new(
                                1_f32,
                                if active {
                                    accent
                                } else {
                                    Color32::from_gray(85)
                                },
                            ));
                    if ui.add_sized([82., 34.], btn).clicked() {
                        self.key_editor = Some(KeyEditor {
                            action: i,
                            conflict: None,
                            invalid: false,
                        });
                    }
                });
            }
            ui.separator();
            for (label, key) in [
                ("Seek", "←   →"),
                ("Volume", "↑   ↓"),
                ("Exit fullscreen", "Esc"),
            ] {
                setting_row(ui, label, "", |ui| {
                    ui.add_sized([82., 30.], Label::new(RichText::new(key).color(accent)));
                });
            }
            ui.separator();
            if ui
                .add_enabled(
                    self.shortcuts_map != DEFAULT_KEYS,
                    Button::new("Reset shortcuts"),
                )
                .clicked()
            {
                self.shortcuts_map = DEFAULT_KEYS;
                self.save_config();
            }
        });
    }
    fn about(&mut self, ui: &mut Ui) {
        let accent = self.accent();
        let version = env!("CARGO_PKG_VERSION");
        ui.vertical_centered(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(96.), Sense::hover());
            let pulse = if self.ambient.duration(1.) > 0.1 && ui.input(|i| i.focused) {
                ui.ctx().request_repaint_after(Duration::from_millis(66));
                ui.input(|i| (i.time * 1.5).sin() as f32)
            } else {
                0.
            };
            for i in 0..12 {
                ui.painter().circle_filled(
                    r.center(),
                    36. + i as f32 * 1.6 + pulse * 3.,
                    accent.gamma_multiply(0.009),
                );
            }
            style::logo(ui, r.shrink(10.), self.mark);
            ui.label(RichText::new("SportsHub").size(26.).strong());
            ui.label(format!("Version {version}"));
            ui.hyperlink_to("© 2026 @Ramiirio", "https://x.com/Ramiirio");
        });
        ui.add_space(14.);
        group(ui, "Software update", accent, |ui| {
            let busy = self.upgrade == "Checking releases…";
            let status = if self.upgrade.is_empty() {
                "Check GitHub for a newer release."
            } else {
                &self.upgrade
            };
            let mut check = false;
            ui.horizontal_wrapped(|ui| {
                if busy {
                    ui.spinner();
                } else {
                    check = ui.button("Check for updates").clicked();
                }
                if let Some(time) = &self.last_check {
                    ui.weak(format!("Last checked at {time}"));
                }
            });
            ui.label(status);
            if check {
                self.upgrade = "Checking releases…".into();
                let tx = self.tx.clone();
                let ctx = ui.ctx().clone();
                thread::spawn(move || {
                    let _ = tx.send(Msg::Upgrade(storage::check_release()));
                    ctx.request_repaint();
                });
            }
        });
        group(ui, "What’s new", accent, |ui| {
            ui.label(RELEASES[0].1);
            ui.collapsing("Earlier versions", |ui| {
                for (tag, note) in &RELEASES[1..] {
                    ui.strong(*tag);
                    ui.label(*note);
                }
            });
            ui.hyperlink_to(
                "GitHub releases",
                "https://github.com/RaminAmiri/SportsHub/releases",
            );
        });
        group(ui, "Support & licenses", accent, |ui| {
            let id = ui.id().with("copied");
            let now = ui.input(|i| i.time);
            if ui.button("Copy diagnostic information").clicked() {
                ui.ctx().copy_text(format!(
                    "SportsHub {version} · {} {} · Hardware decoding {} · Buffer {} s",
                    std::env::consts::OS,
                    std::env::consts::ARCH,
                    self.hardware,
                    self.buffer_seconds
                ));
                ui.data_mut(|d| d.insert_temp(id, now));
                ui.ctx().request_repaint_after(Duration::from_secs(2));
            }
            if ui
                .data(|d| d.get_temp::<f64>(id))
                .is_some_and(|t| now - t < 2.)
            {
                ui.colored_label(accent, "Copied · no account or stream details");
            }
            ui.collapsing("Third-party software", |ui| {
                ui.hyperlink_to("mpv player", "https://github.com/mpv-player/mpv");
                ui.hyperlink_to("egui interface", "https://github.com/emilk/egui");
                for (name, license) in [
                    ("Inter", include_str!("../assets/fonts/inter-OFL.txt")),
                    ("Barlow", include_str!("../assets/fonts/barlow-OFL.txt")),
                ] {
                    ui.collapsing(name, |ui| {
                        ui.label(license);
                    });
                }
            });
        });
    }
    fn settings_body(&mut self, ui: &mut Ui) {
        if self.section == Section::Sports {
            self.sport_settings(ui);
            return;
        }
        ScrollArea::vertical()
            .id_salt(("settings", self.section))
            .auto_shrink([false, true])
            .show(ui, |ui| match self.section {
                Section::General => {
                    let accent = self.accent();
                    let mut changed = false;
                    group(ui, "Desktop", accent, |ui| {
                        changed |= toggle_row(
                            ui,
                            "System tray shortcut",
                            "Show SportsHub in the Windows system tray.",
                            &mut self.tray_enabled,
                        );
                        ui.separator();
                        changed |= toggle_row(
                            ui,
                            "Check for updates at startup",
                            "Look for new releases when SportsHub opens.",
                            &mut self.auto_check,
                        );
                        if self.upgrade.starts_with("Version ") {
                            ui.hyperlink_to(
                                &self.upgrade,
                                "https://github.com/RaminAmiri/SportsHub/releases",
                            );
                        }
                    });
                    group(ui, "Matches", accent, |ui| {
                        changed |= toggle_row(
                            ui,
                            "Hide scores",
                            "Keep results hidden on match posters.",
                            &mut self.hide,
                        );
                    });
                    if changed {
                        self.save_config();
                    }
                    group(ui, "Data & storage", accent, |ui| {
                        let busy = self.busy || self.loading;
                        let status = if busy {
                            "Updating…".to_owned()
                        } else if self.source.configured() {
                            format!("{}  ·  {}", self.status, self.guide_status)
                        } else {
                            self.status.clone()
                        };
                        setting_row(ui, "Scores & TV guide", &status, |ui| {
                            let success = self.status.starts_with("Updated")
                                && (!self.source.configured()
                                    || self.guide_status.starts_with("Last sync"));
                            if action(ui, "Refresh", busy, success) {
                                self.selection.dirty = false;
                                self.refresh();
                                self.sources();
                            }
                        });
                        ui.separator();
                        let mb = self.cache_size as f32 / 1048576.;
                        let usage = if self.clearing {
                            "Clearing…".into()
                        } else {
                            format!("{mb:.1} MB  ·  128 MB cleanup threshold")
                        };
                        setting_row(ui, "Sports cache", &usage, |ui| {
                            if action(ui, "Clear cache", self.clearing, self.cache_size == 0) {
                                self.clearing = true;
                                let tx = self.tx.clone();
                                self.logos.clear();
                                self.logo_use.clear();
                                thread::spawn(move || {
                                    let _ = tx.send(Msg::CacheCleared(storage::trim(&dir(), 0)));
                                });
                            }
                        });
                        let fraction = ui.ctx().animate_value_with_time(
                            ui.id().with("cache-fill"),
                            (mb / 128.).min(1.),
                            0.25,
                        );
                        ui.add(ProgressBar::new(fraction).fill(accent).desired_height(5.));
                    });
                }
                Section::Playback => {
                    if ui.available_width() >= 800. {
                        let width = (ui.available_width() - 22.) * 0.5;
                        ui.horizontal_top(|ui| {
                            ui.allocate_ui_with_layout(
                                vec2(width, 0.),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.set_width(width);
                                    self.player_preferences(ui);
                                },
                            );
                            ui.add_space(2.);
                            ui.vertical(|ui| {
                                ui.set_width(ui.available_width());
                                self.keyboard_preferences(ui);
                            });
                        });
                    } else {
                        self.player_preferences(ui);
                        self.keyboard_preferences(ui);
                    }
                }
                Section::Iptv => self.iptv_settings(ui),
                Section::Appearance => {
                    self.appearance(ui);
                }
                Section::About => self.about(ui),
                Section::Sports => unreachable!(),
            });
    }
}
const FIELD_WIDTH: f32 = 152.;
fn pair(ui: &mut Ui, value: &mut bool, labels: [&str; 2], width: f32, first: bool) {
    let w = width.min((ui.available_width() / 2.).max(60.));
    let (bar, _) =
        ui.allocate_exact_size(vec2(w * 2., ui.spacing().interact_size.y), Sense::hover());
    let id = ui.id().with(labels);
    let t = ui
        .ctx()
        .animate_bool_with_time(id, *value != first, style::motion(ui, 0.32));
    let p = ui.painter();
    p.rect_filled(bar, 10, Color32::from_white_alpha(10));
    let accent = ui.visuals().hyperlink_color;
    let slider = Rect::from_center_size(
        bar.center() + vec2(w * (style::spring(t) - 0.5), 0.),
        vec2(w - 4. + w * 0.6 * t * (1. - t), bar.height() - 4.),
    );
    p.rect_filled(slider, 8, accent.gamma_multiply(0.22));
    for (i, option) in [first, !first].into_iter().enumerate() {
        let label = labels[usize::from(option)];
        let r = Rect::from_min_size(bar.min + vec2(i as f32 * w, 0.), vec2(w, bar.height()));
        let hit = ui
            .interact(r, id.with(i), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        hit.widget_info(|| {
            WidgetInfo::selected(
                WidgetType::RadioButton,
                ui.is_enabled(),
                *value == option,
                label,
            )
        });
        if hit.clicked() {
            *value = option;
        }
        if hit.has_focus() {
            p.rect_stroke(r, 9, Stroke::new(1_f32, accent), StrokeKind::Inside);
        }
        p.text(
            r.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(14_f32.min(w / 7.)),
            style::mix(
                ui.visuals().weak_text_color(),
                ui.visuals().text_color(),
                if hit.hovered() {
                    1.
                } else if i == 0 {
                    1. - t
                } else {
                    t
                },
            ),
        );
    }
}
fn field_row(ui: &mut Ui, title: &str, controls: impl FnOnce(&mut Ui)) {
    let height = ui.spacing().interact_size.y;
    if ui.available_width() < 306. {
        ui.label(title);
        ui.horizontal(controls);
    } else {
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                vec2(128., height),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_min_width(128.);
                    ui.label(title);
                },
            );
            controls(ui);
        });
    }
}
fn divider(ui: &mut Ui) {
    ui.add_space(9.);
    ui.separator();
    ui.add_space(9.);
}

fn action(ui: &mut Ui, label: &str, busy: bool, success: bool) -> bool {
    let key = ui.id().with(label);
    let now = ui.input(|i| i.time);
    if busy {
        ui.spinner();
        return false;
    }
    let done = ui.data_mut(|d| {
        if d.remove_temp::<bool>(key) == Some(true) && success {
            d.insert_temp(key.with("done"), now);
        }
        d.get_temp::<f64>(key.with("done"))
            .is_some_and(|t| now - t < 1.2)
    });
    if done && success {
        ui.ctx().request_repaint_after(Duration::from_millis(100));
        ui.colored_label(ui.visuals().hyperlink_color, "✓ Done");
        return false;
    }
    if ui.add_sized([116., 36.], Button::new(label)).clicked() {
        ui.data_mut(|d| d.insert_temp(key, true));
        return true;
    }
    false
}
fn group(ui: &mut Ui, name: &str, accent: Color32, body: impl FnOnce(&mut Ui)) {
    ui.label(RichText::new(name).size(15.).strong().color(accent));
    style::glass(
        ui,
        Margin::symmetric(if ui.available_width() < 450. { 10 } else { 18 }, 14),
        |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 10.;
            body(ui);
        },
    );
    ui.add_space(12.);
}
fn toggle_row(ui: &mut Ui, name: &str, detail: &str, value: &mut bool) -> bool {
    let before = *value;
    setting_row(ui, name, detail, |ui| {
        style::switch(ui, value, "", false);
    });
    before != *value
}
fn stream_option(ui: &mut Ui, title: &str, index: &mut usize, items: &[&str]) {
    setting_row(ui, title, "", |ui| {
        ComboBox::from_id_salt(("stream", title))
            .width(134.)
            .selected_text(items[*index])
            .show_ui(ui, |ui| {
                for (i, label) in items.iter().enumerate() {
                    ui.selectable_value(index, i, *label);
                }
            });
    });
}
fn setting_row(ui: &mut Ui, title: &str, detail: &str, control: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        let width = ui.available_width() - 146.;
        if detail.is_empty() {
            ui.allocate_ui_with_layout(
                vec2(width, 36.),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_width(width);
                    ui.add(Label::new(RichText::new(title).size(16.).strong()).wrap());
                },
            );
        } else {
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 4.;
                ui.label(RichText::new(title).size(16.).strong());
                ui.colored_label(Color32::from_gray(186), detail);
            });
        }
        ui.with_layout(Layout::right_to_left(Align::Center), control);
    });
}

fn input(ui: &mut Ui, label: &str, value: &mut String, hint: &str, secret: bool) {
    ui.label(label);
    ui.add(
        TextEdit::singleline(value)
            .hint_text(hint)
            .password(secret)
            .desired_width(f32::INFINITY)
            .margin(style::FIELD_MARGIN),
    );
}
const SYNC: &[(u64, &str)] = &[
    (0, "Manual only"),
    (15, "15 minutes"),
    (30, "30 minutes"),
    (60, "1 hour"),
    (180, "3 hours"),
    (360, "6 hours"),
    (720, "12 hours"),
    (1440, "24 hours"),
];
impl App {
    fn iptv_settings(&mut self, ui: &mut Ui) {
        let accent = self.accent();
        let connected = self.source.configured();
        if connected {
            style::glass(ui, Margin::same(16), |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.heading(if self.source.xtream {
                        "Xtream Codes"
                    } else {
                        "M3U playlist"
                    });
                    let (label, color) = if self.loading {
                        ("Syncing", accent)
                    } else if self.sync_failures > 0 || self.channels.is_empty() {
                        ("Check connection", Color32::from_rgb(255, 190, 100))
                    } else {
                        ("Connected", Color32::from_rgb(112, 224, 175))
                    };
                    ui.colored_label(color, format!("●  {label}"));
                    let mut refresh = |ui: &mut Ui| {
                        if self.loading {
                            ui.spinner();
                        } else if self
                            .synced_at
                            .is_some_and(|t| t.elapsed() < Duration::from_millis(1600))
                        {
                            ui.colored_label(accent, "✓  Updated");
                            ui.ctx().request_repaint_after(Duration::from_millis(150));
                        } else if ui.button("↻  Refresh").clicked() {
                            self.sources();
                        }
                    };
                    if ui.available_width() >= 118. {
                        ui.with_layout(Layout::right_to_left(Align::Center), refresh);
                    } else {
                        refresh(ui);
                    }
                });
                ui.add_space(6.);
                let wide = ui.available_width() > 610. && self.account.contains("Connections ");
                ui.columns(if wide { 4 } else { 2 }, |cols| {
                    for (ui, (label, n)) in cols.iter_mut().zip([
                        ("Live channels", self.channels.len()),
                        ("Current listings", self.listings),
                    ]) {
                        ui.label(RichText::new(n.to_string()).size(25.).strong());
                        ui.weak(label);
                    }
                    if wide {
                        let parts: Vec<_> = self.account.split("  ·  ").collect();
                        cols[2].label(
                            RichText::new(parts.last().unwrap().trim_start_matches("Connections "))
                                .size(24.)
                                .strong(),
                        );
                        cols[2].weak("Connections");
                        let expiry = parts
                            .get(1)
                            .copied()
                            .unwrap_or("")
                            .trim_start_matches("Expires ");
                        let days = NaiveDate::parse_from_str(expiry, "%d %b %Y")
                            .ok()
                            .map(|d| (d - today()).num_days());
                        cols[3].label(RichText::new(expiry).size(21.).strong().color(
                            if days.is_some_and(|d| d <= 7) {
                                Color32::from_rgb(255, 188, 98)
                            } else {
                                self.ink()
                            },
                        ));
                        cols[3].weak(match days {
                            Some(d) if d < 0 => "Expired".into(),
                            Some(0) => "Expires today".into(),
                            Some(1) => "Expires tomorrow".into(),
                            Some(d) => format!("{d} days left"),
                            None => "Expiry".into(),
                        });
                    }
                });
                if wide {
                    ui.weak(self.account.split("  ·  ").next().unwrap_or_default());
                }
                if !wide && !self.account.is_empty() {
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        for part in self.account.split("  ·  ") {
                            if let Some(date) = part
                                .strip_prefix("Expires ")
                                .and_then(|d| NaiveDate::parse_from_str(d, "%d %b %Y").ok())
                            {
                                let days = (date - today()).num_days();
                                ui.colored_label(
                                    if days <= 7 {
                                        Color32::from_rgb(255, 190, 92)
                                    } else {
                                        self.ink()
                                    },
                                    format!(
                                        "{part}   ({})",
                                        if days < 0 {
                                            "expired".into()
                                        } else {
                                            format!("{days} days left")
                                        }
                                    ),
                                );
                            } else {
                                ui.label(part);
                            }
                        }
                    });
                }
                ui.weak(&self.guide_status);
            });
            ui.add_space(6.);
            if !self.editing {
                style::glass(ui, Margin::same(16), |ui| {
                    ui.set_min_width(ui.available_width());
                    setting_row(
                        ui,
                        "Account details",
                        if !self.source.xtream {
                            "M3U playlist"
                        } else if self.source.hls {
                            "HLS"
                        } else {
                            "MPEG-TS"
                        },
                        |ui| {
                            if ui
                                .add_enabled(!self.loading, Button::new("Edit account"))
                                .clicked()
                            {
                                self.editing = true;
                                self.disconnecting = false;
                            }
                        },
                    );
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        ui.strong("Program guides");
                        if ui
                            .add_enabled(!self.loading, Button::new("+ Add EPG"))
                            .clicked()
                        {
                            self.editing = true;
                            let list = &mut self.guide_rows[self.source.xtream as usize];
                            self.guide_edit = Some(list.len());
                            list.push(String::new());
                        }
                    });
                    let n = self.guide_rows[self.source.xtream as usize].len();
                    if n == 0 && !self.source.xtream {
                        ui.weak("No program guide added.");
                    }
                    for i in 0..n.max(self.source.xtream as usize) {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(if n == 0 {
                                "Provider guide".into()
                            } else {
                                format!("XMLTV guide {}", i + 1)
                            });
                            if let Some((ok, time)) = self.guide_results.get(i) {
                                ui.colored_label(
                                    if *ok {
                                        accent
                                    } else {
                                        Color32::from_rgb(255, 190, 100)
                                    },
                                    format!(
                                        "{}  ·  {time}",
                                        if *ok { "Synced" } else { "Unavailable" }
                                    ),
                                );
                            }
                            if n > 0 && ui.add_enabled(!self.loading, Button::new("Edit")).clicked()
                            {
                                self.guide_edit = Some(i);
                                self.editing = true;
                            }
                        });
                    }
                });
            }
        }
        if !connected || self.editing {
            ui.add_enabled_ui(!self.loading, |ui| {
                let draft = &mut self.draft;
                if self.guide_edit.is_none() {
                    ui.horizontal_wrapped(|ui| {
                        pair(
                            ui,
                            &mut draft.xtream,
                            ["M3U playlist", "Xtream Codes"],
                            132.,
                            true,
                        );
                    });
                    if draft.xtream {
                        input(
                            ui,
                            "Server URL",
                            &mut draft.server,
                            "https://provider.example:8443",
                            false,
                        );
                        if ui.available_width() < 460. {
                            input(ui, "Username", &mut draft.username, "Username", false);
                            input(
                                ui,
                                "Password",
                                &mut draft.password,
                                "Password",
                                !self.reveal,
                            );
                        } else {
                            ui.columns(2, |col| {
                                input(
                                    &mut col[0],
                                    "Username",
                                    &mut draft.username,
                                    "Username",
                                    false,
                                );
                                input(
                                    &mut col[1],
                                    "Password",
                                    &mut draft.password,
                                    "Password",
                                    !self.reveal,
                                );
                            });
                        }
                        field_row(ui, "Stream format", |ui| {
                            pair(
                                ui,
                                &mut draft.hls,
                                ["MPEG-TS", "HLS"],
                                (FIELD_WIDTH - ui.spacing().item_spacing.x) / 2.,
                                false,
                            );
                        });
                    } else {
                        input(
                            ui,
                            "Playlist URL or file",
                            &mut draft.m3u,
                            "https://… or local .m3u file",
                            !self.reveal,
                        );
                    }
                    style::switch(
                        ui,
                        &mut self.reveal,
                        "Show password and private URLs",
                        false,
                    );
                    divider(ui);
                } else {
                    style::switch(ui, &mut self.reveal, "Show guide URLs", false);
                }
                let auto = draft.xtream;
                let rows = &mut self.guide_rows[usize::from(auto)];
                field_row(ui, "Program guides", |ui| {
                    if ui
                        .add_sized(
                            [FIELD_WIDTH, ui.spacing().interact_size.y],
                            Button::new("+ Add EPG"),
                        )
                        .clicked()
                    {
                        rows.push(String::new());
                    }
                });
                if rows.is_empty() {
                    ui.weak(if auto {
                        "Using the provider’s guide. Add XMLTV sources to replace it."
                    } else {
                        "Add an XMLTV URL or a local guide file."
                    });
                } else {
                    ui.weak("The first guide takes priority. Other guides fill gaps.");
                }
                let mut remove = None;
                for (i, row) in rows.iter_mut().enumerate() {
                    ui.push_id(("guide", auto, i), |ui| {
                        if self.guide_edit == Some(i)
                            && ui
                                .data_mut(|d| d.get_temp::<bool>(ui.id().with("focused")))
                                .is_none()
                        {
                            ui.scroll_to_cursor(Some(Align::Center));
                            ui.data_mut(|d| d.insert_temp(ui.id().with("focused"), true));
                        }
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                [26., ui.spacing().interact_size.y],
                                Label::new(RichText::new(format!("{:02}", i + 1)).weak()),
                            );
                            ui.add(
                                TextEdit::singleline(row)
                                    .password(!self.reveal)
                                    .desired_width(
                                        (ui.available_width()
                                            - ui.spacing().item_spacing.x
                                            - 86.
                                            - 2. * style::FIELD_MARGIN.x)
                                            .max(60.),
                                    )
                                    .margin(style::FIELD_MARGIN)
                                    .hint_text("XMLTV URL or file path"),
                            );
                            if ui
                                .add_sized(
                                    [86., ui.spacing().interact_size.y],
                                    Button::new("Remove"),
                                )
                                .clicked()
                            {
                                remove = Some(i);
                            }
                        });
                    });
                }
                if let Some(i) = remove {
                    rows.remove(i);
                }
            });
        }
        ui.add_space(12.);
        let before = self.refresh_minutes;
        field_row(ui, "Automatic refresh", |ui| {
            ComboBox::from_id_salt("sync-interval")
                .width(FIELD_WIDTH)
                .selected_text(SYNC.iter().find(|x| x.0 == before).unwrap().1)
                .show_ui(ui, |ui| {
                    for &(value, label) in SYNC {
                        ui.selectable_value(&mut self.refresh_minutes, value, label);
                    }
                });
        });
        if self.refresh_minutes != before {
            self.next_sync = Instant::now() + Duration::from_secs(self.refresh_minutes * 60);

            self.save_config();
        }
        divider(ui);
        ui.horizontal_wrapped(|ui| {
            if (!connected || self.editing)
                && ui
                    .add_enabled(
                        !self.loading,
                        Button::new(
                            RichText::new(if connected {
                                "Test & save"
                            } else {
                                "Connect & save"
                            })
                            .strong()
                            .color(self.base()),
                        )
                        .min_size(vec2(132., ui.spacing().interact_size.y))
                        .fill(accent)
                        .corner_radius(7),
                    )
                    .clicked()
            {
                self.reveal = false;
                // Retain the encrypted single-guide profile format with one XMLTV location per line.
                let [playlist, xtream] = self.guide_rows.each_ref().map(|rows| {
                    rows.iter()
                        .map(|s| s.trim())
                        .filter(|v| !v.is_empty())
                        .collect::<Vec<_>>()
                        .join("\n")
                });
                let unique = |v: String| {
                    let mut seen = HashSet::new();
                    v.lines()
                        .filter(|l| seen.insert(*l))
                        .collect::<Vec<_>>()
                        .join("\n")
                };
                let playlist = unique(playlist);
                let xtream = unique(xtream);
                self.guide_rows =
                    [&playlist, &xtream].map(|v| v.lines().map(str::to_owned).collect());
                self.draft.guide = playlist;
                self.draft.custom = xtream;
                self.saving_source = true;
                self.connect(self.draft.clone());
            }
            if connected && !self.loading {
                if self.editing {
                    if ui.button("Cancel").clicked() {
                        self.reset_editor();
                    }
                } else if self.disconnecting {
                    ui.label("Remove the saved account and guide?");
                    if ui.button("Disconnect").clicked() {
                        let file = dir().join("sources.bin");
                        if file.exists() && std::fs::remove_file(file).is_err() {
                            self.feedback = "Unable to remove saved account".into();
                            return;
                        }
                        let _ = std::fs::remove_file(dir().join("guide.bin"));
                        self.synced_at = None;
                        self.stop_video();
                        self.source = Source::default();
                        self.reset_editor();
                        self.channels.clear();
                        self.stations.clear();
                        self.fights.clear();
                        self.browser.invalidate();
                        self.account.clear();
                        self.guide_status.clear();
                        self.guide_results.clear();
                        self.feedback.clear();
                        self.save_config();
                    }
                    if ui.button("Cancel").clicked() {
                        self.disconnecting = false;
                    }
                } else if ui.link("Disconnect").clicked() {
                    self.disconnecting = true;
                }
            }
        });
        if !self.feedback.is_empty()
            && (!self.feedback.starts_with("Connected")
                || self.feedback.contains("could not")
                || self.feedback.contains("unavailable"))
        {
            ui.label(&self.feedback);
        }
    }
    pub(super) fn reset_editor(&mut self) {
        self.guide_edit = None;
        self.editing = false;
        self.disconnecting = false;
        self.reveal = false;
        self.draft = self.source.clone();
        self.guide_rows = [&self.source.guide, &self.source.custom]
            .map(|v| v.lines().map(str::to_owned).collect());
    }
}

#[test]
fn shared_field_geometry() {
    let ctx = Context::default();
    let _ = ctx.run(Default::default(), |ctx| {
        CentralPanel::default().show(ctx, |ui| {
            style::form_spacing(ui);
            let mut rects = Vec::new();
            for (name, text) in [
                ("Target duration", "20 seconds"),
                ("Automatic refresh", "24 hours"),
            ] {
                field_row(ui, name, |ui| {
                    rects.push(
                        ComboBox::from_id_salt(name)
                            .width(FIELD_WIDTH)
                            .selected_text(text)
                            .show_ui(ui, |_| {})
                            .response
                            .rect,
                    );
                });
            }
            field_row(ui, "Program guides", |ui| {
                rects.push(
                    ui.add_sized(
                        [FIELD_WIDTH, ui.spacing().interact_size.y],
                        Button::new("+ Add EPG"),
                    )
                    .rect,
                );
            });
            for rect in &rects[1..] {
                assert!((rect.left() - rects[0].left()).abs() < 1.);
                assert!((rect.size() - rects[0].size()).length() < 1.);
            }
        });
    });
}

const ACTIONS: [&str; 5] = [
    "Play / pause",
    "Mute",
    "Fullscreen",
    "Picture in picture",
    "Go live",
];
#[derive(Clone, Copy)]
pub(super) struct KeyEditor {
    action: usize,
    conflict: Option<(usize, usize)>,
    invalid: bool,
}
impl KeyEditor {
    fn assign(&mut self, map: &mut [usize; 5], key: Key, plain: bool) -> bool {
        self.conflict = None;
        let Some(index) = KEYS.iter().position(|k| plain && *k == key) else {
            self.invalid = true;
            return false;
        };
        self.invalid = false;
        if let Some(other) = map.iter().position(|&n| n == index) {
            if other != self.action {
                self.conflict = Some((other, index));
                return false;
            }
        }
        map[self.action] = index;
        true
    }
}
#[test]
fn key_conflicts_require_confirmation() {
    let mut keys = DEFAULT_KEYS;
    let mut edit = KeyEditor {
        action: 0,
        conflict: None,
        invalid: false,
    };
    assert!(!edit.assign(&mut keys, Key::F, true));
    assert_eq!(edit.conflict, Some((2, 2)));
    assert!(!edit.assign(&mut keys, Key::ArrowLeft, true));
    assert!(!edit.assign(&mut keys, Key::Z, false));
    assert_eq!(keys, DEFAULT_KEYS);
    assert!(edit.assign(&mut keys, Key::Z, true));
    assert_eq!(load_keys(&json!(keys)), keys);
    assert_eq!(KEYS[keys[0]], Key::Z);
}
// Preserve indices already stored in profiles.
pub(super) const KEYS: [Key; 27] = [
    Key::Space,
    Key::M,
    Key::F,
    Key::P,
    Key::L,
    Key::K,
    Key::J,
    Key::H,
    Key::V,
    Key::B,
    Key::T,
    Key::S,
    Key::G,
    Key::A,
    Key::C,
    Key::D,
    Key::E,
    Key::I,
    Key::N,
    Key::O,
    Key::Q,
    Key::R,
    Key::U,
    Key::W,
    Key::X,
    Key::Y,
    Key::Z,
];
const DEFAULT_KEYS: [usize; 5] = [0, 1, 2, 3, 4];
pub(super) fn load_keys(v: &Value) -> [usize; 5] {
    serde_json::from_value::<[usize; 5]>(v.clone())
        .ok()
        .filter(|a| {
            a.iter()
                .enumerate()
                .all(|(i, k)| *k < KEYS.len() && !a[..i].contains(k))
        })
        .unwrap_or(DEFAULT_KEYS)
}
#[test]
fn reject_bad_bindings() {
    assert_eq!(load_keys(&json!([0, 0, 2, 3, 4])), DEFAULT_KEYS);
    assert_eq!(load_keys(&json!([99, 1, 2, 3, 4])), DEFAULT_KEYS);
    assert_eq!(load_keys(&json!([5, 4, 3, 2, 1])), [5, 4, 3, 2, 1]);
}
