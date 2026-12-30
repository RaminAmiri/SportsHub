use super::*;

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
                        .selectable_label(teams::owner(&self.fav, &k).is_some(), "★ Follow")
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
}
#[cfg(test)]
mod tests {
    use super::*;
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
