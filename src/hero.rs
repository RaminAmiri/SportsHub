use super::*;

#[derive(Default)]
pub(super) struct Carousel {
    active: Option<(usize, String)>,
    since: f64,
    order: Vec<&'static str>,
    count: usize,
    motion: Option<(f64, f32)>,
    textures: Vec<(Background, TextureHandle)>,
    pub(super) missing: Option<Instant>,
}

fn neighbor(index: usize, dir: i32, len: usize) -> usize {
    (index as i32 + dir).rem_euclid(len as i32) as usize
}
fn swipe_step(offset: f32, width: f32) -> i32 {
    if offset.abs() <= (width * 0.14).min(80.) {
        0
    } else if offset < 0. {
        1
    } else {
        -1
    }
}
fn heading(p: &Painter, at: Pos2, text: &str, size: f32, width: f32, color: Color32) {
    let mut job = eframe::egui::text::LayoutJob::simple_singleline(
        text.into(),
        FontId::new(size, FontFamily::Name("Display".into())),
        color,
    );
    job.wrap.max_width = width.max(1.);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = p.layout_job(job);
    p.galley((at - galley.size() * 0.5).round(), galley, color);
}

#[derive(PartialEq)]
struct Background {
    colors: [u32; 2],
    crests: [Option<TextureId>; 2],
    aspect: u32,
}
fn text_shade(y: f32) -> f32 {
    // Keep the crests bright through the middle, with softer light beneath both text bands.
    let t = ((y - 0.12) / 0.23).clamp(0., 1.);
    let b = ((y - 0.49) / 0.18).clamp(0., 1.);
    0.44 + 0.56 * t * t * (3. - 2. * t) - 0.57 * b * b * (3. - 2. * b)
}
fn backdrop_pixels(key: &Background, logos: [Option<&ColorImage>; 2]) -> ColorImage {
    // Sample premultiplied crests into the banner at a constant visual scale.
    let width = 320;
    let height = (3200 / key.aspect) as usize;
    let mut layer = image::RgbaImage::new(width as u32, height as u32);
    let diameter = (width as f32 * 0.54).max(height as f32 * 1.26);
    for (x, y, pixel) in layer.enumerate_pixels_mut() {
        let side = usize::from(x >= 160);
        let Some(img) = logos[side] else { continue };
        let ratio = img.width().max(img.height()) as f32 / diameter;
        let u = (x as f32 - if side == 0 { 52. } else { 268. }) * ratio + img.width() as f32 / 2.;
        let v = (y as f32 - height as f32 * 0.41) * ratio + img.height() as f32 / 2.;
        if u >= 0. && v >= 0. && u < img.width() as f32 && v < img.height() as f32 {
            *pixel = image::Rgba(img[(u as usize, v as usize)].to_array());
        }
    }
    let blur = image::imageops::blur(&layer, 2.25);
    let colors = key.colors.map(style::rgb);
    let mut pixels = Vec::with_capacity(width * height);
    for (i, j, pixel) in blur.enumerate_pixels() {
        let x = i as f32 / 319.;
        let y = j as f32 / height as f32;
        let base = colors[usize::from(x > 0.5)];
        let edge = ((x - 0.5).abs() * 3.6).min(1.);
        let fade = edge * (1. - 0.82 * y.powi(3)) * text_shade(y);
        let channel = |k: usize, floor: f32| {
            let ink = base.to_array()[k] as f32;
            let wash = (ink * 0.46 + 18.) * (1. - pixel[3] as f32 / 480.);
            (floor + fade * (wash + pixel[k] as f32 * 0.40)) as u8
        };
        pixels.push(Color32::from_rgb(
            channel(0, 10.),
            channel(1, 14.),
            channel(2, 22.),
        ));
    }
    ColorImage {
        size: [width, height],
        pixels,
    }
}
impl App {
    fn backdrop(&mut self, ui: &Ui, r: Rect, g: &Game, size: f32) -> TextureId {
        let get = |t: &Team| {
            [size, 48.].into_iter().find_map(|s| {
                self.logos
                    .get(&(
                        t.logo.clone(),
                        physical_size(s, ui.ctx().pixels_per_point()),
                    ))?
                    .as_ref()
            })
        };
        let logos = [get(&g.a), get(&g.b)];
        let key = Background {
            colors: [g.a.tint.unwrap_or(0x205da1), g.b.tint.unwrap_or(0x614493)],
            crests: logos.map(|entry| entry.map(|e| e.0.id())),
            aspect: (10. * r.width() / r.height()).round().clamp(10., 80.) as u32,
        };
        if let Some((_, tex)) = self.hero.textures.iter().find(|(k, _)| *k == key) {
            return tex.id();
        }
        let image = backdrop_pixels(&key, logos.map(|entry| entry.map(|e| e.2.as_ref())));
        let t = ui
            .ctx()
            .load_texture("match-crest", image, TextureOptions::LINEAR);
        let id = t.id();
        if self.hero.textures.len() >= 5 {
            let _ = self.hero.textures.remove(0);
        }
        self.hero.textures.push((key, t));
        id
    }
}
impl App {
    pub(super) fn live_banner(&mut self, ui: &mut Ui, games: &[Game]) {
        let live: Vec<_> = games.iter().filter(|g| g.state == 1).collect();
        if live.is_empty() {
            self.hero.active = None;
            self.hero.motion = None;
            return;
        }
        let count = live.len();
        if self.hero.order != self.selection.order || self.hero.count != count {
            self.hero.order.clone_from(&self.selection.order);
            self.hero.count = count;
            self.hero.active = None;
            self.hero.motion = None;
        }
        let time = ui.input(|i| i.time);
        let mut index = live
            .iter()
            .position(|g| {
                self.hero
                    .active
                    .as_ref()
                    .is_some_and(|(l, id)| g.l == *l && g.id == *id)
            })
            .unwrap_or_else(|| {
                self.hero.active = Some((live[0].l, live[0].id.clone()));
                self.hero.since = time;
                self.hero.motion = None;
                0
            });
        let width = ui.available_width();
        let height = (width * 0.275)
            .clamp(224., 330.)
            .min((ui.ctx().screen_rect().height() * 0.47).max(187.));
        let (r, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        if !ui.is_rect_visible(r) {
            return;
        }
        let small = width < 620.;
        let inset = if count == 1 {
            0.
        } else if small {
            32.
        } else {
            52.
        };
        let hit = ui.interact(
            r.shrink2(vec2(inset, 0.)),
            ui.id().with("featured"),
            Sense::click_and_drag(),
        );
        let mut step = 0;
        let mut buttons = vec![];
        if count > 1 {
            for dir in [-1, 1] {
                let center = r.center() + vec2(dir as f32 * (width - inset) * 0.5, 0.);
                let btn = ui
                    .interact(
                        Rect::from_center_size(center, vec2(inset, 52.)),
                        ui.id().with(("hero-arrow", dir)),
                        Sense::click(),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand);
                if btn.clicked() {
                    step = dir;
                }
                buttons.push((center, dir as f32, btn.hovered()));
            }
        }
        let mut offset = 0.;
        if count > 1 {
            if hit.dragged() || hit.drag_stopped() {
                offset = ui
                    .input(|i| {
                        i.pointer
                            .latest_pos()
                            .zip(i.pointer.press_origin())
                            .map(|(p, o)| p.x - o.x)
                    })
                    .unwrap_or_else(|| ui.data(|d| d.get_temp(hit.id)).unwrap_or(0_f32))
                    .clamp(-width, width);
                ui.data_mut(|d| d.insert_temp(hit.id, offset));
                self.hero.since = time;
                self.hero.motion = None;
                if hit.drag_stopped() {
                    step = swipe_step(offset, width);
                    if step == 0 {
                        self.hero.motion = Some((time, offset));
                    }
                }
            } else if step == 0
                && time - self.hero.since >= 6.
                && !hit.is_pointer_button_down_on()
                && !hit.clicked()
                && !ui.input(|i| i.pointer.any_down())
            {
                step = 1;
            }
            if step != 0 {
                index = neighbor(index, step, count);
                self.hero.active = Some((live[index].l, live[index].id.clone()));
                self.hero.since = time;
                self.hero.motion = Some((time, offset + step as f32 * width));
            }
            if let Some((start, from)) = self.hero.motion {
                let t = ((time - start) / 0.42).clamp(0., 1.) as f32;
                offset = from * (1. - t).powi(3);
                if t >= 1. {
                    self.hero.motion = None;
                } else {
                    ui.ctx().request_repaint();
                }
            }
            ui.ctx().request_repaint_after(Duration::from_secs_f64(
                (6. - (time - self.hero.since)).clamp(0.05, 6.),
            ));
        }
        if count > 1 {
            let pixels = physical_size(
                (height * 0.35).min(width * 0.165),
                ui.ctx().pixels_per_point(),
            );
            let next = live[neighbor(index, 1, count)];
            self.preload(&next.a.logo, pixels);
            self.preload(&next.b.logo, pixels);
        }
        let mut inner = ui.new_child(UiBuilder::new().max_rect(r));
        inner.set_clip_rect(ui.clip_rect().intersect(r));
        if offset.abs() > 0.5 && count > 1 {
            let dir = if offset > 0. { -1 } else { 1 };
            self.slide(
                &inner,
                r.translate(vec2(offset + dir as f32 * width, 0.)),
                live[neighbor(index, dir, count)],
            );
        }
        self.slide(&inner, r.translate(vec2(offset, 0.)), live[index]);
        let p = ui.painter();
        let engaged = ui.rect_contains_pointer(r) || hit.dragged() || hit.has_focus();
        let reveal =
            ui.ctx()
                .animate_bool_with_time(ui.id().with("banner-controls"), engaged, 0.24);
        let visibility = 0.12 + 0.88 * reveal;
        for (center, dir, hover) in buttons {
            let opacity = ui.ctx().animate_bool_with_time(
                ui.id().with(("arrow-hover", dir as i32)),
                hover,
                0.15,
            );
            let dx = dir * (3. + opacity);
            let center = center + vec2(dir * opacity * 2., 0.);
            p.add(Shape::line(
                vec![
                    center + vec2(-dx, -7.),
                    center + vec2(dx, 0.),
                    center + vec2(-dx, 7.),
                ],
                Stroke::new(
                    1.7_f32,
                    Color32::from_gray((160. + 95. * opacity) as u8).gamma_multiply(visibility),
                ),
            ));
        }
        if count > 1 {
            let at = r.center_bottom() - vec2(0., 14.);
            let segments = count.min(7);
            let length = (width * 0.32).clamp(92., 245.);
            let slot = length / segments as f32;
            let elapsed = ((time - self.hero.since) / 6.).clamp(0., 1.) as f32;
            for i in 0..segments {
                let bar = Rect::from_min_size(
                    at + vec2(-length / 2. + slot * i as f32 + 2., -1.5),
                    vec2(slot - 4., 3.),
                );
                p.rect_filled(
                    bar,
                    2,
                    Color32::from_gray(if i == index % segments { 117 } else { 84 })
                        .gamma_multiply(visibility),
                );
                if i == index % segments {
                    let mut fill = bar;
                    fill.set_width((elapsed * bar.width()).max(3.));
                    p.rect_filled(fill, 2, self.accent().gamma_multiply(visibility));
                }
            }
            ui.ctx()
                .request_repaint_after(Duration::from_millis(if engaged { 40 } else { 180 }));
        }
        if hit.clicked() && self.hero.motion.is_none() {
            self.watch_game(live[index]);
        }
        hit.on_hover_cursor(CursorIcon::PointingHand);
    }
    fn slide(&mut self, ui: &Ui, r: Rect, g: &Game) {
        let w = r.width();
        let h = r.height();
        let small = w < 620.;
        let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(r));
        let size = (h * 0.35).min(w * 0.165);
        let id = self.backdrop(ui, r, g, size);
        Image::new((id, r.size())).corner_radius(18).paint_at(ui, r);
        let c = r.center();
        let top = r.center_top() + vec2(0., h * 0.115);
        let league = LEAGUES[g.l].0;
        let venue = if g.venue.is_empty() {
            g.start.format("Start · %H:%M").to_string()
        } else {
            g.venue.clone()
        };
        let x = r.left() + if small { 13. } else { 22. };
        let pill = Rect::from_center_size(pos2(x + 27., top.y), vec2(54., 22.));
        p.rect_filled(pill, 11, style::rgb(0xc62f43));
        p.circle_filled(pill.left_center() + vec2(11., 0.), 3., Color32::WHITE);
        heading(
            &p,
            pill.center() + vec2(5., 0.),
            "LIVE",
            11.,
            37.,
            Color32::WHITE,
        );
        let line = |at: Pos2, text: &str, width: f32, right: bool, size: f32, color: Color32| {
            let mut job = eframe::egui::text::LayoutJob::simple_singleline(
                text.into(),
                FontId::proportional(size),
                color,
            );
            job.wrap.max_width = width.max(1.);
            job.wrap.max_rows = 1;
            job.wrap.break_anywhere = true;
            let gal = p.layout_job(job);
            let pos = at - vec2(if right { gal.size().x } else { 0. }, gal.size().y / 2.);
            p.galley(pos.round(), gal, color);
        };
        let font = if small { 12. } else { 15. };
        let mut league_x = x + 64.;
        if let Some(url) = self.leagues.get(&g.l).filter(|s| !s.is_empty()).cloned() {
            let side = if small { 20. } else { 26. };
            let ready = self
                .logos
                .get(&(
                    url.clone(),
                    physical_size(side, ui.ctx().pixels_per_point()),
                ))
                .is_some_and(Option::is_some);
            self.artwork(
                ui,
                &url,
                Rect::from_center_size(pos2(league_x + side * 0.5, top.y), Vec2::splat(side)),
            );
            if ready {
                league_x += side + 7.;
            }
        }
        line(
            pos2(league_x, top.y),
            league,
            w * 0.52 - (league_x - r.left()),
            false,
            font,
            Color32::WHITE,
        );
        line(
            pos2(r.right() - if small { 13. } else { 22. }, top.y),
            &venue,
            w * 0.45 - 15.,
            true,
            font,
            Color32::from_gray(244),
        );
        if g.b.name.is_empty() {
            heading(
                &p,
                c - vec2(0., h * 0.06),
                &g.a.name,
                if small { 18. } else { 29. },
                w * 0.74,
                Color32::WHITE,
            );
        } else {
            for (team, dir) in [(&g.a, -1.), (&g.b, 1.)] {
                let at = c + vec2(dir * w * 0.265, -h * 0.075);
                let ready = self
                    .logos
                    .get(&(
                        team.logo.clone(),
                        physical_size(size, ui.ctx().pixels_per_point()),
                    ))
                    .is_some_and(Option::is_some);
                if !ready {
                    let initials: String = team
                        .name
                        .split_whitespace()
                        .filter_map(|s| s.chars().next())
                        .take(2)
                        .collect();
                    p.circle_filled(at, size * 0.47, Color32::from_black_alpha(65));
                    heading(&p, at, &initials, size * 0.34, size, Color32::WHITE);
                }
                self.logo(ui, team, at, size);
                let name = if small && !team.code.is_empty() {
                    &team.code
                } else {
                    &team.name
                };
                heading(
                    &p,
                    pos2(at.x, r.top() + h * 0.69),
                    name,
                    if small {
                        15.
                    } else {
                        (w * 0.022).clamp(16., 25.)
                    },
                    w * 0.295,
                    Color32::WHITE,
                );
                let detail = if self.hide || team.record.is_empty() {
                    team.side.clone()
                } else if team.side.is_empty() {
                    team.record.clone()
                } else {
                    format!("{}  ·  {}", team.side, team.record)
                };
                let summary = p.layout_no_wrap(
                    detail,
                    FontId::proportional(if small { 11. } else { 14. }),
                    Color32::from_gray(235),
                );
                if summary.size().x < w * 0.30 {
                    p.galley(
                        (pos2(at.x, r.top() + h * 0.795) - summary.size() / 2.).round(),
                        summary,
                        Color32::WHITE,
                    );
                }
            }
            let score = if self.hide || g.a.score.is_empty() || g.b.score.is_empty() {
                "VS".into()
            } else {
                format!("{} – {}", g.a.score, g.b.score)
            };
            let font = (h * 0.18).min(w * 0.43 / score.chars().count() as f32);
            heading(
                &p,
                c - vec2(0., h * 0.11),
                &score,
                font.max(13.),
                w * 0.32,
                Color32::WHITE,
            );
            if !self.hide {
                heading(
                    &p,
                    c + vec2(0., h * 0.035),
                    &g.status,
                    if small { 11. } else { 14. },
                    w * 0.33,
                    Color32::from_gray(238),
                );
            }
        }
        let play = Rect::from_center_size(
            c + vec2(0., h * 0.21),
            vec2(
                if small { 88. } else { 134. },
                if small { 30. } else { 38. },
            ),
        );
        p.rect_filled(play, 19, self.accent());
        let ink = style::rgb(0x10141b);
        let at = play.left_center() + vec2(if small { 18. } else { 25. }, 0.);
        p.add(Shape::convex_polygon(
            vec![at + vec2(-3., -5.), at + vec2(5., 0.), at + vec2(-3., 5.)],
            ink,
            Stroke::NONE,
        ));
        heading(
            &p,
            play.center() + vec2(8., 0.),
            if small { "Watch" } else { "Watch live" },
            if small { 12. } else { 14. },
            play.width() - 25.,
            ink,
        );
    }
}
#[test]
fn wrap_both_directions() {
    assert_eq!(neighbor(0, -1, 4), 3);
    assert_eq!(neighbor(3, 1, 4), 0);
}

#[test]
fn swipe_thresholds() {
    assert_eq!(swipe_step(-66., 400.), 1);
    assert_eq!(swipe_step(90., 1400.), -1);
    assert_eq!(swipe_step(5., 400.), 0);
}

#[test]
fn backdrop_uses_actual_crests_on_each_side() {
    let key = Background {
        colors: [0, 0],
        crests: [None, None],
        aspect: 35,
    };
    let red = ColorImage::new([16, 16], Color32::RED);
    let blue = ColorImage::new([16, 16], Color32::BLUE);
    let img = backdrop_pixels(&key, [Some(&red), Some(&blue)]);
    let a = img[(52, 36)];
    let b = img[(268, 36)];
    assert!(a.r() > a.b() && b.b() > b.r());
    assert!(img[(160, 36)].r() < a.r());
}

#[test]
fn text_bands_protect_contrast() {
    assert!(text_shade(0.115) < 0.5);
    assert!(text_shade(0.69) < 0.5);
    assert!(text_shade(0.795) < 0.5);
    assert!(text_shade(0.42) > 0.99);
}
