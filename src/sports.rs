use super::*;

#[derive(Default, PartialEq, Clone, Copy)]
pub enum Tab {
    #[default]
    Overview,
    Stats,

    Timeline,
}

pub struct Profile {
    pub league: usize,
    pub team: Team,
    pub info: Value,
    pub games: Vec<Game>,
}

fn value(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}
fn field(v: &Value, keys: &[&str]) -> String {
    keys.iter()
        .map(|k| value(&v[*k]))
        .find(|s| !s.is_empty())
        .unwrap_or_default()
}
fn outcome(g: &Game, id: &str) -> Option<&'static str> {
    if g.state != 2 {
        return None;
    }
    let (a, b) = if g.a.id == id {
        (&g.a, &g.b)
    } else if g.b.id == id {
        (&g.b, &g.a)
    } else {
        return None;
    };
    let x = a.score.parse::<i32>().ok()?;
    let y = b.score.parse::<i32>().ok()?;
    Some(if x > y {
        "W"
    } else if x < y {
        "L"
    } else {
        "D"
    })
}
fn events(v: &Value) -> Vec<&Value> {
    for key in ["keyEvents", "plays", "scoringPlays", "commentary"] {
        let mut rows: Vec<_> = list(&v[key])
            .filter(|x| !field(x, &["text", "description", "shortDescription"]).is_empty())
            .collect();
        if !rows.is_empty() {
            if key != "commentary" {
                rows.reverse()
            }
            return rows;
        }
    }
    vec![]
}
fn stats(ui: &mut Ui, v: &Value, g: &Game) {
    let sides = &v["boxscore"]["teams"];
    let side = |id: &str| {
        list(sides)
            .find(|r| r["team"]["id"] == id)
            .map(|r| &r["statistics"])
            .unwrap_or(&Value::Null)
    };
    let (left, right) = (side(&g.a.id), side(&g.b.id));
    let mut count = 0;
    Grid::new("comparison")
        .striped(true)
        .min_col_width((ui.available_width() / 3. - 14.).max(65.))
        .show(ui, |ui| {
            ui.colored_label(ui.visuals().text_color(), &g.a.code);
            ui.strong("Team comparison");
            ui.colored_label(ui.visuals().text_color(), &g.b.code);
            ui.end_row();
            for a in list(left) {
                if let Some(b) = list(right).find(|b| a["name"] == b["name"]) {
                    ui.strong(field(a, &["displayValue", "value"]));
                    ui.label(field(a, &["label", "displayName", "name"]));
                    ui.strong(field(b, &["displayValue", "value"]));
                    ui.end_row();
                    count += 1;
                }
            }
        });
    if count == 0 {
        ui.label("No team statistics have been published yet.");
    }
}
impl App {
    pub(super) fn team_profile(&mut self, l: usize, t: Team) {
        let id = key(l, &t);
        let url = format!(
            "https://site.api.espn.com/apis/site/v2/sports/{}/teams/{}",
            LEAGUES[l].1, t.id
        );
        self.profile = Some(Profile {
            league: l,
            team: t,
            info: Value::Null,
            games: vec![],
        });
        let tx = self.tx.clone();
        thread::spawn(move || {
            let info = data::json(&url).unwrap_or(json!({}));
            let games = data::json(&format!("{url}/schedule"))
                .map(|v| parse(&v, l))
                .unwrap_or_default();
            let _ = tx.send(Msg::Profile(id, info, games));
        });
    }
    pub(super) fn profile_window(&mut self, ctx: &Context) {
        let Some(p) = self.profile.take() else {
            return;
        };
        let mut follow = None;
        let mut close = false;
        let modal = Modal::new(Id::new("team-profile"))
            .frame(glass::glass().fill(self.paper()).inner_margin(18))
            .show(ctx, |ui| {
                ui.set_width((ctx.screen_rect().width() - 80.).min(700.));
                ui.horizontal_wrapped(|ui| {
                    if ui.button("‹ Back").clicked() {
                        close = true
                    }
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(42.), Sense::hover());
                    self.logo(ui, &p.team, r.center(), 42.);
                    ui.heading(&p.team.name);
                    let k = key(p.league, &p.team);
                    if ui
                        .selectable_label(self.fav.contains(&k), "★ Follow")
                        .clicked()
                    {
                        follow = Some(k)
                    }
                });
                let team = &p.info["team"];
                ui.colored_label(ui.visuals().text_color(), LEAGUES[p.league].0);
                if p.info.is_null() {
                    ui.spinner();
                    return;
                }
                if !self.hide {
                    ui.label(value(&team["standingSummary"]));
                    let mut games: Vec<_> = p.games.iter().filter(|g| g.state == 2).collect();
                    games.sort_by_key(|g| std::cmp::Reverse(g.start));
                    ui.horizontal_wrapped(|ui| {
                        ui.strong("Recent form");
                        if games.is_empty() {
                            ui.label("No results available");
                        }
                        for g in games.iter().take(5) {
                            if let Some(mark) = outcome(g, &p.team.id) {
                                ui.colored_label(
                                    match mark {
                                        "W" => {
                                            if self.light() {
                                                style::rgb(0x176239)
                                            } else {
                                                M
                                            }
                                        }
                                        "L" => {
                                            if self.light() {
                                                style::rgb(0xA42917)
                                            } else {
                                                Color32::LIGHT_RED
                                            }
                                        }
                                        _ => self.ink(),
                                    },
                                    RichText::new(mark).strong().size(18.),
                                )
                                .on_hover_text(format!(
                                    "{}   {}   {}",
                                    g.start.format("%d %b"),
                                    g.title(),
                                    g.score(false)
                                ));
                            }
                        }
                    });
                }
            });
        if !close && !modal.should_close() {
            self.profile = Some(p);
        }
        if let Some(k) = follow {
            self.follow(k)
        }
    }
    pub(super) fn sports_tabs(&mut self, ui: &mut Ui, g: &Game) {
        if individual(g.l) {
            ui.strong(&g.venue);
            if !self.hide {
                ui.label(&g.status);
            }
            for t in [&g.a, &g.b] {
                ui.horizontal_wrapped(|ui| {
                    let k = key(g.l, t);
                    if ui
                        .selectable_label(self.fav.contains(&k), &t.name)
                        .on_hover_text("Follow or unfollow")
                        .clicked()
                    {
                        self.follow(k)
                    }
                    if !self.hide && !t.record.is_empty() {
                        ui.label(&t.record);
                    }
                });
            }
            return;
        }
        let mut fetch = false;
        ui.horizontal_wrapped(|ui| {
            for (tab, title) in [
                (Tab::Overview, "Overview"),
                (Tab::Stats, "Game stats"),
                (Tab::Timeline, "Timeline"),
            ] {
                if ui.selectable_label(self.tab == tab, title).clicked() {
                    self.tab = tab;
                    fetch = self.stats.is_null();
                }
            }
            if self.tab != Tab::Overview && ui.small_button("Refresh").clicked() {
                fetch = true
            }
        });
        if self.tab == Tab::Overview {
            ui.horizontal_wrapped(|ui| {
                for t in [&g.a, &g.b] {
                    if ui.button(format!("{}  ›", t.name)).clicked() {
                        self.team_profile(g.l, t.clone())
                    }
                }
            });
            return;
        }
        let request_key = format!("{}:{}", g.l, g.id);
        let due = self.summary_request.as_ref().is_none_or(|(key, at)| {
            *key != request_key || (g.state == 1 && at.elapsed().as_secs() >= 30)
        });
        if due
            || (fetch
                && self
                    .summary_request
                    .as_ref()
                    .is_none_or(|(_, at)| at.elapsed().as_secs() >= 2))
        {
            self.summary_request = Some((request_key.clone(), Instant::now()));
            let tx = self.tx.clone();
            let id = g.id.clone();
            let path = LEAGUES[g.l].1;
            thread::spawn(move || {
                let v = data::json(&format!(
                    "https://site.api.espn.com/apis/site/v2/sports/{path}/summary?event={id}"
                ))
                .unwrap_or(json!({}));
                let _ = tx.send(Msg::Stats(request_key, v));
            });
        }
        if self.hide {
            ui.label("Reveal scores to view this section.");
            return;
        }
        if self.stats.is_null() {
            ui.spinner();
            return;
        }
        match self.tab {
            Tab::Stats => stats(ui, &self.stats, g),
            Tab::Timeline => {
                let rows = events(&self.stats);
                if rows.is_empty() {
                    ui.label("No events available yet.");
                }
                for row in rows {
                    let period = value(&row["period"]["number"]);
                    let clock = value(&row["clock"]["displayValue"]);
                    ui.horizontal_top(|ui| {
                        ui.add_sized(
                            [84., 22.],
                            Label::new(RichText::new(format!("{period}   {clock}")).color(
                                if row["scoringPlay"] == true {
                                    self.accent()
                                } else {
                                    self.ink()
                                },
                            )),
                        );
                        ui.label(field(row, &["text", "description", "shortDescription"]));
                    });
                    ui.separator();
                }
            }
            Tab::Overview => (),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timeline_handles_missing_events() {
        let v = json!({"keyEvents":[{}],"plays":[{"text":"start"},{"text":"finish"}]});
        assert_eq!(events(&v)[0]["text"], "finish");
        assert!(events(&json!({})).is_empty())
    }
    #[test]
    fn soccer_prefers_key_events() {
        let v = json!({"keyEvents":[{"text":"goal"}],"commentary":[{"text":"another update"}]});
        assert_eq!(events(&v)[0]["text"], "goal");
    }
    #[test]
    fn form_uses_the_selected_team() {
        let v = json!({"events":[{"date":"2026-03-01T12:00Z","competitions":[{"status":{"type":{"state":"post"}},"competitors":[{"team":{"id":"a"},"score":{"displayValue":"3"}},{"team":{"id":"b"},"score":"1"}]}]}]});
        let mut g = parse(&v, 1).remove(0);
        assert_eq!(outcome(&g, "a"), Some("W"));
        assert_eq!(outcome(&g, "b"), Some("L"));
        assert_eq!(outcome(&g, "c"), None);
        g.b.score = "3".into();
        assert_eq!(outcome(&g, "a"), Some("D"));
        g.b.score.clear();
        assert_eq!(outcome(&g, "a"), None);
        g.state = 1;
        assert_eq!(outcome(&g, "a"), None);
    }
    #[test]
    fn saved_league_ids_stay_stable() {
        assert_eq!(LEAGUES[11].1, "soccer/uefa.europa");
        assert!(LEAGUES.len() >= 16);
        assert!(standings_cols(1).contains(&("pointDifferential", "GD")));
        assert!(standings_cols(3).contains(&("otLosses", "OTL")));
    }
}
