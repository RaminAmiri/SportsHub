use super::*;
pub(super) fn symbol(code: u32) -> RichText {
    RichText::new(char::from_u32(code).unwrap().to_string())
        .font(FontId::new(15., FontFamily::Name("Icons".into())))
}

impl App {
    pub fn tabs(&mut self, ui: &mut Ui) {
        let pages = [
            (Page::Watch, "Matches"),
            (Page::Table, "Standings"),
            (Page::Teams, "My Teams"),
            (Page::Guide, "Live TV"),
            (Page::Settings, "Settings"),
        ];
        ui.horizontal(|ui| {
            if ui.available_width() > 620. {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(26.), Sense::hover());
                style::logo(ui, r);
                ui.strong("SportsHub");
                ui.add_space(15.);
            }
            if ui.available_width() < 455. {
                ui.menu_button("☰  Menu", |ui| {
                    for (page, label) in pages {
                        if ui.selectable_label(self.page == page, label).clicked() {
                            self.go(page);
                            ui.close_menu()
                        }
                    }
                });
                ui.strong(
                    pages
                        .iter()
                        .find(|(p, _)| self.page == *p)
                        .map(|x| x.1)
                        .unwrap_or("Profile"),
                );
            } else {
                for (page, label) in pages {
                    if ui.selectable_label(self.page == page, label).clicked() {
                        self.go(page)
                    }
                }
            }
        });
        ui.separator();
    }
    pub fn window_strip(&mut self, ctx: &Context) {
        TopBottomPanel::top("window")
            .show_separator_line(false)
            .frame(Frame::NONE.inner_margin(Margin::symmetric(14, 4)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().button_padding = vec2(7., 2.);
                    ui.spacing_mut().item_spacing.x = 6.;
                    if ui
                        .add_enabled(
                            self.dialog.is_some() || !self.prev.is_empty(),
                            Button::new(symbol(0xe76b)).frame(false),
                        )
                        .on_hover_text("Back")
                        .clicked()
                    {
                        if self.dialog.take().is_none() {
                            if let Some(p) = self.prev.pop() {
                                self.next.push(self.page);
                                self.page = p;
                                if p == Page::Watch {
                                    self.request_scores(false)
                                }
                            }
                        }
                    }
                    if ui
                        .add_enabled(
                            !self.next.is_empty(),
                            Button::new(symbol(0xe76c)).frame(false),
                        )
                        .on_hover_text("Forward")
                        .clicked()
                    {
                        if let Some(p) = self.next.pop() {
                            self.prev.push(self.page);
                            self.page = p;
                            if p == Page::Watch {
                                self.request_scores(false)
                            }
                        }
                    }
                    if ui
                        .add(Button::new(symbol(0xe72c)).frame(false))
                        .on_hover_text("Refresh")
                        .clicked()
                    {
                        self.refresh();
                        self.sources();
                        if self.page == Page::Table {
                            self.load_table()
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        for (i, col) in [0xff605c, 0xffbd44, 0x36ce59].iter().enumerate() {
                            let (r, hit) = ui.allocate_exact_size(vec2(15., 21.), Sense::click());
                            ui.painter()
                                .circle_filled(r.center(), 5.5, style::rgb(*col));
                            if hit.clicked() {
                                ctx.send_viewport_cmd(match i {
                                    0 => ViewportCommand::Close,
                                    1 => ViewportCommand::Minimized(true),
                                    _ => ViewportCommand::Maximized(
                                        !ctx.input(|i| i.viewport().maximized.unwrap_or(false)),
                                    ),
                                })
                            }
                        }
                        if ui.available_width() > 65.
                            && ui
                                .add(Button::new(symbol(0xe77b)).frame(false))
                                .on_hover_text("Profile")
                                .clicked()
                        {
                            self.go(Page::Account)
                        }
                        let drag = ui.allocate_response(
                            vec2(ui.available_width(), 22.),
                            Sense::click_and_drag(),
                        );
                        if drag.drag_started() {
                            ctx.send_viewport_cmd(ViewportCommand::StartDrag)
                        }
                        if drag.double_clicked() {
                            ctx.send_viewport_cmd(ViewportCommand::Maximized(
                                !ctx.input(|i| i.viewport().maximized.unwrap_or(false)),
                            ))
                        }
                    });
                });
            });
    }
    pub fn account_page(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().show(ui, |ui| {
            ui.heading("Profile");
            ui.add_space(12.);
            glass::glass().fill(self.paper()).show(ui, |ui| {
                ui.set_width((ui.available_width() - 8.).min(660.));
                ui.heading(if self.source.configured() {
                    if self.source.xtream {
                        "Xtream Codes"
                    } else {
                        "M3U playlist"
                    }
                } else {
                    "Local profile"
                });
                ui.label(&self.account);
                ui.label(format!(
                    "{} followed teams    ·    {} channels",
                    self.fav.len(),
                    self.channels.len()
                ));
                ui.label(&self.guide_status);
                ui.horizontal_wrapped(|ui| {
                    for (page, name) in [
                        (Page::Teams, "My Teams"),
                        (Page::Guide, "Live TV"),
                        (Page::Settings, "Settings"),
                    ] {
                        if ui.button(name).clicked() {
                            self.go(page)
                        }
                    }
                });
            });
        });
    }
}
