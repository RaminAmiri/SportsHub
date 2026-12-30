use super::*;

#[derive(Default)]
pub(super) struct Teams {
    pub(super) known: HashMap<String, Team>,
    pending: HashSet<usize>,
    loaded: HashSet<usize>,
    draft: Option<HashSet<String>>,
    league: usize,
    query: String,
    league_query: String,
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
    fn fetch(&mut self, tx: Sender<Msg>) {
        let l = self.league;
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
        state.league_query.clear();
        state.selected_only = false;
        if !self.selection.enabled.contains(&state.league) {
            state.league = self
                .selection
                .enabled
                .iter()
                .copied()
                .filter(|&l| !individual(l))
                .min()
                .unwrap_or(0);
        }
        state.fetch(self.tx.clone());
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
        let modal = Modal::new(Id::new("team-editor"))
            .frame(glass::glass().fill(self.paper()).inner_margin(16))
            .show(ctx, |ui| {
                style::form_spacing(ui);
                let w = (ctx.screen_rect().width() - 64.).min(570.);
                ui.set_width(w);
                ui.horizontal(|ui| {
                    ui.heading("Edit teams");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        done = ui
                            .button(RichText::new("Done").color(self.accent()))
                            .clicked();
                        cancel = ui.button("Cancel").clicked();
                    });
                });
                let state = &mut self.teams;
                let old = state.league;
                ui.horizontal(|ui| {
                    ComboBox::from_id_salt("team-league")
                        .width(w - 124.)
                        .truncate()
                        .selected_text(LEAGUES[state.league].0)
                        .height(250.)
                        .show_ui(ui, |ui| {
                            ui.set_max_width(w - 124.);
                            ui.add(
                                TextEdit::singleline(&mut state.league_query)
                                    .hint_text("Find a league")
                                    .desired_width(f32::INFINITY),
                            );
                            let q = state.league_query.to_lowercase();
                            let mut ids: Vec<_> = (0..LEAGUES.len())
                                .filter(|&l| {
                                    !individual(l) && LEAGUES[l].0.to_lowercase().contains(&q)
                                })
                                .collect();
                            ids.sort_by_key(|&l| {
                                (!self.selection.enabled.contains(&l), LEAGUES[l].0)
                            });
                            for l in ids {
                                ui.selectable_value(&mut state.league, l, LEAGUES[l].0);
                            }
                        });
                    ui.toggle_value(&mut state.selected_only, format!("Saved ({})", draft.len()));
                });
                if old != state.league {
                    state.selected_only = false;
                    state.query.clear();
                    state.league_query.clear();
                    state.fetch(self.tx.clone());
                }
                let field = ui.add(
                    TextEdit::singleline(&mut state.query)
                        .desired_width(f32::INFINITY)
                        .hint_text("Search teams")
                        .margin(style::FIELD_MARGIN),
                );
                let q = state.query.trim().to_lowercase();
                let l = state.league;
                if !state.selected_only && !state.loaded.contains(&l) {
                    ui.horizontal(|ui| {
                        if state.pending.contains(&l) {
                            ui.spinner();
                            ui.weak("Loading teams…");
                        } else {
                            if ui.button("Retry").clicked() {
                                state.fetch(self.tx.clone());
                            }
                            ui.weak("Showing teams from fixtures.");
                        }
                    });
                }
                let mut keys: Vec<_> = if state.selected_only {
                    draft.iter().cloned().collect()
                } else {
                    state
                        .known
                        .keys()
                        .filter(|k| league(k) == l)
                        .cloned()
                        .collect()
                };
                keys.retain(|k| {
                    q.is_empty()
                        || state.known.get(k).is_some_and(|t| {
                            t.name.to_lowercase().contains(&q) || t.code.to_lowercase().contains(&q)
                        })
                });
                keys.sort_by_cached_key(|k| state.club(k).name);
                let height = (ctx.screen_rect().height() - 222.).clamp(65., 440.);
                let mut list = ScrollArea::vertical()
                    .min_scrolled_height(height)
                    .id_salt(("roster", l, state.selected_only))
                    .max_height(height)
                    .auto_shrink([false, false]);
                if field.changed() {
                    list = list.vertical_scroll_offset(0.);
                }
                if keys.is_empty() {
                    ui.weak(if state.selected_only && draft.is_empty() {
                        "No teams selected"
                    } else {
                        "No teams to display"
                    });
                }
                list.show_rows(ui, 46., keys.len(), |ui, range| {
                    for i in range {
                        let k = &keys[i];
                        let t = self.teams.club(k);
                        let (r, hit) = ui.allocate_exact_size(vec2(w - 12., 46.), Sense::click());
                        let selected = owner(&draft, k).is_some();
                        let p = ui.painter_at(r);
                        if selected || hit.hovered() {
                            p.rect_filled(
                                r,
                                11,
                                self.accent()
                                    .gamma_multiply(if selected { 0.16 } else { 0.07 }),
                            );
                        }
                        self.team_badge(ui, &t, r.left_center() + vec2(26., 0.), 31.);
                        let x = r.left() + 52.;
                        let text = |y, label: &str, size, color| {
                            let mut job = eframe::egui::text::LayoutJob::simple_singleline(
                                label.to_string(),
                                FontId::proportional(size),
                                color,
                            );
                            job.wrap = eframe::egui::text::TextWrapping::truncate_at_width(
                                r.width() - 98.,
                            );
                            p.galley(pos2(x, r.top() + y), ui.fonts(|f| f.layout_job(job)), color);
                        };
                        text(4., &t.name, 15., self.ink());
                        text(24., LEAGUES[league(k)].0, 12., Color32::LIGHT_GRAY);
                        p.text(
                            r.right_center() - vec2(20., 0.),
                            Align2::CENTER_CENTER,
                            if selected { "★" } else { "☆" },
                            FontId::proportional(21.),
                            if selected {
                                self.accent()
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
