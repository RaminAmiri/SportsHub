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
    let saved = Playback::load(&json!({"hud_ms":0,"skip_secs":15}));
    assert!(saved.show_controls(100.));
    assert_eq!(saved.skip_secs, 15);
    assert!(Playback::load(&json!({"hud_ms":1,"skip_secs":999})) == old);
}
fn preference(ui: &mut Ui, name: &str, value: &mut u64, items: &[(u64, &str)]) {
    field_row(ui, name, |ui| {
        ComboBox::from_id_salt(name)
            .width(FIELD_WIDTH)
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
        let before = self.section;
        let wide = ui.available_width() >= 730. && ui.available_height() > 360.;
        let title = |s| SECTIONS.iter().find(|r| r.0 == s).unwrap().1;
        if wide {
            let r = ui.available_rect_before_wrap();
            let split = r.left() + 209.;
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
                ui.add_space(16.);
                let index = SECTIONS
                    .iter()
                    .position(|row| row.0 == self.section)
                    .unwrap_or_default();
                let offset =
                    ui.ctx()
                        .animate_value_with_time(Id::new("settings-rail"), index as f32, 0.18);
                let origin = ui.next_widget_position() + vec2(0., 44. * offset);
                ui.painter().rect_filled(
                    Rect::from_min_size(origin, vec2(nav.width(), 40.)),
                    11,
                    self.accent().gamma_multiply(0.12),
                );
                ui.painter().rect_filled(
                    Rect::from_min_size(origin + vec2(1., 10.), vec2(3., 20.)),
                    2,
                    self.accent(),
                );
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
                        FontId::new(16., FontFamily::Name("Icons".into())),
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
                pos2((split + 890.).min(r.right() - 8.), r.bottom()),
            );
            ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
                ui.heading(title(self.section));
                ui.add_space(15.);
                self.settings_body(ui);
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
            self.settings_body(ui);
        }
        if self.section != before {
            self.reveal = false;
        }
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
                    ui.strong("Desktop");
                    if style::switch(
                        ui,
                        &mut self.tray_enabled,
                        "Show system tray shortcut",
                        false,
                    )
                    .changed()
                    {
                        self.save_config();
                    }
                    if style::switch(
                        ui,
                        &mut self.auto_check,
                        "Check for releases at startup",
                        false,
                    )
                    .changed()
                    {
                        self.save_config();
                    }
                    if self.upgrade.starts_with("Version ") {
                        ui.hyperlink_to(
                            &self.upgrade,
                            "https://github.com/RaminAmiri/SportsHub/releases",
                        );
                    }
                    divider(ui);
                    let mut hide = self.hide;
                    setting_row(
                        ui,
                        "Hide scores",
                        "Keep results hidden on match posters.",
                        |ui| {
                            style::switch(ui, &mut hide, "", false);
                        },
                    );
                    if self.hide != hide {
                        self.hide = hide;
                        self.save_config();
                    }
                    divider(ui);
                    let busy = self.busy || self.loading;
                    let status = if busy {
                        "Updating…".to_owned()
                    } else {
                        self.status.clone()
                    };
                    setting_row(ui, "Scores & TV guide", &status, |ui| {
                        if ui
                            .add_enabled(
                                !busy,
                                Button::new("Refresh")
                                    .min_size(vec2(116., ui.spacing().interact_size.y)),
                            )
                            .clicked()
                        {
                            self.selection.dirty = false;
                            self.refresh();
                            self.sources();
                        }
                    });
                    if self.source.configured() {
                        ui.weak(&self.guide_status);
                    }
                    divider(ui);
                    let usage = format!("{:.1} MB at last scan", self.cache_size as f64 / 1048576.);
                    setting_row(ui, "Sports cache", &usage, |ui| {
                        if ui
                            .add_sized(
                                [116., ui.spacing().interact_size.y],
                                Button::new("Clear cache"),
                            )
                            .clicked()
                        {
                            let tx = self.tx.clone();
                            self.logos.clear();
                            self.logo_use.clear();
                            thread::spawn(move || {
                                let _ = tx.send(Msg::CacheSize(storage::trim(&dir(), 0)));
                            });
                        }
                    });
                }
                Section::Playback => {
                    ui.strong("Stream preferences");
                    ui.weak(
                        "Used when multiple channels match. Language depends on provider labels.",
                    );
                    let before = self.pref.clone();
                    field_row(ui, "Quality", |ui| {
                        const LABELS: [&str; 6] =
                            ["Best available", "4K", "FHD", "HD", "SD", "Provider order"];
                        ComboBox::from_id_salt("stream-quality")
                            .width(FIELD_WIDTH)
                            .selected_text(LABELS[self.pref.quality.min(5)])
                            .show_ui(ui, |ui| {
                                for (n, label) in LABELS.iter().enumerate() {
                                    ui.selectable_value(&mut self.pref.quality, n, *label);
                                }
                            });
                    });
                    let mut commit = false;
                    for (name, hint, text) in [
                        ("Broadcaster", "e.g. ESPN", &mut self.pref.network),
                        ("Language tag", "e.g. EN, FR", &mut self.pref.language),
                    ] {
                        field_row(ui, name, |ui| {
                            commit |= ui
                                .add(
                                    TextEdit::singleline(text)
                                        .hint_text(hint)
                                        .char_limit(80)
                                        .desired_width(FIELD_WIDTH),
                                )
                                .lost_focus();
                        });
                    }
                    if commit || before.quality != self.pref.quality {
                        self.save_config();
                    }
                    divider(ui);
                    ui.strong("Player controls");
                    let old = self.playback;
                    preference(ui, "Hide controls", &mut self.playback.hud_ms, &HIDE);
                    preference(ui, "Skip interval", &mut self.playback.skip_secs, &SKIP);
                    if old != self.playback {
                        self.save_config();
                    }
                    divider(ui);
                    let mut hardware = self.hardware;
                    if style::switch(ui, &mut hardware, "Hardware decoding", false).changed() {
                        self.hardware = hardware;
                        if let Some(p) = &self.player {
                            p.send(&["set", "hwdec", if hardware { "auto-copy" } else { "no" }]);
                        }
                        self.save_config();
                    }
                    if let Some(p) = self.player.as_ref().filter(|_| !self.playing.is_empty()) {
                        let decoder = p
                            .property("hwdec-current")
                            .filter(|m| m != "no")
                            .unwrap_or_else(|| "Software".into());
                        ui.weak(format!("Active decoder  ·  {decoder}"));
                    } else {
                        ui.weak("Use the graphics processor when available.");
                    }
                    divider(ui);
                    ui.strong("Live buffer");
                    let before = self.buffer_seconds;
                    field_row(ui, "Target duration", |ui| {
                        ComboBox::from_id_salt("buffer-duration")
                            .width(FIELD_WIDTH)
                            .selected_text(format!("{} seconds", self.buffer_seconds))
                            .show_ui(ui, |ui| {
                                for n in [5, 10, 15, 20, 30, 45, 60, 90, 120] {
                                    ui.selectable_value(
                                        &mut self.buffer_seconds,
                                        n,
                                        format!("{n} seconds"),
                                    );
                                }
                            });
                    });
                    if before != self.buffer_seconds {
                        if let Some(p) = &self.player {
                            p.configure_buffer(self.buffer_seconds);
                        }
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
                                    Button::new("−10 s"),
                                )
                                .clicked()
                            {
                                p.seek((now - 10.).max(start));
                            }
                            if ui
                                .add_sized(
                                    [76., ui.spacing().interact_size.y],
                                    Button::new("+10 s"),
                                )
                                .clicked()
                            {
                                p.seek((now + 10.).min(end));
                            }
                            if ui.button("Go live").clicked() {
                                p.seek(end);
                                p.send(&["set", "pause", "no"]);
                            }
                        });
                    } else {
                        ui.weak("Start a stream that supports seeking to use the buffer.");
                    }
                    divider(ui);
                    ui.strong("Keyboard shortcuts");
                    let before = self.shortcuts_map;
                    for (i, label) in [
                        "Play / pause",
                        "Mute",
                        "Fullscreen",
                        "Picture in picture",
                        "Go live",
                    ]
                    .iter()
                    .enumerate()
                    {
                        field_row(ui, label, |ui| {
                            ComboBox::from_id_salt(("keys", i))
                                .width(FIELD_WIDTH)
                                .selected_text(KEYS[self.shortcuts_map[i]].name())
                                .show_ui(ui, |ui| {
                                    for (n, key) in KEYS.iter().enumerate() {
                                        if ui
                                            .selectable_label(
                                                self.shortcuts_map[i] == n,
                                                key.name(),
                                            )
                                            .clicked()
                                        {
                                            if let Some(other) =
                                                self.shortcuts_map.iter().position(|v| *v == n)
                                            {
                                                self.shortcuts_map.swap(i, other);
                                            } else {
                                                self.shortcuts_map[i] = n;
                                            }
                                        }
                                    }
                                });
                        });
                    }
                    ui.weak("← →  Seek      ↑ ↓  Volume      Esc  Exit fullscreen");
                    if ui.small_button("Reset shortcuts").clicked() {
                        self.shortcuts_map = DEFAULT_KEYS;
                    }
                    if before != self.shortcuts_map {
                        self.save_config();
                    }
                }
                Section::Iptv => self.iptv_settings(ui),
                Section::Appearance => {
                    self.themes(ui);
                    self.ambient_settings(ui);
                }
                Section::About => {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(56.), Sense::hover());
                        style::logo(ui, r);
                        ui.vertical(|ui| {
                            ui.heading("SportsHub");
                            ui.weak(format!("Version {}", env!("CARGO_PKG_VERSION")));
                        });
                    });
                    ui.hyperlink_to("© 2026 @Ramiirio", "https://x.com/Ramiirio");
                    ui.collapsing("Font licenses", |ui| {
                        ui.label(include_str!("../assets/fonts/inter-OFL.txt"));
                        ui.label(include_str!("../assets/fonts/barlow-OFL.txt"));
                    });
                    divider(ui);
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Check for updates").clicked() {
                            self.upgrade = "Checking releases…".into();
                            let tx = self.tx.clone();
                            thread::spawn(move || {
                                let _ = tx.send(Msg::Upgrade(storage::check_release()));
                            });
                        }
                        ui.hyperlink_to(
                            "Releases",
                            "https://github.com/RaminAmiri/SportsHub/releases",
                        );
                    });
                    ui.label(&self.upgrade);
                }
                Section::Sports => unreachable!(),
            });
    }
}
const FIELD_WIDTH: f32 = 152.;
fn pair(ui: &mut Ui, value: &mut bool, labels: [&str; 2], width: f32, first: bool) {
    for option in [first, !first] {
        let label = labels[usize::from(option)];
        if ui
            .add_sized(
                [width, ui.spacing().interact_size.y],
                SelectableLabel::new(*value == option, label),
            )
            .clicked()
        {
            *value = option;
        }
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

fn setting_row(ui: &mut Ui, title: &str, detail: &str, control: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        let width = ui.available_width() - 136.;
        ui.vertical(|ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 4.;
            ui.label(RichText::new(title).size(16.).strong());
            if !detail.is_empty() {
                ui.weak(detail);
            }
        });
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
        if self.source.configured() {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(
                    accent,
                    if self.source.xtream {
                        "Xtream Codes"
                    } else {
                        "M3U playlist"
                    },
                );
                ui.label(format!("{} channels", self.channels.len()));
                ui.weak(&self.guide_status);
            });
            if !self.account.is_empty() {
                ui.small(&self.account);
            }
            ui.separator();
        }
        ui.add_enabled_ui(!self.loading, |ui| {
            let draft = &mut self.draft;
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
                            .add_sized([86., ui.spacing().interact_size.y], Button::new("Remove"))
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
        ui.add_space(6.);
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
            self.guide_status.clear();
            self.save_config();
        }
        divider(ui);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    !self.loading,
                    Button::new(RichText::new("Connect & save").strong().color(self.base()))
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
                self.draft.guide = playlist;
                self.draft.custom = xtream;
                self.connect(self.draft.clone());
            }
            if self.source.configured()
                && ui
                    .add_enabled(
                        !self.loading,
                        Button::new("Refresh now")
                            .min_size(vec2(132., ui.spacing().interact_size.y)),
                    )
                    .clicked()
            {
                self.sources();
            }
            if self.loading {
                ui.spinner();
            }
        });
        if !self.feedback.is_empty() {
            ui.label(&self.feedback);
        }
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

#[derive(Default, Clone)]
pub(super) struct StreamPref {
    quality: usize,
    language: String,
    network: String,
}
impl StreamPref {
    pub fn load(v: &Value) -> Self {
        Self {
            quality: v["quality"].as_u64().unwrap_or(0).min(5) as usize,
            network: v["network"].as_str().unwrap_or_default().into(),
            language: v["language"].as_str().unwrap_or_default().into(),
        }
    }
    pub fn saved(&self) -> Value {
        json!({"quality":self.quality,"network":self.network,"language":self.language})
    }
    pub fn score(&self, c: &Channel) -> i32 {
        let label = format!("{} {}", c.name, c.group).to_lowercase();
        let network = self.network.trim().to_lowercase();
        let language = self
            .language
            .split(',')
            .map(|s| s.trim().to_lowercase())
            .any(|s| !s.is_empty() && label.split(|c: char| !c.is_alphanumeric()).any(|t| t == s));
        let tier = variant(&c.name).1;
        let q = match tier {
            "4K" => 4,
            "FHD" => 3,
            "HD" => 2,
            "SD" => 1,
            _ => 0,
        };
        let quality = match self.quality {
            0 => q,
            1..=4 if q == 5 - self.quality as i32 => 6,
            1..=4 => q,
            _ => 0,
        };
        quality
            + 16 * i32::from(language)
            + 32 * i32::from(!network.is_empty() && label.contains(&network))
    }
}
#[test]
fn preferences_break_ties() {
    let mut prefs = StreamPref::default();
    let a = Channel {
        name: "FR ESPN HD".into(),
        ..Default::default()
    };
    let b = Channel {
        name: "EN ABC 4K".into(),
        ..Default::default()
    };
    assert!(prefs.score(&a) < prefs.score(&b));
    prefs.language = "fr".into();
    assert!(prefs.score(&a) > prefs.score(&b));
}

pub(super) const KEYS: [Key; 13] = [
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
