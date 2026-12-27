use super::*;
const SPORTS: &[(&str, &str)] = &[
    ("Football", "soccer"),
    ("Basketball", "basketball"),
    ("American football", "football"),
    ("Ice hockey", "hockey"),
    ("Baseball", "baseball"),
    ("Tennis", "tennis"),
    ("Fighting", "mma"),
    ("Cricket", "cricket"),
    ("Volleyball", "volleyball"),
];
fn sport_key(path: &str) -> &str {
    if path.starts_with("guide/") {
        return "mma";
    }
    path.split('/').next().unwrap_or_default()
}

// v0.25 used league indices in team keys. Shift only legacy profiles.
pub(super) fn load_teams(profile: &Value) -> HashSet<String> {
    let removed: &[usize] = &[
        231, 234, 237, 257, 267, 268, 269, 270, 271, 272, 273, 274, 275, 276, 277, 278, 279, 280,
        281, 282, 283, 284, 285, 286, 287, 288, 289, 291, 292,
    ];
    list(&profile["teams"])
        .filter_map(|v| {
            let (index, team) = v.as_str()?.split_once(':')?;
            let mut index = index.parse::<usize>().ok()?;
            if profile["catalog_version"].is_null() {
                match removed.binary_search(&index) {
                    Ok(_) => return None,
                    Err(before) => index -= before,
                }
            }
            (index < LEAGUES.len()).then(|| format!("{index}:{team}"))
        })
        .collect()
}
fn sport_order(profile: &Value) -> Vec<&'static str> {
    let mut order = Vec::new();
    for key in list(&profile["sport_order"])
        .filter_map(Value::as_str)
        .chain(SPORTS.iter().map(|s| s.1))
    {
        if let Some(&(_, k)) = SPORTS.iter().find(|s| s.1 == key) {
            if !order.contains(&k) {
                order.push(k);
            }
        }
    }
    order
}
pub struct Selection {
    pub(super) order: Vec<&'static str>,
    pub enabled: HashSet<usize>,

    pub dirty: bool,
    query: String,
    football: bool,
    pub(super) sport: Option<&'static str>,
    selected_only: bool,
    pub(super) region: String,
    country: String,
}
const CONTINENTS: &[&str] = &[
    "Europe",
    "Africa",
    "Asia",
    "North America",
    "South America",
    "Oceania",
    "International",
];
fn location(group: &'static str, name: &str) -> (&'static str, &'static str) {
    let regional = "Continental competitions";
    match group {
        "England" | "Scotland" | "Spain" | "Germany" | "France" | "Italy" | "Portugal"
        | "Netherlands" | "Belgium" | "Norway" | "Russia" | "Sweden" | "Austria" | "Denmark"
        | "Greece" | "Turkey" => ("Europe", group),
        "South Africa" => ("Africa", group),
        "Australia" => ("Oceania", group),
        "China" | "Japan" | "India" | "Saudi Arabia" => ("Asia", group),
        "United States" | "Mexico" | "Costa Rica" | "Guatemala" | "Honduras" | "Canada"
        | "El Salvador" => ("North America", group),
        "Argentina" | "Bolivia" | "Colombia" | "Brazil" | "Chile" | "Uruguay" | "Paraguay"
        | "Ecuador" | "Peru" | "Venezuela" => ("South America", group),
        "International" => match name {
            n if n.ends_with(" - UEFA") => ("Europe", regional),
            n if n.ends_with(" - OFC") => ("Oceania", regional),
            n if n.ends_with(" - CAF") => ("Africa", regional),
            n if n.ends_with(" - AFC") || n == "Arabian Gulf Cup" => ("Asia", regional),
            n if n.contains("Concacaf") || n == "Campeones Cup" => ("North America", regional),
            n if n.ends_with(" - CONMEBOL") || n.starts_with("CONMEBOL Pre-") => {
                ("South America", regional)
            }
            _ => ("International", "World competitions"),
        },
        _ => (group, regional),
    }
}
fn defaults() -> HashSet<usize> {
    (0..16).chain([17, 19, 21, 22]).collect()
}
impl Selection {
    fn priority(&self, league: usize) -> usize {
        let key = sport_key(LEAGUES[league].1);
        self.order
            .iter()
            .position(|&s| s == key)
            .unwrap_or(self.order.len())
    }

    pub(super) fn order_matches(&self, games: &mut [Game]) {
        games.sort_by_cached_key(|g| (self.priority(g.l), g.start));
    }

    pub(super) fn league_rows<'a>(
        &self,
        games: &'a [Game],
    ) -> impl Iterator<Item = (usize, Vec<&'a Game>)> {
        let mut rows = std::collections::BTreeMap::new();
        for g in games {
            rows.entry((self.priority(g.l), g.l))
                .or_insert_with(Vec::new)
                .push(g);
        }
        rows.into_iter().map(|((_, league), row)| (league, row))
    }

    pub fn load(v: &Value) -> Self {
        let enabled = v["competitions"]
            .as_array()
            .map(|keys| {
                keys.iter()
                    .filter_map(|k| LEAGUES.iter().position(|l| k == l.1))
                    .collect()
            })
            .unwrap_or_else(defaults);
        Self {
            enabled,
            order: sport_order(v),

            dirty: false,
            query: String::new(),
            football: false,
            sport: None,
            selected_only: false,
            region: String::new(),
            country: String::new(),
        }
    }
    pub fn saved(&self) -> Vec<&'static str> {
        LEAGUES
            .iter()
            .enumerate()
            .filter(|(i, _)| self.enabled.contains(i))
            .map(|(_, l)| l.1)
            .collect()
    }
    fn check(&mut self, ui: &mut Ui, id: usize, label: &str) {
        let mut on = self.enabled.contains(&id);
        if ui.checkbox(&mut on, label).changed() {
            if on {
                self.enabled.insert(id);
            } else {
                self.enabled.remove(&id);
            }
        }
    }
    fn sport_rows(&mut self, ui: &mut Ui, accent: Color32) {
        let mut rows = Vec::new();
        let mut drag = None;
        let step = 54. + ui.spacing().item_spacing.y;
        for index in 0..self.order.len() {
            let (r, hit) = ui.allocate_exact_size(
                vec2(ui.available_width() - 10., 54.),
                Sense::click_and_drag(),
            );
            if hit.dragged() || hit.drag_stopped() {
                if let Some(pointer) = ui.input(|i| i.pointer.latest_pos()) {
                    let offset_id = hit.id.with("grip");
                    let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(pointer);
                    let offset = ui.data_mut(|data| {
                        if hit.drag_started() {
                            data.insert_temp(offset_id, origin.y - r.center().y);
                        }
                        data.get_temp::<f32>(offset_id).unwrap_or(0.)
                    });
                    let dy = pointer.y - offset - r.center().y;
                    let target = (index as isize + (dy / step).round() as isize)
                        .clamp(0, self.order.len() as isize - 1)
                        as usize;
                    drag = Some((index, target, dy, hit.drag_stopped()));
                    if hit.dragged() {
                        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                        let clip = ui.clip_rect();
                        let speed = if pointer.y < clip.top() + 25. {
                            9.
                        } else if pointer.y > clip.bottom() - 25. {
                            -9.
                        } else {
                            0.
                        };
                        if speed != 0. {
                            ui.scroll_with_delta(vec2(0., speed));
                            ui.ctx().request_repaint();
                        }
                    }
                }
            }
            rows.push((r, hit));
        }
        // Keep hit boxes fixed. Draw the lifted row last, over the sliding neighbours.
        let mut indices: Vec<_> = (0..rows.len()).collect();
        if let Some((from, to, _, _)) = drag {
            let slot = rows[to].0;
            ui.painter()
                .rect_filled(slot, 8, accent.gamma_multiply(0.09));
            indices.remove(from);
            indices.push(from);
        }
        for index in indices {
            let (base, hit) = &rows[index];
            let key = self.order[index];
            let sport = SPORTS.iter().find(|s| s.1 == key).unwrap().0;
            let mut slot = index;
            let mut lifted = false;
            let mut shift = 0.;
            if let Some((from, to, dy, _)) = drag {
                if index == from {
                    lifted = true;
                    shift = dy;
                } else if index > from && index <= to {
                    slot -= 1;
                } else if index < from && index >= to {
                    slot += 1;
                }
            }
            let id = ui.id().with(("sport-y", key));
            let y = ui.ctx().animate_value_with_time(
                id,
                if lifted {
                    index as f32 + shift / step
                } else {
                    slot as f32
                },
                if lifted { 0.001 } else { 0.15 },
            );
            let r = base.translate(vec2(
                0.,
                if lifted {
                    shift
                } else {
                    (y - index as f32) * step
                },
            ));
            let p = ui.painter();
            if lifted {
                p.rect_filled(
                    r.translate(vec2(0., 4.)).expand(2.),
                    10,
                    Color32::from_black_alpha(90),
                );
                p.rect_filled(r, 9, ui.visuals().panel_fill);
                p.rect_filled(r, 9, accent.gamma_multiply(0.15));
                p.rect_stroke(r, 9, Stroke::new(1_f32, accent), StrokeKind::Inside);
            } else {
                if hit.hovered() && drag.is_none() {
                    p.rect_filled(r, 7, Color32::from_white_alpha(12));
                }
                p.hline(
                    r.x_range(),
                    r.bottom() + 3.,
                    Stroke::new(1_f32, Color32::from_white_alpha(16)),
                );
            }
            let mut total = 0;
            let mut count = 0;
            for (i, (_, path)) in LEAGUES.iter().enumerate() {
                if sport_key(path) == key {
                    total += 1;
                    count += usize::from(self.enabled.contains(&i));
                }
            }
            let subtitle = format!(
                "{count} of {total} {}",
                if total == 1 {
                    "competition"
                } else {
                    "competitions"
                }
            );
            for x in [10., 15.] {
                for y in [-5., 0., 5.] {
                    p.circle_filled(
                        r.left_center() + vec2(x, y),
                        1.4,
                        if hit.hovered() || hit.dragged() {
                            accent
                        } else {
                            Color32::GRAY
                        },
                    );
                }
            }
            let left = r.left_center() + vec2(30., 0.);
            p.text(
                left - vec2(0., 10.),
                Align2::LEFT_CENTER,
                sport,
                FontId::new(16., FontFamily::Name("Display".into())),
                Color32::WHITE,
            );
            p.text(
                left + vec2(0., 11.),
                Align2::LEFT_CENTER,
                subtitle,
                FontId::proportional(13.),
                Color32::from_gray(172),
            );
            let at = r.right_center() - vec2(32., 0.);
            p.text(
                at,
                Align2::CENTER_CENTER,
                "›",
                FontId::proportional(27.),
                accent,
            );
            if drag.is_none() && hit.clone().on_hover_cursor(CursorIcon::Grab).clicked() {
                if key == "soccer" {
                    self.football = true;
                } else {
                    self.sport = Some(key);
                }
            }
        }
        if let Some((from, to, _, true)) = drag {
            let item = self.order.remove(from);
            self.order.insert(to, item);
        }
    }
    fn controls(&mut self, ui: &mut Ui, accent: Color32) {
        ui.horizontal_wrapped(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.query)
                    .hint_text("Search sports, leagues or countries")
                    .desired_width(255.)
                    .margin(style::FIELD_MARGIN),
            );
            ui.checkbox(&mut self.selected_only, "Selected only");
            if ui.button("Restore defaults").clicked() {
                self.enabled = defaults();
                self.order = sport_order(&Value::Null);
                self.region.clear();
                self.country.clear();
                self.query.clear();
                self.selected_only = false;
                self.football = false;
                self.sport = None;
            }
        });
        let q = self.query.trim().to_lowercase();
        let flat = !q.is_empty() || self.selected_only;
        if flat || self.sport.is_some() || self.football || !self.region.is_empty() {
            ui.horizontal_wrapped(|ui| {
                if ui.link("All sports").clicked() {
                    self.region.clear();
                    self.country.clear();
                    self.football = false;
                    self.sport = None;
                    self.query.clear();
                    self.selected_only = false;
                }
                if self.football || !self.region.is_empty() {
                    ui.weak("›");
                    if ui.link("Football").clicked() {
                        self.football = true;
                        self.region.clear();
                        self.country.clear();
                        self.query.clear();
                    }
                }
                if !self.region.is_empty() {
                    ui.weak("›");
                    if ui.link(&self.region).clicked() {
                        self.country.clear();
                    }
                }
                if !self.country.is_empty() {
                    ui.weak("›");
                    ui.strong(&self.country);
                }
            });
        }
        let mut others = 0;
        if !self.football && self.region.is_empty() {
            ui.add_space(4.);
            if !flat && self.sport.is_none() {
                self.sport_rows(ui, accent);
                return;
            }
            for index in 0..self.order.len() {
                let key = self.order[index];
                let sport = SPORTS.iter().find(|s| s.1 == key).unwrap().0;
                if self.sport.is_some_and(|k| k != key) {
                    continue;
                }
                if flat || self.sport.is_some() {
                    if key == "soccer" {
                        continue;
                    }
                    let ids: Vec<_> = LEAGUES
                        .iter()
                        .enumerate()
                        .filter(|(i, (name, path))| {
                            sport_key(path) == key
                                && (!self.selected_only || self.enabled.contains(i))
                                && (q.is_empty()
                                    || format!("{sport} {name} {path}").to_lowercase().contains(&q))
                        })
                        .map(|(i, _)| i)
                        .collect();
                    if ids.is_empty() {
                        continue;
                    }
                    others += ids.len();
                    ui.push_id(key, |ui| {
                        ui.separator();
                        ui.horizontal_wrapped(|ui| {
                            ui.strong(format!("{sport} · {}", ids.len()));
                            if ids.len() > 1 {
                                if ui.button("Select shown").clicked() {
                                    self.enabled.extend(ids.iter().copied());
                                }
                                if ui.button("Clear shown").clicked() {
                                    for i in &ids {
                                        self.enabled.remove(i);
                                    }
                                }
                            }
                        });
                        if key == "mma" {
                            for (guide, label) in [(false, "MMA"), (true, "TV guide")] {
                                let subset: Vec<_> = ids
                                    .iter()
                                    .copied()
                                    .filter(|&i| LEAGUES[i].1.starts_with("guide/") == guide)
                                    .collect();
                                if subset.is_empty() {
                                    continue;
                                }
                                ui.add_space(6.);
                                ui.strong(label);
                                if guide {
                                    ui.weak("Broadcasts from your IPTV program guide");
                                }
                                for i in subset {
                                    self.check(ui, i, LEAGUES[i].0);
                                }
                            }
                        } else {
                            for i in ids {
                                self.check(ui, i, LEAGUES[i].0);
                            }
                        }
                    });
                    continue;
                }
            }
            if self.sport.is_some() {
                if others == 0 {
                    ui.weak("No matching competitions");
                }
                return;
            }
            if !flat {
                return;
            }
        }
        let rows: Vec<_> = FOOTBALL
            .iter()
            .filter(|&&(i, _, group, _, name)| {
                let (region, country) = location(group, name);
                (!self.selected_only || self.enabled.contains(&i))
                    && (self.region.is_empty() || self.region == region)
                    && (self.country.is_empty() || self.country == country)
                    && (q.is_empty()
                        || format!(
                            "football soccer {} {} {} {} {}",
                            LEAGUES[i].0, name, group, region, LEAGUES[i].1
                        )
                        .to_lowercase()
                        .contains(&q))
            })
            .collect();
        if q.is_empty()
            && !self.selected_only
            && self.country.is_empty()
            && self.region != "International"
        {
            let root = self.region.is_empty();
            let mut groups = std::collections::BTreeMap::new();
            for &&(id, _, group, _, name) in &rows {
                let (region, country) = location(group, name);
                let counts = groups
                    .entry(if root { region } else { country })
                    .or_insert((0usize, 0usize));
                counts.0 += usize::from(self.enabled.contains(&id));
                counts.1 += 1;
            }
            let mut names: Vec<_> = groups.keys().copied().collect();
            if root {
                names.sort_by_key(|n| CONTINENTS.iter().position(|c| c == n));
            } else {
                names.sort_by_key(|n| *n != "Continental competitions");
            }
            ui.separator();
            for name in names {
                let (selected, total) = groups[name];
                let width = ui.available_width() - 10.;
                let (r, hit) = ui.allocate_exact_size(vec2(width, 42.), Sense::click());
                let p = ui.painter();
                p.rect_filled(
                    r,
                    6,
                    Color32::from_white_alpha(if hit.hovered() { 20 } else { 6 }),
                );
                p.text(
                    r.left_center() + vec2(11., 0.),
                    Align2::LEFT_CENTER,
                    name,
                    FontId::proportional(15.),
                    ui.visuals().text_color(),
                );
                p.text(
                    r.right_center() - vec2(12., 0.),
                    Align2::RIGHT_CENTER,
                    format!("{selected} / {total}     ›"),
                    FontId::proportional(14.),
                    Color32::from_gray(190),
                );
                if hit.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    if root {
                        self.region = name.into();
                    } else {
                        self.country = name.into();
                    }
                }
            }
            return;
        }
        if rows.is_empty() {
            if others == 0 {
                ui.weak("No matching leagues");
            }
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!("Football · {}", rows.len()));
            if ui.button("Select shown").clicked() {
                self.enabled.extend(rows.iter().map(|r| r.0));
            }
            if ui.button("Clear shown").clicked() {
                for r in &rows {
                    self.enabled.remove(&r.0);
                }
            }
        });
        ui.separator();
        for &(i, _, group, _, name) in rows {
            ui.horizontal_wrapped(|ui| {
                self.check(ui, i, name);
                ui.weak(group);
            });
        }
    }
}
impl App {
    pub fn sport_settings(&mut self, ui: &mut Ui) {
        let accent = self.accent();
        let old_order = self.selection.order.clone();
        let old = self.selection.enabled.clone();
        ScrollArea::vertical()
            .id_salt((
                "sports-preferences",
                self.selection.football,
                self.selection.sport,
                &self.selection.region,
                &self.selection.country,
            ))
            .show(ui, |ui| self.selection.controls(ui, accent));
        if self.selection.enabled != old {
            if self
                .filter
                .is_some_and(|l| !self.selection.enabled.contains(&l))
            {
                self.filter = None;
            }
            self.games.retain(|g| self.selection.enabled.contains(&g.l));
            self.selection.dirty = true;
            self.save_config();
        } else if old_order != self.selection.order {
            self.save_config();
        }
    }
}
pub fn unpack(v: &Value, league: Option<usize>, enabled: &HashSet<usize>) -> Vec<Game> {
    if let Some(l) = league {
        return parse(v, l);
    }
    list(&v["events"])
        .filter_map(|e| {
            let uid = e["uid"]
                .as_str()?
                .split('~')
                .find_map(|x| x.strip_prefix("l:"))?;
            let id = FOOTBALL.iter().find(|r| r.1 == uid)?.0;
            if !enabled.contains(&id) {
                return None;
            }
            parse_game(e, id)
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_integrity() {
        for &(_, _, group, _, name) in FOOTBALL {
            assert!(CONTINENTS.contains(&location(group, name).0), "{group}");
        }
        assert_eq!(location("Spain", "LaLiga"), ("Europe", "Spain"));
        assert_eq!(
            location("Europe", "UEFA Champions League").1,
            "Continental competitions"
        );
        assert_eq!(FOOTBALL.len(), 220);
        assert_eq!(
            FOOTBALL.iter().map(|r| r.1).collect::<HashSet<_>>().len(),
            FOOTBALL.len()
        );
        for &(i, _, _, _, _) in FOOTBALL {
            assert!(LEAGUES[i].1.starts_with("soccer/"))
        }
        let mut unique = HashSet::new();
        for &(_, path) in LEAGUES {
            assert!(unique.insert(path), "{path}");
            if sport_key(path) != "soccer" {
                assert_eq!(
                    SPORTS.iter().filter(|s| s.1 == sport_key(path)).count(),
                    1,
                    "{path}"
                );
            }
        }
        for &(_, key) in SPORTS {
            assert!(LEAGUES.iter().any(|l| sport_key(l.1) == key));
        }
        assert_eq!(defaults().len(), 20);
    }
    #[test]
    fn home_follows_saved_sports_order() {
        let mut selection = Selection::load(&json!({"sport_order":["soccer","mma","basketball"]}));
        let boxing = LEAGUES.iter().position(|l| l.1 == "guide/boxing").unwrap();
        let mut games:Vec<_>=[(0,10),(1,18),(4,16),(boxing,11),(19,12),(1,14),(2,9)].into_iter().map(|(l,h)|{
 let event=json!({"id":"1","date":format!("2026-12-27T{h:02}:00Z"),"competitions":[{"competitors":[{},{}]}]});
 parse_game(&event,l).unwrap()
 }).collect();
        selection.order_matches(&mut games);
        assert_eq!(
            games.iter().map(|g| g.l).collect::<Vec<_>>(),
            [1, 4, 1, boxing, 19, 0, 2]
        );
        let leagues = selection
            .league_rows(&games)
            .map(|r| r.0)
            .collect::<Vec<_>>();
        assert_eq!(leagues, [1, 4, 19, boxing, 0, 2]);
        selection.order.swap(0, 2);
        selection.order_matches(&mut games);
        assert_eq!(games[0].l, 0);
        assert_eq!(selection.league_rows(&games).next().unwrap().0, 0);
    }
    #[test]
    fn drag_fighting_to_second() {
        let ctx = Context::default();
        let mut fonts = FontDefinitions::default();
        fonts.families.insert(
            FontFamily::Name("Display".into()),
            fonts.families[&FontFamily::Proportional].clone(),
        );
        ctx.set_fonts(fonts);
        let mut selection = Selection::load(&Value::Null);
        let mut frame = |events| {
            let output = ctx.run(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        style::form_spacing(ui);
                        selection.controls(ui, Color32::WHITE);
                    });
                },
            );
            output
                .shapes
                .into_iter()
                .find_map(|shape| match shape.shape {
                    Shape::Text(t) if t.galley.text() == "Fighting" => Some(t.pos.y),
                    _ => None,
                })
        };
        let press = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let from = pos2(70., 450.);
        let to = pos2(70., 140.);
        frame(vec![]);
        let initial = frame(vec![Event::PointerMoved(from), press(from, true)]).unwrap();
        let lifted = frame(vec![Event::PointerMoved(to)]).unwrap();
        assert!((lifted - initial - (to.y - from.y)).abs() < 1.);
        frame(vec![press(to, false)]);
        assert_eq!(selection.order[1], "mma");
        assert!(selection.sport.is_none());
        assert_eq!(
            sport_order(&json!({"sport_order":selection.order})),
            selection.order
        );
    }
    #[test]
    fn order_and_legacy_favorites() {
        let profile = json!({"sport_order":["soccer","mma","rugby","mma"],"teams":["1:9","231:4","296:5"],"competitions":["rugby/180659","mma/pfl"]});
        let selection = Selection::load(&profile);
        assert_eq!(selection.saved(), vec!["mma/pfl"]);
        assert_eq!(&selection.order[..2], &["soccer", "mma"]);
        assert_eq!(selection.order.len(), 9);
        let teams = load_teams(&profile);
        assert_eq!(
            teams,
            HashSet::from([
                "1:9".to_string(),
                format!(
                    "{}:5",
                    LEAGUES.iter().position(|l| l.1 == "mma/ofc").unwrap()
                )
            ])
        );
        assert_eq!(
            load_teams(&json!({"catalog_version":2,"teams":teams})),
            teams
        );
    }
    #[test]
    fn save_and_restore() {
        assert_eq!(Selection::load(&json!({})).enabled, defaults());
        for keys in [
            json!(["basketball/wnba", "tennis/wta", "mma/pfl"]),
            json!([]),
            json!(["basketball/nba", "soccer/eng.1"]),
        ] {
            let s = Selection::load(&json!({"competitions":keys}));
            assert_eq!(json!(s.saved()), keys);
        }
    }
    #[test]
    fn filter_aggregate() {
        let v = json!({"events":[{"uid":"s:600~l:700~e:1","id":"1","date":"2026-12-27T12:00Z","competitions":[{"competitors":[{},{}]}]}]});
        assert_eq!(unpack(&v, None, &HashSet::from([1]))[0].l, 1);
        assert!(unpack(&v, None, &HashSet::from([0])).is_empty());
    }
}
