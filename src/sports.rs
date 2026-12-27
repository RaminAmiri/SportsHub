use super::*;

#[derive(Default, PartialEq, Clone, Copy)]
pub enum Tab {
    #[default]
    Overview,
    Stats,
    Lineups,
    Timeline,
}

pub struct Profile {
    pub league: usize,
    pub team: Team,
    pub info: Value,
    pub games: Vec<Game>,
    pub selected: Option<Value>,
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
fn roster(v: &Value) -> Vec<&Value> {
    let mut out = vec![];
    for entry in list(v) {
        if entry["items"].is_array() {
            out.extend(list(&entry["items"]))
        } else {
            out.push(entry)
        }
    }
    out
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
pub(super) fn player_details(ui: &mut Ui, athlete: &Value) {
    let title = field(athlete, &["displayName", "fullName", "shortName"]);
    ui.heading(title);
    let facts = [
        value(&athlete["position"]["displayName"]),
        value(&athlete["position"]["name"]),
        value(&athlete["jersey"])
            .chars()
            .next()
            .map(|_| format!("#{}", value(&athlete["jersey"])))
            .unwrap_or_default(),
        athlete["age"]
            .as_i64()
            .map(|n| format!("{n} years"))
            .unwrap_or_default(),
        value(&athlete["citizenship"]),
        value(&athlete["displayHeight"]),
        value(&athlete["displayWeight"]),
        value(&athlete["birthPlace"]["city"]),
    ];
    let mut seen = HashSet::new();
    ui.label(
        facts
            .into_iter()
            .filter(|s| !s.is_empty() && seen.insert(s.clone()))
            .collect::<Vec<_>>()
            .join("   ·   "),
    );
}
fn lineup(ui: &mut Ui, v: &Value, g: &Game, hide: bool) -> Option<Team> {
    let mut target = None;
    ui.columns(2, |cols| {
        for (col, t) in cols.iter_mut().zip([&g.a, &g.b]) {
            fn side<'a>(key: &'a Value, id: &str) -> &'a Value {
                list(key)
                    .find(|x| x["team"]["id"] == id)
                    .unwrap_or(&Value::Null)
            }
            let soccer = side(&v["rosters"], &t.id);
            let players = side(&v["boxscore"]["players"], &t.id);
            col.colored_label(
                col.visuals().text_color(),
                format!("{}   {}", t.name, value(&soccer["formation"])),
            );
            let mut count = 0;
            for group in std::iter::once(soccer).chain(list(&players["statistics"])) {
                let entries = if group["roster"].is_array() {
                    &group["roster"]
                } else {
                    &group["athletes"]
                };
                if let Some(name) = group["name"].as_str() {
                    col.strong(name);
                }
                for row in list(entries) {
                    let a = &row["athlete"];
                    let name = field(a, &["displayName", "fullName"]);
                    if name.is_empty() {
                        continue;
                    }
                    count += 1;
                    let marker = match row["starter"].as_bool() {
                        Some(true) => "XI",
                        Some(false) => "Sub",
                        _ => "",
                    };
                    let marker = if soccer.is_null() {
                        if row["starter"] == true {
                            "Start"
                        } else if row["didNotPlay"] == true {
                            "DNP"
                        } else {
                            ""
                        }
                    } else {
                        marker
                    };
                    col.push_id((t.id.clone(), count), |ui| {
                        ui.collapsing(format!("{}   {}", marker, name), |ui| {
                            player_details(ui, a);
                            if !hide {
                                ui.horizontal_wrapped(|ui| {
                                    for (i, stat) in list(&row["stats"]).enumerate() {
                                        let (label, n) = if stat.is_object() {
                                            (
                                                field(
                                                    stat,
                                                    &["shortDisplayName", "displayName", "name"],
                                                ),
                                                field(stat, &["displayValue", "value"]),
                                            )
                                        } else {
                                            (value(&group["labels"][i]), value(stat))
                                        };
                                        if !label.is_empty() && !n.is_empty() {
                                            ui.label(format!("{label}  {n}"));
                                        }
                                    }
                                });
                            }
                        });
                    });
                }
            }
            if count == 0 {
                col.label("Lineup not available yet.");
            }
            if col.button("Team profile").clicked() {
                target = Some(t.clone())
            }
        }
    });
    target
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
            selected: None,
        });
        let tx = self.tx.clone();
        thread::spawn(move || {
            let info = data::json(&format!("{url}?enable=roster")).unwrap_or(json!({}));
            let games = data::json(&format!("{url}/schedule"))
                .map(|v| parse(&v, l))
                .unwrap_or_default();
            let _ = tx.send(Msg::Profile(id, info, games));
        });
    }
    pub(super) fn profile_window(&mut self, ctx: &Context) {
        let Some(mut p) = self.profile.take() else {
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
                ui.separator();
                if p.selected.is_none() {
                    p.selected = roster(&team["athletes"]).first().map(|a| (*a).clone());
                }
                if let Some(a) = &p.selected {
                    glass::glass().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let url = photo(a);
                            if url.starts_with("https://") {
                                let (rect, _) =
                                    ui.allocate_exact_size(vec2(100., 74.), Sense::hover());
                                self.artwork(ui, &url, rect);
                            }
                            ui.vertical(|ui| {
                                player_details(ui, a);
                            });
                        });
                    });
                }
                let players = roster(&team["athletes"]);
                ui.strong(format!("Squad   ·   {}", players.len()));
                if players.is_empty() {
                    ui.label("Roster unavailable for this team.");
                }
                ScrollArea::vertical()
                    .id_salt(&p.team.id)
                    .min_scrolled_height(88.)
                    .max_height((ctx.screen_rect().height() - 350.).clamp(88., 320.))
                    .show(ui, |ui| {
                        for a in players {
                            let label = format!(
                                "{}    {}    {}",
                                value(&a["jersey"]),
                                field(a, &["displayName", "fullName"]),
                                field(&a["position"], &["abbreviation", "displayName"])
                            );
                            if ui
                                .selectable_label(
                                    p.selected.as_ref().is_some_and(|s| s["id"] == a["id"]),
                                    label,
                                )
                                .clicked()
                            {
                                p.selected = Some(a.clone());
                            }
                        }
                    });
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
                (Tab::Lineups, "Lineups"),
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
        if self.hide && self.tab != Tab::Lineups {
            ui.label("Reveal scores to view this section.");
            return;
        }
        if self.stats.is_null() {
            ui.spinner();
            return;
        }
        match self.tab {
            Tab::Stats => stats(ui, &self.stats, g),
            Tab::Lineups => {
                self.board_view(ui, g);
                if let Some(t) = lineup(ui, &self.stats, g, self.hide) {
                    self.team_profile(g.l, t)
                }
            }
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

pub(super) fn photo(a: &Value) -> String {
    a["headshot"]
        .as_str()
        .or_else(|| a["headshot"]["href"].as_str())
        .unwrap_or_default()
        .to_string()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn supports_both_photo_formats() {
        let a = json!({"headshot":"https://example.org/a.png"});
        assert_eq!(
            photo(&a),
            photo(&json!({"headshot":{"href":"https://example.org/a.png"}}))
        );
        assert!(photo(&Value::Null).is_empty())
    }
    #[test]
    fn grouped_and_flat_squads() {
        let rows = json!([{"items":[{"id":"a"},{"id":"b"}]},{"id":"c"}]);
        assert_eq!(roster(&rows).len(), 3);
        assert!(roster(&Value::Null).is_empty())
    }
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
