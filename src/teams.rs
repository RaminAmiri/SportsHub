use super::*;

#[derive(Default)]
pub(super) struct Teams {
    pub(super) known: HashMap<String, Team>,
    pending: HashSet<usize>,
    loaded: HashSet<usize>,
    draft: Option<HashSet<String>>,
    sport: &'static str,
    deadline: Option<Instant>,
    inflight: HashSet<Search>,
    hits: HashMap<Search, Vec<String>>,
    failed: Option<Search>,
    pub(super) query: String,
    selected_only: bool,
    filter: Option<String>,
    pub(super) owners: Vec<String>,
}

fn roster(v: &Value) -> Vec<Team> {
    list(&v["sports"])
        .flat_map(|sport| list(&sport["leagues"]))
        .flat_map(|league| list(&league["teams"]))
        .chain(list(&v["teams"]))
        .map(team)
        .filter(|t| !t.id.is_empty() && !t.name.is_empty())
        .collect()
}

impl Teams {
    pub(super) fn filter_for(&self, page: Page) -> Option<&str> {
        if page == Page::Teams {
            self.filter.as_deref()
        } else {
            None
        }
    }
    pub(super) fn load(p: &Value) -> Self {
        let mut state = Self::default();
        if let Some(info) = p["team_info"].as_object() {
            for (k, v) in info {
                if k.split_once(':').is_some_and(|(l, id)| {
                    l.parse::<usize>().is_ok_and(|i| i < LEAGUES.len()) && !id.is_empty()
                }) {
                    state.known.insert(k.clone(), team(v));
                }
            }
        }
        state
    }
    pub(super) fn saved(&self, fav: &HashSet<String>) -> Value {
        let mut v = json!({});
        for k in fav {
            if let Some(t) = self.known.get(k) {
                v[k] = json!({"team":{"id":t.id,"displayName":t.name,"abbreviation":t.code,"logo":t.logo}});
            }
        }
        v
    }
    pub(super) fn receive(&mut self, l: usize, clubs: Vec<Team>) {
        self.pending.remove(&l);
        if !clubs.is_empty() {
            self.loaded.insert(l);
        }
        for t in clubs {
            self.known.insert(key(l, &t), t);
        }
    }
    fn fetch(&mut self, l: usize, tx: Sender<Msg>) {
        if self.loaded.contains(&l) || !self.pending.insert(l) {
            return;
        }
        thread::spawn(move || {
            let url = format!(
                "https://site.api.espn.com/apis/site/v2/sports/{}/teams?limit=1000",
                LEAGUES[l].1
            );
            let file = cache(&url);
            let mut clubs = roster(&read_json(file.clone()));
            let fresh = fs::metadata(&file)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|m| m.elapsed().ok())
                .is_some_and(|age| age.as_secs() < 86400);
            if !fresh || clubs.is_empty() {
                if let Some(v) = data::json(&url) {
                    let new = roster(&v);
                    if !new.is_empty() {
                        let _ = storage::atomic(&file, v.to_string().as_bytes());
                        clubs = new;
                    }
                }
            }
            let _ = tx.send(Msg::Roster(l, clubs));
        });
    }
    fn club(&self, k: &str) -> Team {
        self.known.get(k).cloned().unwrap_or_else(|| Team {
            id: k.split_once(':').unwrap().1.to_owned(),
            name: format!(
                "{} · Team {}",
                LEAGUES[league(k)].0,
                k.split_once(':').unwrap().1
            ),
            ..Default::default()
        })
    }
}
fn league(k: &str) -> usize {
    k.split_once(':').unwrap().0.parse().unwrap()
}

// Football IDs identify the same club across league, cup and continental fixtures.
pub(super) fn owner<'a>(fav: &'a HashSet<String>, k: &str) -> Option<&'a String> {
    if let Some(exact) = fav.get(k) {
        return Some(exact);
    }
    if !LEAGUES[league(k)].1.starts_with("soccer/") {
        return None;
    }
    let id = k.split_once(':')?.1;
    fav.iter().find(|other| {
        other.split_once(':').is_some_and(|(_, v)| v == id)
            && LEAGUES[league(other)].1.starts_with("soccer/")
    })
}

fn featured(fav: &HashSet<String>, games: &[Game], teams: &Teams) -> (Vec<String>, Vec<Game>) {
    // The feed is chronological. A live fixture takes precedence even across midnight.
    let mut next = HashMap::new();
    for g in games.iter().filter(|g| g.state != 2) {
        for t in [&g.a, &g.b] {
            let k = key(g.l, t);
            if let Some(k) = owner(fav, &k) {
                let current = next.entry(k).or_insert(g);
                if (g.state != 1, g.start) < (current.state != 1, current.start) {
                    *current = g;
                }
            }
        }
    }
    let mut keys: Vec<_> = fav.iter().cloned().collect();
    keys.sort_by_key(|k| {
        (
            next.get(k).map_or(2, |g| if g.state == 1 { 0 } else { 1 }),
            next.get(k).map(|g| g.start),
            k.clone(),
        )
    });
    let slides = keys
        .iter()
        .map(|k| {
            if let Some(g) = next.get(k) {
                return (*g).clone();
            }
            // Display-only placeholder. Never insert this into the fixture list or playback queue.
            Game {
                l: league(k),
                id: String::new(),
                a: teams.club(k),
                b: Team::default(),
                start: Local::now(),
                state: -1,
                status: String::new(),
                venue: String::new(),
                networks: vec![],
            }
        })
        .collect();
    (keys, slides)
}

impl App {
    pub(super) fn open_teams(&mut self) {
        let state = &mut self.teams;
        state.draft = Some(self.fav.clone());
        state.query.clear();
        state.selected_only = false;
        state.failed = None;
        if state.sport.is_empty() {
            state.sport = "soccer";
        }
        state.browse(&self.tx);
    }
    fn team_badge(&mut self, ui: &Ui, t: &Team, at: Pos2, side: f32) {
        let pixels = physical_size(side, ui.ctx().pixels_per_point());
        if self
            .logos
            .get(&(t.logo.clone(), pixels))
            .is_some_and(Option::is_some)
        {
            self.logo(ui, t, at, side);
        } else {
            self.preload(&t.logo, pixels);
            ui.painter()
                .circle_filled(at, side * 0.5, self.accent().gamma_multiply(0.13));
            ui.painter().text(
                at,
                Align2::CENTER_CENTER,
                t.code.chars().take(3).collect::<String>(),
                FontId::proportional(10.),
                self.ink(),
            );
        }
    }
    fn team_filters(&mut self, ui: &mut Ui) {
        if self.fav.len() < 2 {
            self.teams.filter = None;
            return;
        }
        let mut keys: Vec<_> = self.fav.iter().cloned().collect();
        keys.sort_by_cached_key(|k| self.teams.club(k).name);
        ScrollArea::horizontal()
            .id_salt("team-filter")
            .max_height(42.)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(self.teams.filter.is_none(), "All teams")
                        .clicked()
                    {
                        self.teams.filter = None;
                    }
                    for k in keys {
                        let t = self.teams.club(&k);
                        let selected = self.teams.filter.as_ref() == Some(&k);
                        let text = ui.painter().layout_no_wrap(
                            t.name.clone(),
                            FontId::proportional(14.),
                            self.ink(),
                        );
                        let (r, hit) =
                            ui.allocate_exact_size(vec2(text.size().x + 52., 36.), Sense::click());
                        if ui.is_rect_visible(r) {
                            ui.painter().rect_filled(
                                r,
                                18,
                                if selected {
                                    self.accent().gamma_multiply(0.20)
                                } else {
                                    Color32::from_white_alpha(if hit.hovered() { 18 } else { 6 })
                                },
                            );
                            self.team_badge(ui, &t, r.left_center() + vec2(20., 0.), 23.);
                            ui.painter().galley(
                                r.left_center() + vec2(38., -text.size().y / 2.),
                                text,
                                self.ink(),
                            );
                        }
                        if hit.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            self.teams.filter = (!selected).then_some(k);
                        }
                    }
                });
            });
    }
    pub(super) fn my_teams(&mut self, ui: &mut Ui) {
        style::form_spacing(ui);
        let now = today();
        if self.teams.draft.is_some() {
            self.team_editor(ui.ctx());
        }
        if self
            .teams
            .filter
            .as_ref()
            .is_some_and(|k| !self.fav.contains(k))
        {
            self.teams.filter = None;
        }
        self.featured_colors = None;
        ui.horizontal(|ui| {
            ui.heading("My Teams");
            ui.weak(self.fav.len().to_string());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .button(if self.fav.is_empty() {
                        "+ Add teams"
                    } else {
                        "Edit teams"
                    })
                    .clicked()
                {
                    self.open_teams();
                }
            });
        });
        if self
            .hero
            .missing
            .is_some_and(|t| t.elapsed() < Duration::from_secs(4))
        {
            ui.weak("No matching stream found. Check your playlist and guide in Settings.");
        }
        let mut games: Vec<_> = self
            .games
            .iter()
            .filter(|g| {
                self.favorite(g)
                    && (g.state == 1
                        || (g.state == 0 && g.day() >= now)
                        || (g.state == 2 && g.day() == now))
            })
            .cloned()
            .collect();
        let (owners, slides) = featured(&self.fav, &games, &self.teams);
        self.teams.owners = owners;
        ScrollArea::vertical()
            .id_salt("team-feed")
            .auto_shrink(false)
            .show(ui, |ui| {
                if self.fav.is_empty() {
                    ui.add_space(ui.available_height() * 0.2);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("★").size(36.).color(self.accent()));
                        ui.heading("Follow your teams");
                        ui.weak("See live scores and upcoming matches in one place.");
                        ui.add_space(6.);
                        if ui.button("Choose teams").clicked() {
                            self.open_teams();
                        }
                    });
                    return;
                }
                self.match_banner(ui, &slides);
                self.team_filters(ui);
                if let Some(filter) = &self.teams.filter {
                    games.retain(|g| {
                        [&g.a, &g.b]
                            .iter()
                            .any(|t| owner(&self.fav, &key(g.l, t)) == Some(filter))
                    });
                }
                self.shelf(
                    ui,
                    "Live now",
                    None,
                    games.iter().filter(|g| g.state == 1).collect(),
                );
                self.shelf(
                    ui,
                    "Later today",
                    None,
                    games
                        .iter()
                        .filter(|g| g.state == 0 && g.day() == now)
                        .collect(),
                );
                self.shelf(
                    ui,
                    "Tomorrow",
                    None,
                    games
                        .iter()
                        .filter(|g| g.state == 0 && g.day() == now + Days::days(1))
                        .collect(),
                );
                let upcoming: Vec<_> = games
                    .iter()
                    .filter(|g| g.state == 0 && g.day() > now + Days::days(1))
                    .collect();
                if upcoming
                    .first()
                    .is_some_and(|first| upcoming.iter().any(|g| g.l != first.l))
                {
                    self.shelf(ui, "Next games", None, upcoming);
                }
                for (l, row) in self.selection.league_rows(&games) {
                    self.shelf(ui, LEAGUES[l].0, Some(l), row);
                }
                if games.is_empty() && !self.busy && ui.button("Refresh schedules").clicked() {
                    self.refresh();
                }
            });
    }
    fn team_editor(&mut self, ctx: &Context) {
        let mut draft = self.teams.draft.take().unwrap();
        let mut done = false;
        let mut cancel = false;
        let accent = self.accent();
        let modal = Modal::new(Id::new("team-editor"))
            .backdrop_color(Color32::from_black_alpha(123))
            .frame(
                Frame::NONE
                    .corner_radius(22)
                    .inner_margin(18)
                    .fill(style::mix(self.paper(), style::rgb(0x10141e), 0.62).gamma_multiply(0.90))
                    .stroke(Stroke::new(1_f32, Color32::from_white_alpha(47)))
                    .shadow(epaint::Shadow {
                        offset: [0, 12],
                        blur: 38,
                        spread: 0,
                        color: Color32::from_black_alpha(95),
                    }),
            )
            .show(ctx, |ui| {
                style::form_spacing(ui);
                style::glass_controls(ui);
                let w = (ctx.screen_rect().width() - 66.).min(568.);
                ui.set_width(w);
                let top = ui.cursor().min;
                let panel = ui.painter().add(Shape::Noop);
                ui.horizontal(|ui| {
                    ui.heading("Edit teams");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        done = ui
                            .add_sized(
                                [72., 34.],
                                Button::new(RichText::new("Done").color(Color32::BLACK).strong())
                                    .fill(accent)
                                    .corner_radius(17),
                            )
                            .clicked();
                        cancel = ui.add(Button::new("Cancel").frame(false)).clicked();
                    });
                });
                ui.add_space(3.);
                let state = &mut self.teams;
                let old = (state.sport, state.selected_only);
                let name = selection::SPORTS
                    .iter()
                    .find(|s| s.1 == state.sport)
                    .unwrap()
                    .0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().interact_size.y = 36.;
                    ComboBox::from_id_salt("team-sport")
                        .width(w - 126.)
                        .truncate()
                        .selected_text(RichText::new(name).strong())
                        .height(270.)
                        .show_ui(ui, |ui| {
                            for &(label, id) in selection::SPORTS {
                                if matches!(id, "mma" | "tennis") {
                                    continue;
                                }
                                if ui.selectable_value(&mut state.sport, id, label).clicked() {
                                    state.selected_only = false;
                                }
                            }
                        });
                    let active = state.selected_only;
                    let saved = Button::new(
                        RichText::new(format!("★  Saved  {}", draft.len())).color(if active {
                            accent
                        } else {
                            Color32::WHITE
                        }),
                    )
                    .fill(if active {
                        accent.gamma_multiply(0.17)
                    } else {
                        Color32::from_white_alpha(7)
                    })
                    .stroke(Stroke::new(
                        1_f32,
                        if active {
                            accent.gamma_multiply(0.5)
                        } else {
                            Color32::from_white_alpha(16)
                        },
                    ))
                    .corner_radius(18);
                    if ui
                        .add_sized([116., 36.], saved)
                        .on_hover_text("View saved teams across all sports")
                        .clicked()
                    {
                        state.selected_only = !active;
                    }
                });
                let switched = old != (state.sport, state.selected_only);
                if switched {
                    state.query.clear();
                    if !state.selected_only {
                        state.browse(&self.tx);
                    }
                }
                let mut clear = false;
                let field = Frame::NONE
                    .corner_radius(12)
                    .fill(Color32::from_black_alpha(72))
                    .stroke(Stroke::new(1_f32, Color32::from_white_alpha(25)))
                    .inner_margin(Margin::symmetric(12, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.set_width(w - 26.);
                            let (icon, _) = ui.allocate_exact_size(vec2(17., 28.), Sense::hover());
                            let p = ui.painter();
                            let c = icon.center() - vec2(2., 2.);
                            let stroke = Stroke::new(1.6_f32, Color32::from_gray(196));
                            p.circle_stroke(c, 5.6, stroke);
                            p.line_segment([c + vec2(4., 4.), c + vec2(9., 9.)], stroke);
                            let hint = if state.selected_only {
                                "Search saved teams".into()
                            } else {
                                format!("Search {} teams", name.to_lowercase())
                            };
                            let field = ui.add(
                                TextEdit::singleline(&mut state.query)
                                    .frame(false)
                                    .hint_text(hint)
                                    .char_limit(90)
                                    .desired_width(w - 91.),
                            );
                            if !state.query.is_empty() {
                                clear = ui
                                    .add(Button::new("×").frame(false))
                                    .on_hover_text("Clear search")
                                    .clicked();
                            }
                            field
                        })
                        .inner
                    })
                    .inner;
                if clear {
                    state.query.clear();
                }
                if clear || switched {
                    field.request_focus();
                }
                if field.changed() || switched || clear {
                    state.deadline = Some(Instant::now() + Duration::from_millis(320));
                    state.failed = None;
                }
                let q = state.query.trim().to_lowercase();
                let loading = state.search(ctx, &self.tx, &q)
                    || (!state.selected_only
                        && state.pending.iter().any(|&l| sport(l) == state.sport));
                let keys = state.rows(&q, &draft);
                let failed = state.failed.as_ref() == Some(&(state.sport, q.clone()))
                    && !state.selected_only;
                ui.horizontal(|ui| {
                    let label = if state.selected_only {
                        "Saved teams"
                    } else if q.is_empty() {
                        "Browse teams"
                    } else {
                        "Results"
                    };
                    ui.label(
                        RichText::new(label)
                            .size(13.)
                            .color(Color32::from_gray(195)),
                    );
                    ui.colored_label(accent, keys.len().to_string());
                    if loading {
                        ui.add(Spinner::new().size(14.).color(accent));
                    } else if failed {
                        ui.weak("Local only");
                        if ui.small_button("Retry").clicked() {
                            state.failed = None;
                        }
                    }
                });
                let height = (ctx.screen_rect().height() - 248.).clamp(64., 404.);
                let mut list = ScrollArea::vertical()
                    .min_scrolled_height(height)
                    .id_salt(("roster", state.sport, state.selected_only))
                    .max_height(height)
                    .auto_shrink([false, false]);
                if field.changed() || switched || clear {
                    list = list.vertical_scroll_offset(0.);
                }
                if keys.is_empty() {
                    ui.allocate_ui_with_layout(
                        vec2(w, height),
                        Layout::centered_and_justified(Direction::TopDown),
                        |ui| {
                            ui.weak(if loading {
                                "Finding teams…"
                            } else if state.selected_only && draft.is_empty() {
                                "No teams saved yet"
                            } else if failed {
                                "Search unavailable. Try again."
                            } else {
                                "No matches. Try a shorter team name."
                            });
                        },
                    );
                } else {
                    ui.spacing_mut().item_spacing.y = 4.;
                    list.show_rows(ui, 54., keys.len(), |ui, range| {
                        for i in range {
                            let k = &keys[i];
                            let t = self.teams.club(k);
                            let (r, hit) = ui.allocate_exact_size(vec2(w, 54.), Sense::click());
                            let selected = owner(&draft, k).is_some();
                            let p = ui.painter_at(r);
                            let lift = ctx.animate_bool_with_time(
                                ui.id().with(("row", k)),
                                hit.hovered(),
                                style::motion(ui, 0.15),
                            );
                            let fill = if selected {
                                accent.gamma_multiply(0.16 + 0.06 * lift)
                            } else {
                                Color32::from_rgba_unmultiplied(
                                    155,
                                    169,
                                    195,
                                    (9. + 21. * lift) as u8,
                                )
                            };
                            p.rect_filled(r, 13, fill);
                            if selected {
                                p.rect_stroke(
                                    r,
                                    13,
                                    Stroke::new(1_f32, accent.gamma_multiply(0.28)),
                                    StrokeKind::Inside,
                                );
                            }
                            self.team_badge(ui, &t, r.left_center() + vec2(29., 0.), 34.);
                            let x = r.left() + 59.;
                            let text = |y, label: &str, size, color| {
                                let mut job = eframe::egui::text::LayoutJob::simple_singleline(
                                    label.to_string(),
                                    FontId::proportional(size),
                                    color,
                                );
                                job.wrap = eframe::egui::text::TextWrapping::truncate_at_width(
                                    r.width() - 98.,
                                );
                                p.galley(
                                    pos2(x, r.top() + y),
                                    ui.fonts(|f| f.layout_job(job)),
                                    color,
                                );
                            };
                            text(6., &t.name, 15., self.ink());
                            text(28., LEAGUES[league(k)].0, 12., Color32::from_gray(183));
                            p.circle_filled(
                                r.right_center() - vec2(23., 0.),
                                15.,
                                if selected {
                                    accent
                                } else {
                                    Color32::from_rgba_unmultiplied(185, 198, 221, 15)
                                },
                            );
                            p.text(
                                r.right_center() - vec2(23., 0.),
                                Align2::CENTER_CENTER,
                                if selected { "★" } else { "☆" },
                                FontId::proportional(18.),
                                if selected {
                                    Color32::BLACK
                                } else {
                                    Color32::LIGHT_GRAY
                                },
                            );
                            hit.widget_info(|| {
                                WidgetInfo::selected(WidgetType::Checkbox, true, selected, &t.name)
                            });
                            if hit.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                if let Some(saved) = owner(&draft, k).cloned() {
                                    draft.remove(&saved);
                                } else {
                                    draft.insert(k.clone());
                                }
                            }
                        }
                    });
                }
                let bounds = Rect::from_min_max(top, ui.min_rect().right_bottom()).expand(17.);
                if let Some(Shape::Mesh(mut mesh)) = ambient::frost_shape(ui, bounds, 0.35) {
                    for v in &mut std::sync::Arc::make_mut(&mut mesh).vertices {
                        let edge = (v.pos.x - bounds.min.x)
                            .min(bounds.max.x - v.pos.x)
                            .min(v.pos.y - bounds.min.y)
                            .min(bounds.max.y - v.pos.y);
                        v.color = v.color.gamma_multiply(0.52 * (edge / 20.).clamp(0., 1.));
                    }
                    ui.painter().set(panel, Shape::Mesh(mesh));
                }
            });
        if done {
            if draft != self.fav {
                self.teams.filter = None;
                self.fav = draft;
                self.hero = Default::default();
                self.save_config();
                self.request_scores(false);
            }
        } else if !cancel && !modal.should_close() {
            self.teams.draft = Some(draft);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn game(id: &str, state: i32, hours: i64) -> Game {
        Game {
            l: 0,
            id: id.into(),
            a: Team {
                id: "1".into(),
                ..Default::default()
            },
            b: Team {
                id: "2".into(),
                ..Default::default()
            },
            state,
            start: Local::now() + Days::hours(hours),
            status: String::new(),
            venue: String::new(),
            networks: vec![],
        }
    }
    #[test]
    fn one_slide_per_club_even_when_they_meet() {
        let fav = HashSet::from(["0:1".to_owned(), "0:2".to_owned(), "0:3".to_owned()]);
        let games = [
            game("next", 0, 12),
            game("live", 1, -1),
            game("done", 2, -12),
        ];
        let (ids, slides) = featured(&fav, &games, &Teams::default());
        assert_eq!(slides.len(), 3);
        assert_ne!(ids[0], ids[1]);
        assert_eq!(slides[0].id, "live");
        assert_eq!(slides[1].id, "live");
        assert_eq!(slides[2].state, -1);
    }
    #[test]
    fn nearest_fixture_beats_later_dates_and_results() {
        let fav = HashSet::from(["0:1".to_owned()]);
        let (_, slides) = featured(
            &fav,
            &[
                game("next week", 0, 168),
                game("today", 0, 2),
                game("done", 2, -1),
            ],
            &Teams::default(),
        );
        assert_eq!(slides.len(), 1);
        assert_eq!(slides[0].id, "today");
    }
    #[test]
    fn soccer_clubs_span_competitions_but_not_sports() {
        let fav = HashSet::from(["4:86".to_owned()]);
        assert!(owner(&fav, "5:86").is_some());
        assert!(owner(&fav, "0:86").is_none());
        let data = json!({"events":[{"id":"42","league":{"slug":"uefa.champions"},"date":"2027-01-19T20:00Z","competitions":[{"competitors":[{"team":{"id":"86"}},{"team":{"id":"91"}}]}]}]});
        let games = selection::unpack(&data, Some(4), &HashSet::new());
        assert_eq!(games[0].l, 5);
        assert_eq!(featured(&fav, &games, &Teams::default()).1[0].id, "42");
    }
    #[test]
    fn sport_search_maps_supported_clubs_and_ignores_other_sports() {
        let input = json!({"items":[
            {"type":"team","id":"86","displayName":"Real Madrid","sport":"soccer","league":"esp.1"},
            {"type":"team","id":"102","displayName":"Real Madrid","sport":"soccer","defaultLeagueSlug":"esp.w.1"},
            {"type":"team","id":"86","displayName":"Madrid","sport":"basketball","league":"nba"},
            {"type":"team","id":"33","displayName":"Other","sport":"soccer","league":"unknown"}
        ]});
        let mut state = Teams {
            sport: "soccer",
            ..Default::default()
        };
        state.receive(
            5,
            vec![Team {
                id: "86".into(),
                name: "Real Madrid".into(),
                ..Default::default()
            }],
        );
        state.results(
            ("soccer", "real madrid".into()),
            Some(lookup(&input, "soccer")),
        );
        let rows = state.rows("real madrid", &HashSet::new());
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0], "4:86");
        state.sport = "basketball";
        assert!(state.rows("real madrid", &HashSet::new()).is_empty());
    }
    #[test]
    fn saved_view_crosses_sports_and_offline_search_uses_codes() {
        let mut state = Teams {
            sport: "basketball",
            ..Default::default()
        };
        state.receive(
            0,
            vec![Team {
                id: "13".into(),
                name: "Los Angeles Lakers".into(),
                code: "LAL".into(),
                ..Default::default()
            }],
        );
        state.receive(
            4,
            vec![Team {
                id: "86".into(),
                name: "Real Madrid".into(),
                ..Default::default()
            }],
        );
        let draft = HashSet::from(["0:13".to_string(), "4:86".to_string()]);
        assert_eq!(state.rows("lal", &draft), ["0:13"]);
        state.selected_only = true;
        assert_eq!(state.rows("", &draft).len(), 2);
        assert_eq!(state.rows("madrid", &draft), ["4:86"]);
    }
    #[test]
    fn saved_club_restores_primary_crest() {
        let v = json!({"sports":[{"leagues":[{"teams":[{"team":{"id":"1","displayName":"Atlanta Hawks","logos":[
            {"href":"https://example.org/teamlogos/atl.png","width":500,"rel":["full"]},
            {"href":"https://example.org/secondary.png","width":3000}
        ]}}]}]}]});
        let mut teams = Teams::default();
        teams.receive(0, roster(&v));
        let saved = teams.saved(&HashSet::from(["0:1".into()]));
        let restored = Teams::load(&json!({"team_info":saved}));
        assert_eq!(
            restored.club("0:1").logo,
            "https://example.org/teamlogos/atl.png"
        );
    }
}

fn sport(l: usize) -> &'static str {
    selection::sport_key(LEAGUES[l].1)
}

type Search = (&'static str, String);
fn lookup(v: &Value, category: &str) -> Vec<(usize, Team)> {
    list(&v["items"])
        .filter_map(|item| {
            if item["type"] != "team" || item["sport"] != category {
                return None;
            }
            let l = ["defaultLeagueSlug", "league"]
                .into_iter()
                .find_map(|field| {
                    let slug = item[field].as_str()?;
                    LEAGUES
                        .iter()
                        .position(|(_, path)| path.split_once('/') == Some((category, slug)))
                })?;
            let t = team(&json!({"team":item}));
            (!t.id.is_empty() && t.id.bytes().all(|b| b.is_ascii_digit()) && !t.name.is_empty())
                .then_some((l, t))
        })
        .collect()
}

impl Teams {
    fn browse(&mut self, tx: &Sender<Msg>) {
        // Seed browsing with a few popular leagues. Search spans the entire sport.
        let limit = match self.sport {
            "soccer" => 5,
            "cricket" => 6,
            _ => 2,
        };
        let leagues: Vec<_> = (0..LEAGUES.len())
            .filter(|&l| sport(l) == self.sport && !individual(l))
            .take(limit)
            .collect();
        for l in leagues {
            self.fetch(l, tx.clone());
        }
    }
    fn search(&mut self, ctx: &Context, tx: &Sender<Msg>, q: &str) -> bool {
        if self.selected_only || q.chars().count() < 2 {
            return false;
        }
        let key = (self.sport, q.to_owned());
        if self.hits.contains_key(&key) || self.failed.as_ref() == Some(&key) {
            return false;
        }
        if self.deadline.is_some_and(|d| d > Instant::now())
            || self.inflight.len() >= 2
            || !self.inflight.insert(key.clone())
        {
            ctx.request_repaint_after(Duration::from_millis(60));
            return true;
        }
        let tx = tx.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let mut url =
                url::Url::parse("https://site.web.api.espn.com/apis/common/v3/search").unwrap();
            url.query_pairs_mut()
                .append_pair("type", "team")
                .append_pair("sport", key.0)
                .append_pair("query", &key.1);
            let clubs = data::json(url.as_str())
                .filter(|v| v["items"].is_array())
                .map(|v| lookup(&v, key.0));
            let _ = tx.send(Msg::TeamSearch(key, clubs));
            ctx.request_repaint();
        });
        true
    }
    pub(super) fn results(&mut self, query: Search, clubs: Option<Vec<(usize, Team)>>) {
        self.inflight.remove(&query);
        let Some(clubs) = clubs else {
            self.failed = Some(query);
            return;
        };
        let mut ids = Vec::new();
        for (l, t) in clubs {
            let k = key(l, &t);
            ids.push(k.clone());
            self.known.insert(k, t);
        }
        if self.hits.len() >= 80 {
            self.hits.clear();
        }
        self.hits.insert(query, ids);
    }
    fn rows(&self, q: &str, draft: &HashSet<String>) -> Vec<String> {
        let hits = self.hits.get(&(self.sport, q.to_owned()));
        let mut rows = Vec::new();
        let keys: Box<dyn Iterator<Item = &String> + '_> = if self.selected_only {
            Box::new(draft.iter())
        } else {
            Box::new(self.known.keys())
        };
        for k in keys {
            let l = league(k);
            if !self.selected_only && sport(l) != self.sport {
                continue;
            }
            let t = self.known.get(k);
            let name = t.map_or_else(|| self.club(k).name, |t| t.name.to_lowercase());
            let rank = hits.and_then(|h| h.iter().position(|id| id == k));
            if !q.is_empty()
                && rank.is_none()
                && !name.contains(q)
                && !t.is_some_and(|t| t.code.to_lowercase().contains(q))
            {
                continue;
            }
            rows.push((
                !q.is_empty() && name != q,
                rank.unwrap_or(usize::MAX),
                name,
                l,
                k,
            ));
        }
        rows.sort_unstable();
        let mut seen = HashSet::new();
        rows.into_iter()
            .filter_map(|(_, _, _, l, k)| {
                if sport(l) == "soccer" && !self.selected_only && !seen.insert(k.split_once(':')?.1)
                {
                    return None;
                }
                Some(k.clone())
            })
            .collect()
    }
}
