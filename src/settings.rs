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

impl App {
    pub(super) fn settings(&mut self, ui: &mut Ui) {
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
                ui.spacing_mut().item_spacing.y = 4.;
                for (id, name, icon) in SECTIONS {
                    let selected = self.section == id;
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(nav.width(), 40.), Sense::click());
                    let p = ui.painter();
                    if selected || response.hovered() {
                        p.rect_filled(
                            rect,
                            7,
                            if selected {
                                self.paper()
                            } else {
                                Color32::from_white_alpha(9)
                            },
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
        ui.spacing_mut().item_spacing.y = 9.;
        if self.section == Section::Sports {
            self.sport_settings(ui);
            return;
        }
        ScrollArea::vertical()
            .id_salt(("settings", self.section))
            .auto_shrink([false, true])
            .show(ui, |ui| match self.section {
                Section::General => {
                    let mut hide = self.hide;
                    setting_row(
                        ui,
                        "Hide scores",
                        "Keep results hidden on match posters.",
                        |ui| {
                            ui.checkbox(&mut hide, "");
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
                        if ui.add_enabled(!busy, Button::new("Refresh")).clicked() {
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
                        if ui.button("Clear cache").clicked() {
                            let tx = self.tx.clone();
                            self.logos.clear();
                            thread::spawn(move || {
                                let _ = tx.send(Msg::CacheSize(storage::trim(&dir(), 0)));
                            });
                        }
                    });
                }
                Section::Playback => {
                    let mut hardware = self.hardware;
                    if ui.checkbox(&mut hardware, "Hardware decoding").changed() {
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
                            if ui.button("−10 s").clicked() {
                                p.seek((now - 10.).max(start));
                            }
                            if ui.button("+10 s").clicked() {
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
                    Grid::new("player-shortcuts")
                        .spacing([32., 10.])
                        .show(ui, |ui| {
                            for (key, action) in [
                                ("Space", "Play / pause"),
                                ("M", "Mute"),
                                ("F", "Fullscreen"),
                                ("P", "Picture in picture"),
                                ("←   →", "Seek"),
                                ("L", "Go live"),
                            ] {
                                ui.colored_label(self.accent(), key);
                                ui.label(action);
                                ui.end_row();
                            }
                        });
                }
                Section::Iptv => self.iptv_settings(ui),
                Section::Appearance => {
                    self.themes(ui);
                    divider(ui);
                    ui.strong("Window size");
                    ui.weak("SportsHub remembers the size and position of your window.");
                    if ui.button("Restore default size").clicked() {
                        ui.ctx()
                            .send_viewport_cmd(ViewportCommand::Maximized(false));
                        ui.ctx().send_viewport_cmd(ViewportCommand::InnerSize(
                            vec2(1250., 790.) / ui.ctx().zoom_factor(),
                        ));
                    }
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
fn divider(ui: &mut Ui) {
    ui.add_space(9.);
    ui.separator();
    ui.add_space(9.);
}

fn setting_row(ui: &mut Ui, title: &str, detail: &str, control: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        let width = ui.available_width() - 122.;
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
