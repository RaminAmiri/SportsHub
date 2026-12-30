use super::*;
use chrono::{Datelike, Months};

fn calendar_start(month: NaiveDate) -> NaiveDate {
    let first = month.with_day(1).unwrap();
    first - Days::days(first.weekday().num_days_from_monday() as i64)
}

fn calendar(
    ui: &mut Ui,
    date: Rect,
    selected: NaiveDate,
    now: NaiveDate,
    accent: Color32,
) -> Option<NaiveDate> {
    let hit = toolbar_button(ui, date.shrink2(vec2(38., 0.)), "Choose date");
    let id = hit.id.with("calendar");
    let month_id = id.with("month");
    if hit.clicked() {
        ui.memory_mut(|m| m.toggle_popup(id));
        ui.data_mut(|d| d.insert_temp(month_id, selected.with_day(1).unwrap()));
    }
    let open = ui.memory(|m| m.is_popup_open(id));
    let progress = ui.ctx().animate_bool_with_time(id.with("fade"), open, 0.14);
    let mut pick = None;
    popup::popup_below_widget(
        ui,
        id,
        &hit,
        popup::PopupCloseBehavior::CloseOnClickOutside,
        |ui| {
            ui.multiply_opacity(progress);
            ui.set_width(252.);
            ui.spacing_mut().item_spacing = vec2(2., 2.);
            let mut month = ui
                .data(|d| d.get_temp::<NaiveDate>(month_id))
                .unwrap_or(selected.with_day(1).unwrap());
            ui.horizontal(|ui| {
                if ui
                    .add_sized([34., 32.], Button::new("‹").frame(false))
                    .on_hover_text("Previous month")
                    .clicked()
                {
                    month = month - Months::new(1);
                }
                ui.add_sized(
                    [180., 32.],
                    Label::new(RichText::new(month.format("%B %Y").to_string()).strong()),
                );
                if ui
                    .add_sized([34., 32.], Button::new("›").frame(false))
                    .on_hover_text("Next month")
                    .clicked()
                {
                    month = month + Months::new(1);
                }
            });
            ui.data_mut(|d| d.insert_temp(month_id, month));
            ui.horizontal(|ui| {
                for day in ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"] {
                    ui.add_sized([34., 24.], Label::new(RichText::new(day).small().weak()));
                }
            });
            let start = calendar_start(month);
            for week in 0..6 {
                ui.horizontal(|ui| {
                    for col in 0..7 {
                        let day = start + Days::days(week * 7 + col);
                        let mut text = RichText::new(day.day().to_string());
                        if day == now {
                            text = text.color(accent).strong();
                        } else if day.month() != month.month() {
                            text = text.weak();
                        }
                        if ui
                            .add_sized(
                                [34., 30.],
                                Button::new(text)
                                    .corner_radius(15)
                                    .frame(day == selected)
                                    .selected(day == selected),
                            )
                            .clicked()
                        {
                            pick = Some(day);
                        }
                    }
                });
            }
            ui.separator();
            if ui
                .add_sized([250., 30.], Button::new("Today").frame(false))
                .clicked()
            {
                pick = Some(now);
            }
            if pick.is_some() {
                ui.memory_mut(|m| m.close_popup());
            }
        },
    );
    pick
}

#[test]
fn calendar_grid_covers_leap_day_and_year_boundary() {
    let date = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
    assert_eq!(calendar_start(date(2024, 2, 29)), date(2024, 1, 29));
    assert_eq!(calendar_start(date(2025, 1, 1)), date(2024, 12, 30));
}

impl App {
    pub fn window_strip(&mut self, ctx: &Context) {
        TopBottomPanel::top("window")
            .show_separator_line(false)
            .frame(Frame::NONE.inner_margin(Margin::symmetric(10, 3)))
            .show(ctx, |ui| {
                let wide = ui.available_width() >= 880.;
                let (bar, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 50.), Sense::hover());
                let frost =
                    ctx.animate_value_with_time(Id::new("strip-frost"), self.hero.collapse, 0.14);
                if frost > 0.001 {
                    let surface = bar.expand2(vec2(10., 3.));
                    ui.painter()
                        .rect_filled(surface, 0, self.base().gamma_multiply(0.66 * frost));
                    ui.painter().hline(
                        surface.x_range(),
                        surface.bottom() - 0.5,
                        Stroke::new(1_f32, self.ink().gamma_multiply(0.08 * frost)),
                    );
                }
                let c = pos2(
                    if wide {
                        bar.center().x
                    } else {
                        bar.left() + 132.
                    },
                    bar.center().y,
                );
                let nav = Rect::from_center_size(c, vec2(258., 38.));
                let p = ui.painter().clone();
                p.rect_filled(nav, 19, Color32::from_white_alpha(3));
                p.rect_stroke(
                    nav,
                    19,
                    Stroke::new(1_f32, Color32::from_white_alpha(7)),
                    StrokeKind::Inside,
                );
                let t = ctx.animate_value_with_time(
                    Id::new("main-tabs"),
                    self.page as usize as f32,
                    self.ambient.duration(0.29),
                );
                let slider = Rect::from_center_size(
                    c + vec2(84. * (t - 1.), 0.),
                    vec2(84. + 14. * (t - t.round()).abs(), 32.),
                );
                p.rect_filled(slider, 16, self.accent().gamma_multiply(0.19));
                p.rect_stroke(
                    slider,
                    16,
                    Stroke::new(1_f32, self.accent().gamma_multiply(0.31)),
                    StrokeKind::Inside,
                );
                let date_end = if wide && self.page == Page::Watch {
                    let rect = Rect::from_min_size(bar.min + vec2(4., 3.), vec2(302., 44.));
                    self.filters(
                        &mut ui.new_child(
                            UiBuilder::new()
                                .max_rect(rect)
                                .layout(Layout::top_down(Align::Min)),
                        ),
                    );
                    bar.left() + if self.date == today() { 238. } else { 306. }
                } else {
                    bar.left()
                };
                for (i, (page, label)) in [
                    (Page::Watch, "Matches"),
                    (Page::Teams, "My Teams"),
                    (Page::Settings, "Settings"),
                ]
                .into_iter()
                .enumerate()
                {
                    let active = page == self.page;
                    let r =
                        Rect::from_center_size(c + vec2(84. * (i as f32 - 1.), 0.), vec2(84., 32.));
                    let hit = toolbar_button(ui, r, label);
                    p.text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        label,
                        FontId::new(14., FontFamily::Name("Medium".into())),
                        style::mix(
                            Color32::from_gray(181),
                            self.ink(),
                            if hit.hovered() {
                                1.
                            } else {
                                (1. - (i as f32 - t).abs()).max(0.)
                            },
                        ),
                    );
                    if hit.on_hover_cursor(CursorIcon::PointingHand).clicked() && !active {
                        if self.section == Section::Iptv
                            && !self.saving_source
                            && self.source.configured()
                        {
                            self.reset_editor();
                        }
                        self.page = page;
                        self.hero = Default::default();
                        self.featured_colors = None;
                        if page != Page::Settings
                            && (self.selection.dirty
                                || (self.date != today()
                                    || (page == Page::Teams && !self.fav.is_empty())))
                        {
                            self.selection.dirty = false;
                            self.request_scores(false);
                        }
                        self.reveal = false;
                        self.browser.reset();
                    }
                }
                for (i, col) in [0xff605c, 0xffbd44, 0x36ce59].iter().enumerate() {
                    let r = Rect::from_center_size(
                        pos2(bar.right() - 10. - i as f32 * 21., c.y),
                        vec2(20., 30.),
                    );
                    let hit = ui.interact(r, ui.id().with(("window", i)), Sense::click());
                    let hover =
                        ctx.animate_bool_with_time(hit.id.with("glow"), hit.hovered(), 0.14);
                    let color = style::rgb(*col);
                    p.circle_filled(r.center(), 9., color.gamma_multiply(0.16 * hover));
                    p.circle_filled(
                        r.center(),
                        if hit.is_pointer_button_down_on() {
                            4.8
                        } else {
                            5.5 + hover
                        },
                        color,
                    );
                    if hit.clicked() {
                        ctx.send_viewport_cmd(match i {
                            0 => ViewportCommand::Close,
                            1 => ViewportCommand::Minimized(true),
                            _ => ViewportCommand::Fullscreen(
                                !ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)),
                            ),
                        })
                    }
                }
                for (i, (a, b)) in [(date_end, nav.left()), (nav.right(), bar.right() - 65.)]
                    .into_iter()
                    .enumerate()
                {
                    if b <= a {
                        continue;
                    }
                    let drag = ui.interact(
                        Rect::from_min_max(pos2(a, bar.top()), pos2(b, bar.bottom())),
                        ui.id().with(("drag", i)),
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
                }
            });
    }
}

fn toolbar_button(ui: &mut Ui, r: Rect, name: &str) -> Response {
    let hit = ui
        .interact(r, ui.id().with(name), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    hit.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, name));
    let glow = ui.ctx().animate_bool_with_time(
        hit.id.with("hover"),
        hit.hovered() || hit.has_focus(),
        0.12,
    );
    if glow > 0. {
        ui.painter().rect_filled(
            r.shrink(3.),
            16,
            ui.visuals().hyperlink_color.gamma_multiply(
                glow * if hit.is_pointer_button_down_on() {
                    0.24
                } else {
                    0.12
                },
            ),
        );
    }
    hit
}

fn toolbar_icon(p: &Painter, c: Pos2, tv: bool, color: Color32) {
    let stroke = Stroke::new(1.6_f32, color);
    let size = if tv { vec2(17., 12.) } else { vec2(15., 14.) };
    let body = Rect::from_center_size(c + vec2(0., if tv { -1. } else { 1. }), size);
    p.rect_stroke(body, 3, stroke, StrokeKind::Middle);
    if tv {
        p.hline(c.x - 4. ..=c.x + 4., c.y + 8., stroke);
    } else {
        p.hline(body.x_range(), c.y - 1., stroke);
        for x in [-4., 4.] {
            p.vline(c.x + x, c.y - 8. ..=c.y - 4., stroke);
        }
        p.circle_filled(c + vec2(-3., 3.), 1.4, color);
    }
}

impl App {
    pub(super) fn filters(&mut self, ui: &mut Ui) {
        let now = today();
        let current = self.date == now;
        let accent = self.accent();

        let available = ui.available_width();
        let compact = available < 360.;

        let width = if compact { 180. } else { 202. };

        let (row, _) = ui.allocate_exact_size(vec2(available, 44.), Sense::hover());
        let pill = |x: f32, w: f32| {
            Rect::from_center_size(pos2(row.left() + x + w / 2., row.center().y), vec2(w, 38.))
        };
        let p = ui.painter().clone();
        let date = pill(0., width);
        p.rect_filled(date, 19, Color32::from_white_alpha(3));
        p.rect_stroke(
            date,
            19,
            Stroke::new(1_f32, Color32::from_white_alpha(7)),
            StrokeKind::Inside,
        );
        let mut next = calendar(ui, date, self.date, now, accent).unwrap_or(self.date);
        for (dir, hint) in [(-1., "Previous day"), (1., "Next day")] {
            let c = date.center() + vec2(dir * (width / 2. - 19.), 0.);
            let hit = toolbar_button(ui, Rect::from_center_size(c, Vec2::splat(38.)), hint);
            if hit.on_hover_text(hint).clicked() {
                next += Days::days(dir as i64);
            }
            p.add(Shape::line(
                vec![
                    c + vec2(-dir * 2., -4.5),
                    c + vec2(dir * 2.5, 0.),
                    c + vec2(-dir * 2., 4.5),
                ],
                Stroke::new(1.9_f32, self.ink()),
            ));
        }
        let mut center = date.center();
        if let Some((start, dir)) = ui.data(|d| d.get_temp::<(f64, f32)>(Id::new("date-motion"))) {
            let left = 1. - ((ui.input(|i| i.time) - start) / 0.2).clamp(0., 1.) as f32;
            center.x += dir * 5. * left * left;
            if left > 0. {
                ui.ctx().request_repaint();
            }
        }
        let text = self.date.format("%a, %d %b").to_string();
        let galley = p.layout_no_wrap(text, FontId::proportional(15.), self.ink());
        toolbar_icon(
            &p,
            center - vec2(galley.size().x / 2. + 5., 0.),
            false,
            accent,
        );
        p.galley(
            center + vec2(13., 0.) - galley.size() / 2.,
            galley,
            self.ink(),
        );
        let mut x = width + 10.;
        if !current {
            let reset = pill(x, 62.);
            if toolbar_button(ui, reset, "Today").clicked() {
                next = now;
            }
            p.text(
                reset.center(),
                Align2::CENTER_CENTER,
                "Today",
                FontId::proportional(14.),
                accent,
            );
            x += 70.;
        }
        if next != self.date {
            let direction = if next > self.date { 1_f32 } else { -1. };
            let time = ui.input(|i| i.time);
            ui.ctx()
                .data_mut(|d| d.insert_temp(Id::new("date-motion"), (time, direction)));
            self.date = next;
            self.refresh();
        }
        let status = if x + 18. <= available {
            pill(x, 18.)
        } else {
            // Keep the date arrows unobstructed even below the minimum window width.
            ui.allocate_exact_size(vec2(18., 18.), Sense::hover()).0
        };
        if self.busy {
            ui.put(
                Rect::from_center_size(status.center(), Vec2::splat(16.)),
                Spinner::new().size(14.),
            );
        } else if self.status.contains("unavailable") {
            p.circle_filled(status.center(), 8., self.paper());
            p.text(
                status.center(),
                Align2::CENTER_CENTER,
                "!",
                FontId::proportional(12.),
                accent,
            );
            ui.interact(status, ui.id().with("guide-status"), Sense::hover())
                .on_hover_text(&self.status);
        }
    }
}
