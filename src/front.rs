use super::*;
pub(super) fn symbol(code: u32) -> RichText {
    RichText::new(char::from_u32(code).unwrap().to_string())
        .font(FontId::new(15., FontFamily::Name("Icons".into())))
}

impl App {
    pub fn window_strip(&mut self, ctx: &Context) {
        TopBottomPanel::top("window")
            .show_separator_line(false)
            .frame(Frame::NONE.inner_margin(Margin::symmetric(10, 3)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().button_padding = vec2(7., 2.);
                    ui.spacing_mut().item_spacing.x = 6.;

                    for (page, label) in [(Page::Watch, "Matches"), (Page::Settings, "Settings")] {
                        let active = page == self.page;
                        let (r, hit) = ui.allocate_exact_size(vec2(70., 31.), Sense::click());
                        let color = if active || hit.hovered() {
                            self.ink()
                        } else {
                            Color32::from_gray(170)
                        };
                        ui.painter().text(
                            r.center(),
                            Align2::CENTER_CENTER,
                            label,
                            FontId::proportional(15.),
                            color,
                        );
                        if active {
                            ui.painter().line_segment(
                                [
                                    r.left_bottom() + vec2(6., 0.),
                                    r.right_bottom() - vec2(6., 0.),
                                ],
                                Stroke::new(2f32, self.ink()),
                            );
                        }
                        if hit.on_hover_cursor(CursorIcon::PointingHand).clicked() && !active {
                            self.page = page;
                            if page == Page::Watch && self.selection.dirty {
                                self.selection.dirty = false;
                                self.request_scores(false);
                            }
                            self.reveal = false;
                            self.search.clear();
                        }
                    }
                    if self.page == Page::Watch
                        && ui
                            .add(Button::new(symbol(0xe72c)).frame(false))
                            .on_hover_text("Refresh")
                            .clicked()
                    {
                        self.refresh();
                        self.sources();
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
}
