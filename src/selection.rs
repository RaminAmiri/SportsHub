use super::*;
const SPORTS: &[(&str, usize)] = &[
    ("Basketball", 0),
    ("American football", 2),
    ("Ice hockey", 3),
    ("Baseball", 8),
    ("Tennis", 17),
    ("MMA", 19),
    ("Cricket", 21),
    ("Volleyball", 22),
];

pub struct Selection {
    pub enabled: HashSet<usize>,
    pub tab: bool,
    pub dirty: bool,
    query: String,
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
    (0..16).chain(SPORTS.iter().map(|s| s.1)).collect()
}
impl Selection {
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
            tab: false,
            dirty: false,
            query: String::new(),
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
    fn controls(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.strong("Sports");
            if ui.small_button("Restore defaults").clicked() {
                self.enabled = defaults();
                self.query.clear();
                self.region.clear();
                self.country.clear();
                self.selected_only = false;
            }
        });
        let cols = if ui.available_width() > 790. {
            3
        } else if ui.available_width() > 490. {
            2
        } else {
            1
        };
        Grid::new("other-sports")
            .num_columns(cols)
            .spacing([14., 9.])
            .show(ui, |ui| {
                for (i, &(sport, id)) in SPORTS.iter().enumerate() {
                    self.check(ui, id, &format!("{sport}  ·  {}", LEAGUES[id].0));
                    if (i + 1) % cols == 0 {
                        ui.end_row()
                    }
                }
            });
        ui.add_space(8.);
        ui.separator();
        ui.add_space(4.);
        let n = FOOTBALL
            .iter()
            .filter(|row| self.enabled.contains(&row.0))
            .count();
        ui.horizontal_wrapped(|ui| {
            ui.strong("Football");
            ui.weak(format!("{n} of {} selected", FOOTBALL.len()));
            ui.checkbox(&mut self.selected_only, "Selected only");
        });
        ui.horizontal_wrapped(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.query)
                    .hint_text("Search leagues or countries")
                    .desired_width(225.),
            );
            if (!self.query.is_empty() || !self.region.is_empty() || self.selected_only)
                && ui.button("Reset filters").clicked()
            {
                self.query.clear();
                self.region.clear();
                self.country.clear();
                self.selected_only = false;
            }
        });
        let q = self.query.trim().to_lowercase();
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(self.region.is_empty(), "All continents")
                .clicked()
            {
                self.region.clear();
                self.country.clear();
            }
            if !self.region.is_empty() {
                ui.weak("›");
                if ui
                    .selectable_label(self.country.is_empty(), &self.region)
                    .clicked()
                {
                    self.country.clear();
                }
            }
            if !self.country.is_empty() {
                ui.weak("›");
                ui.strong(&self.country);
            }
        });
        let rows: Vec<_> = FOOTBALL
            .iter()
            .filter(|&&(i, _, group, _, name)| {
                let (region, country) = location(group, name);
                (!self.selected_only || self.enabled.contains(&i))
                    && (self.region.is_empty() || self.region == region)
                    && (self.country.is_empty() || self.country == country)
                    && (q.is_empty()
                        || format!(
                            "{} {} {} {} {}",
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
                let width = ui.available_width().min(480.);
                let (r, hit) = ui.allocate_exact_size(vec2(width, 34.), Sense::click());
                let p = ui.painter();
                p.rect_filled(
                    r,
                    6,
                    Color32::from_white_alpha(if hit.hovered() { 23 } else { 8 }),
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
            ui.weak("No matching leagues");
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.weak(format!("{} shown", rows.len()));
            if ui.small_button("Select shown").clicked() {
                self.enabled.extend(rows.iter().map(|r| r.0));
            }
            if ui.small_button("Clear shown").clicked() {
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
    pub fn settings(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if ui
                .selectable_label(!self.selection.tab, "General")
                .clicked()
            {
                self.selection.tab = false
            }
            if ui
                .selectable_label(self.selection.tab, "Sports & Leagues")
                .clicked()
            {
                self.selection.tab = true;
                self.reveal = false;
            }
        });
        ui.separator();
        if !self.selection.tab {
            self.general_settings(ui);
            return;
        }
        let old = self.selection.enabled.clone();
        ScrollArea::vertical()
            .id_salt((
                "sports-preferences",
                &self.selection.region,
                &self.selection.country,
            ))
            .show(ui, |ui| self.selection.controls(ui));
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
        for (_, id) in SPORTS {
            assert!(!LEAGUES[*id].1.starts_with("soccer/"))
        }
    }
    #[test]
    fn save_and_restore() {
        assert_eq!(Selection::load(&json!({})).enabled, defaults());
        for keys in [json!([]), json!(["basketball/nba", "soccer/eng.1"])] {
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
