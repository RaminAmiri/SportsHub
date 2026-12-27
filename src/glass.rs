use super::*;

pub(super) fn glass() -> Frame {
    Frame::NONE
        .inner_margin(12)
        .corner_radius(22)
        .fill(Color32::from_rgba_unmultiplied(31, 49, 68, 140))
        .stroke(Stroke::new(1_f32, Color32::from_white_alpha(36)))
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
        let width = ui.available_width();
        let pages = [
            (Page::Home, "Home"),
            (Page::Teams, "My Teams"),
            (Page::Table, "Standings"),
            (Page::Guide, "Live TV"),
            (Page::Settings, "Settings"),
        ];
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(36.), Sense::hover());
            style::logo(ui, r);
            ui.label(RichText::new("SportsHub").size(22.).strong());
            if width < 760. {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let current = pages.iter().find(|v| v.0 == self.page).unwrap().1;
                    ui.menu_button(format!("{current}  ›"), |ui| {
                        for (p, label) in pages {
                            if ui.selectable_label(p == self.page, label).clicked() {
                                self.go(p);
                                ui.close_menu();
                            }
                        }
                    });
                });
            } else {
                ui.add_space(((width - 525.) * 0.5 - 167.).max(4.));
                glass()
                    .inner_margin(4)
                    .fill(self.paper().gamma_multiply(0.60))
                    .corner_radius(26)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 3.;
                            for (page, title) in pages {
                                let on = self.page == page;
                                let btn =
                                    Button::new(RichText::new(title).size(15.).color(if on {
                                        self.paper()
                                    } else {
                                        self.ink()
                                    }))
                                    .corner_radius(22)
                                    .min_size(vec2(76., 36.))
                                    .fill(if on {
                                        self.ink()
                                    } else {
                                        Color32::TRANSPARENT
                                    });
                                if ui.add(btn).clicked() {
                                    self.go(page)
                                }
                            }
                        });
                    });
            }
        });
        ui.add_space(if width > 750. { 12. } else { 3. });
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
        let wide = ui.available_width() > 745.;
        let width = ui.available_width();
        let side = if wide {
            (width * 0.34).clamp(300., 470.)
        } else {
            0.
        };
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
                    "Match spotlight"
                })
                .size(24.)
                .strong()
                .color(self.ink()),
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
            let h = if wide {
                292.
            } else if width < 500. {
                213.
            } else {
                260.
            };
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
                    let colors = self.colors();
                    let (bg, fg, badge, accent) = match self.theme {
                        0 => (colors[2], style::rgb(0x241708), colors[3], Color32::BLACK),
                        1 => (colors[1], style::rgb(0x20220E), colors[0], colors[3]),
                        2 => (colors[2], colors[3], colors[3], colors[0]),
                        3 => (colors[2], Color32::WHITE, colors[3], Color32::WHITE),
                        _ => (colors[2], Color32::WHITE, colors[3], Color32::BLACK),
                    };
                    glass().inner_margin(16).fill(bg).show(ui, |ui| {
                        ui.set_width(side - 34.);
                        ui.set_min_height(h - 34.);
                        ui.visuals_mut().override_text_color = Some(fg);
                        ui.visuals_mut().widgets.inactive.weak_bg_fill = fg.gamma_multiply(0.09);
                        ui.visuals_mut().widgets.hovered.weak_bg_fill = fg.gamma_multiply(0.17);
                        ui.horizontal(|ui| {
                            ui.strong(LEAGUES[g.l].0);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(g.start.format("%a, %b %d").to_string());
                            });
                        });
                        ui.label(RichText::new(g.start.format("%H:%M").to_string()).size(54.));
                        ui.add(
                            Label::new(if g.venue.is_empty() {
                                "Local start time"
                            } else {
                                &g.venue
                            })
                            .truncate(),
                        );
                        ui.spacing_mut().item_spacing.y = 6.;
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
                                    .add(
                                        Button::new(RichText::new("Watch  ›").color(accent))
                                            .fill(badge),
                                    )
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
