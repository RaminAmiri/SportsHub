use super::*;

pub(super) fn glass() -> Frame {
    Frame::NONE
        .inner_margin(12)
        .corner_radius(22)
        .fill(Color32::from_rgba_unmultiplied(31, 49, 68, 140))
        .stroke(Stroke::new(1_f32, Color32::from_white_alpha(36)))
}

pub(super) fn backdrop(ctx: &Context) {
    let r = ctx.screen_rect();
    let p = ctx.layer_painter(LayerId::background());
    let mut mesh = Mesh::default();
    for j in 0..=16u32 {
        for i in 0..=24u32 {
            let x = i as f32 / 24.;
            let y = j as f32 / 16.;
            let glow = |cx: f32, cy: f32| (-6. * (x - cx).powi(2) - 5. * (y - cy).powi(2)).exp();
            let a = glow(0.08, 0.05);
            let b = glow(0.92, 0.32);
            mesh.colored_vertex(
                r.min + vec2(x * r.width(), y * r.height()),
                Color32::from_rgb(
                    (6. + a * 5. + b * 26.) as u8,
                    (11. + a * 49. + b * 13.) as u8,
                    (20. + a * 48. + b * 48.) as u8,
                ),
            );
            if i > 0 && j > 0 {
                let n = j * 25 + i;
                mesh.add_triangle(n - 26, n - 25, n);
                mesh.add_triangle(n - 26, n, n - 1);
            }
        }
    }
    p.add(Shape::mesh(mesh));
}

fn ordered<'a>(games: &'a [Game], fav: &HashSet<String>, date: NaiveDate) -> Vec<&'a Game> {
    let now = Local::now();
    let mut list: Vec<_> = games
        .iter()
        .filter_map(|g| {
            let followed = [&g.a, &g.b].iter().any(|t| fav.contains(&key(g.l, t)));
            let day = (g.day() - date).num_days();
            let rank = sportshub::fixture_rank(
                g.state,
                g.start.timestamp_millis(),
                now.timestamp_millis(),
                1,
            );
            if date == now.date_naive() {
                if rank < 0 || (!followed && !(0..=2).contains(&day) && g.state != 1) {
                    return None;
                }
            } else if day != 0 {
                return None;
            }
            Some(((!followed, g.state != 1, g.start), g))
        })
        .collect();
    list.sort_by_key(|v| v.0);
    list.into_iter().map(|v| v.1).collect()
}

impl App {
    pub(super) fn navigation(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(31., 38.), Sense::hover());
            for (i, h) in [11., 23., 16.].into_iter().enumerate() {
                ui.painter().rect_filled(
                    Rect::from_center_size(r.center() + vec2(i as f32 * 8. - 8., 0.), vec2(5., h)),
                    3,
                    M,
                );
            }
            ui.label(RichText::new("SportsHub").size(23.).strong());
            ui.add_space(12.);
            glass().inner_margin(4).corner_radius(26).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.;
                    for (p, label) in [
                        (Page::Home, "Home"),
                        (Page::Teams, "My Teams"),
                        (Page::Table, "Standings"),
                        (Page::Guide, "Live TV"),
                        (Page::Settings, "Settings"),
                    ] {
                        let on = self.page == p;
                        let t =
                            ui.ctx()
                                .animate_bool_with_time(Id::new(("nav", p as u8)), on, 0.18);
                        if ui
                            .add(
                                Button::new(RichText::new(label).strong().color(if t > 0.55 {
                                    BG
                                } else {
                                    Color32::WHITE
                                }))
                                .corner_radius(19)
                                .fill(M.gamma_multiply(t))
                                .min_size(vec2(0., 34.)),
                            )
                            .clicked()
                        {
                            self.go(p)
                        }
                    }
                });
            });
        });
        ui.add_space(6.);
    }
    pub(super) fn spotlight(&mut self, ui: &mut Ui, games: &[Game]) {
        let list = ordered(games, &self.fav, self.date);
        if list.is_empty() {
            return;
        }
        let id = ui
            .id()
            .with(("spotlight", self.date, self.filter, self.page as u8));
        let index = ui.data(|d| d.get_temp::<usize>(id)).unwrap_or(0) % list.len();
        let g = list[index];
        let wide = ui.available_width() > 880.;
        let width = ui.available_width();
        let side = if wide { (width * 0.29).min(390.) } else { 0. };
        let w = if wide {
            width - side - ui.spacing().item_spacing.x
        } else {
            width
        };
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(if self.favorite(g) {
                    "★   My teams"
                } else {
                    "Spotlight"
                })
                .size(19.)
                .strong()
                .color(M),
            );
            if list.len() > 1 {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    for (label, offset) in [("›", 1), ("‹", list.len() - 1)] {
                        if ui.small_button(label).clicked() {
                            ui.data_mut(|d| d.insert_temp(id, (index + offset) % list.len()));
                        }
                    }
                    ui.small(format!("{} / {}", index + 1, list.len()));
                });
            }
        });
        ui.horizontal_top(|ui| {
            let pos = ui.next_widget_position();
            let h = 266.;
            ui.allocate_ui_with_layout(vec2(w, h), Layout::top_down(Align::Min), |ui| {
                self.poster(ui, g, w, h, true);
            });
            let click = ui.interact(Rect::from_min_size(pos, vec2(w, h)), id, Sense::click());
            let hold = click.is_pointer_button_down_on()
                && ui.input(|i| {
                    !i.pointer.is_decidedly_dragging()
                        && i.pointer
                            .press_start_time()
                            .is_some_and(|s| i.time - s > 0.55)
                });
            if click.is_pointer_button_down_on() {
                ui.ctx().request_repaint();
            }
            if hold || click.clicked() || click.secondary_clicked() {
                self.open(g, hold || click.secondary_clicked())
            }
            if wide {
                ui.allocate_ui_with_layout(vec2(side, h), Layout::top_down(Align::Min), |ui| {
                    glass().show(ui, |ui| {
                        ui.set_width(side - 26.);
                        ui.set_min_height(h - 26.);
                        ui.label(RichText::new("Match centre").strong().size(19.));
                        ui.colored_label(M, LEAGUES[g.l].0);
                        ui.label(
                            RichText::new(g.start.format("%a, %d %b   ·   %H:%M").to_string())
                                .size(16.),
                        );
                        ui.add(
                            Label::new(if g.venue.is_empty() {
                                "Venue to be confirmed"
                            } else {
                                &g.venue
                            })
                            .truncate(),
                        );
                        ui.separator();
                        for team in [&g.a, &g.b] {
                            ui.horizontal(|ui| {
                                let k = key(g.l, team);
                                let on = self.fav.contains(&k);
                                if ui
                                    .selectable_label(on, if on { "★" } else { "☆" })
                                    .on_hover_text(if on { "Unfollow" } else { "Follow team" })
                                    .clicked()
                                {
                                    self.follow(k)
                                }
                                ui.add(Label::new(RichText::new(&team.name).strong()).truncate());
                            });
                        }
                        ui.horizontal(|ui| {
                            if ui.button("Details").clicked() {
                                self.stats = Value::Null;
                                self.summary_request = None;
                                self.tab = Default::default();
                                self.search.clear();
                                self.dialog = Some((g.clone(), false));
                            }
                            if g.action(false) != 0
                                && ui
                                    .add(Button::new(RichText::new("Watch").color(BG)).fill(M))
                                    .clicked()
                            {
                                self.open(g, false)
                            }
                        });
                    })
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(days: i64, id: &str) -> Game {
        Game {
            l: 0,
            id: id.into(),
            a: Team {
                id: id.into(),
                ..Default::default()
            },
            b: Team::default(),
            start: Local::now() + Days::days(days),
            state: 0,
            status: String::new(),
            venue: String::new(),
            networks: vec![],
        }
    }
    #[test]
    fn favorite_beats_nearer_game() {
        let games = [fixture(1, "1"), fixture(30, "2"), fixture(40, "3")];
        let fav = HashSet::from([key(0, &games[1].a)]);
        let result = ordered(&games, &fav, today());
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].id, "2");
    }
    #[test]
    fn selected_day_does_not_show_unrelated_favorites() {
        let games = [fixture(1, "1"), fixture(30, "2")];
        let fav = HashSet::from([key(0, &games[1].a)]);
        let result = ordered(&games, &fav, games[0].day());
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].id, "1");
    }
}
