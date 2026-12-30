use super::*;

#[derive(Default)]
pub(super) struct Carousel {
    active: Option<(usize, String)>,
    since: f64,
    paused: Option<f64>,
    grab: f32,
    vertical: bool,
    pub(super) collapse: f32,
    suspended: Option<f64>,
    cursor: Vec2,
    order: Vec<&'static str>,
    count: usize,
    phase: i32,
    motion: Option<(f64, f32)>,
    textures: Vec<(Background, TextureHandle)>,
    pub(super) missing: Option<Instant>,
}

// Home has already filtered by local day and user preferences.
fn featured_games(games: &[Game]) -> Vec<&Game> {
    let state = if games.iter().any(|g| g.state == 1) {
        1
    } else if games.iter().any(|g| g.state == 0) {
        0
    } else {
        2
    };
    let mut selected: Vec<_> = games.iter().filter(|g| g.state == state).collect();
    if state == 2 {
        // Feeds supply scheduled start times, but no consistent end timestamp.
        selected.sort_by_key(|g| std::cmp::Reverse(g.start));
        selected.truncate(5);
    }
    selected
}

// Fractional slots keep adjoining cards a fixed distance apart through wraparound.
struct Deck {
    main: f32,
    side: f32,
    gap: f32,
}
impl Deck {
    fn new(w: f32, count: usize) -> Self {
        let side = if count < 2 {
            0.
        } else if w < 520. {
            (w * 0.085).max(24.)
        } else {
            (w * 0.135).min(210.)
        };
        let gap = if count < 2 {
            0.
        } else if w < 520. {
            6.
        } else {
            14.
        };
        Self {
            main: w - 2. * (side + gap),
            side,
            gap,
        }
    }
    fn rect(&self, area: Rect, slot: f32) -> Rect {
        let depth = slot.abs().min(1.);
        let x = depth * ((self.main + self.side) * 0.5 + self.gap)
            + (slot.abs() - 1.).max(0.) * (self.side + self.gap);
        Rect::from_center_size(
            area.center() + vec2(slot.signum() * x, 0.),
            vec2(
                self.main + (self.side - self.main) * depth,
                area.height() * (1. - 0.18 * depth),
            ),
        )
    }
}
// Closed-form underdamped response with zero initial velocity.
fn spring(t: f32) -> f32 {
    if t >= 1. {
        return 0.;
    }
    let phase = 6. * t;
    (-7. * t).exp() * (phase.cos() + 7. / 6. * phase.sin())
}
fn ease(t: f32) -> f32 {
    t * t * (3. - 2. * t)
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
// Project release speed in card widths. Never coast a full lap on a short deck.
fn fling(offset: f32, velocity: f32, width: f32, count: usize) -> i32 {
    if count < 2 {
        return 0;
    }
    let base = swipe_step(offset * width, width);
    if offset.abs() < 0.025 || velocity.signum() != offset.signum() || velocity.abs() < 450. {
        return base;
    }
    let travel = offset.abs() + velocity.abs() * 0.32 / width.max(440.);
    let steps = (travel.round() as i32).clamp(1, (count - 1).min(3) as i32);
    -offset.signum() as i32 * steps
}
fn settle(from: f32, t: f32) -> f32 {
    if from.abs() <= 1. {
        return from * spring(t);
    }
    // Coast through intermediate cards, then use the same spring for the last fraction.
    let coast = 0.60;
    if t < coast {
        let u = t / coast;
        from * (1. - u * 0.92)
    } else {
        let u = (t - coast) / (1. - coast);
        if u >= 1. {
            return 0.;
        }
        let v = 0.92 * (1. - coast) / coast;
        from * (-7. * u).exp() * (0.08 * (6. * u).cos() + ((0.56 - v) / 6.) * (6. * u).sin())
    }
}
fn visible_banner(full: Rect, top: f32) -> (Rect, f32) {
    let mut r = full;
    r.min.y = top.clamp(full.top(), full.bottom());
    let collapse = 1. - r.height() / full.height();
    (r, collapse)
}
impl Carousel {
    pub(super) fn suspend(&mut self, now: f64) {
        self.suspended.get_or_insert(now);
    }
    fn resume(&mut self, now: f64) {
        if let Some(start) = self.suspended.take() {
            let dt = (now - start).max(0.);
            self.since += dt;
            if let Some(t) = &mut self.paused {
                *t += dt;
            }
            if let Some((t, _)) = &mut self.motion {
                *t += dt;
            }
        }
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
fn score_heading(p: &Painter, at: Pos2, text: &str, size: f32, width: f32, color: Color32) {
    let mut job = eframe::egui::text::LayoutJob::simple_singleline(
        text.into(),
        FontId::new(size, FontFamily::Name("Score".into())),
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
            [size, poster::CREST].into_iter().find_map(|s| {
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
        if self.hero.textures.len() >= 10 {
            let _ = self.hero.textures.remove(0);
        }
        self.hero.textures.push((key, t));
        id
    }
}
impl App {
    pub(super) fn match_banner(&mut self, ui: &mut Ui, games: &[Game]) {
        let personal = self.page == Page::Teams;
        let featured = if personal {
            games.iter().collect()
        } else {
            featured_games(games)
        };
        // Two favourites may meet in the same fixture. Their slides still have separate identities.
        let identity = |i: usize| {
            if personal {
                (i, self.teams.owners[i].clone())
            } else {
                (featured[i].l, featured[i].id.clone())
            }
        };
        let Some(first) = featured.first() else {
            self.hero.collapse = 0.;
            self.hero.active = None;
            self.hero.motion = None;
            return;
        };
        let count = featured.len();
        if self.hero.order != self.selection.order
            || self.hero.phase != first.state
            || self.hero.count != count
        {
            self.hero.order.clone_from(&self.selection.order);
            self.hero.phase = first.state;
            self.hero.count = count;
            self.hero.active = None;
            self.hero.motion = None;
        }
        let wall = ui.input(|i| i.time);
        let width = ui.available_width();
        let height = (width * 0.275)
            .clamp(224., 360.)
            .min((ui.ctx().screen_rect().height() * 0.47).max(187.));
        // Reserve a constant scroll extent and paint only the part below the fixed strip.
        let (full, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        let (r, collapse) = visible_banner(full, ui.clip_rect().top());
        self.hero.collapse = collapse;
        let visible = ui.is_rect_visible(full) && r.height() > 36.;
        let focused = ui.input(|i| i.focused && i.viewport().minimized != Some(true));
        if visible && focused {
            self.hero.resume(wall);
        } else {
            self.hero.suspend(wall);
        }
        // Maintain pointer capture past the top edge, even after the banner has faded.
        let hit = ui.interact(r, ui.id().with("featured"), Sense::click_and_drag());
        if hit.drag_started() {
            let travel = ui.input(|i| {
                i.pointer
                    .press_origin()
                    .zip(i.pointer.interact_pos())
                    .map_or(i.pointer.delta(), |(a, b)| b - a)
            });
            self.hero.vertical = count == 1 || travel.y.abs() > travel.x.abs();
        }
        if self.hero.vertical && hit.dragged() {
            let dy = hit.drag_delta().y;
            ui.ctx().input_mut(|i| i.smooth_scroll_delta.y += dy);
        }
        if self.hero.vertical && hit.drag_stopped() {
            let velocity = ui.input(|i| i.pointer.velocity().y.clamp(-2600., 2600.));
            ui.data_mut(|d| d.insert_temp(Id::new("banner-coast"), (wall, velocity)));
        }
        if !visible {
            return;
        }
        let time = self.hero.suspended.unwrap_or(wall);
        let fade = ease(((r.height() - 36.) / 64.).clamp(0., 1.));
        let mut layer = ui.new_child(UiBuilder::new().max_rect(r));
        layer.multiply_opacity(fade);
        let ui = &mut layer;
        let mut index = (0..count)
            .find(|&i| {
                self.hero.active.as_ref().is_some_and(|id| {
                    if personal {
                        id.0 == i && id.1 == self.teams.owners[i]
                    } else {
                        id.0 == featured[i].l && id.1 == featured[i].id
                    }
                })
            })
            .unwrap_or_else(|| {
                self.hero.active = Some(identity(0));
                self.hero.since = time;
                self.hero.paused = None;
                self.hero.motion = None;
                0
            });
        let deck = Deck::new(width, count);
        let center = deck.rect(r, 0.);
        let engaged = ui.rect_contains_pointer(r) || hit.dragged();
        let paused = engaged || collapse > 0.03 || !focused;
        let target = if engaged && !hit.dragged() && focused {
            ui.input(|i| i.pointer.hover_pos())
                .map_or(Vec2::ZERO, |pt| (pt - r.center()) / (r.size() * 0.5))
        } else {
            Vec2::ZERO
        };
        let delta = target - self.hero.cursor;
        self.hero.cursor += delta * (1. - (-12. * ui.input(|i| i.stable_dt)).exp());
        if focused && delta.length() > 0.006 {
            ui.ctx().request_repaint();
        }
        let reveal =
            ui.ctx()
                .animate_bool_with_time(ui.id().with("banner-controls"), engaged, 0.24);
        let pointer = hit
            .interact_pointer_pos()
            .or_else(|| ui.input(|i| i.pointer.hover_pos()));
        let hover = if count > 1 && engaged {
            [-1, 1]
                .into_iter()
                .find(|&dir| pointer.is_some_and(|pos| deck.rect(r, dir as f32).contains(pos)))
                .unwrap_or(0)
        } else {
            0
        };
        let mut offset = 0.;
        if count > 1 {
            let mut step = 0;
            if let Some((start, from)) = self.hero.motion {
                let duration = 0.56 + 0.17 * (from.abs() - 1.).max(0.) as f64;
                let t = ((time - start) / duration).clamp(0., 1.) as f32;
                offset = settle(from, t);
                if t >= 1. {
                    self.hero.motion = None;
                } else if focused {
                    ui.ctx().request_repaint();
                }
            }
            if !self.hero.vertical && (hit.dragged() || hit.drag_stopped()) {
                if hit.drag_started() {
                    self.hero.grab = offset;
                    self.hero.motion = None;
                }
                self.hero.grab += hit.drag_delta().x / center.width();
                if self.hero.grab.abs() >= 1. {
                    let whole = self.hero.grab.trunc() as i32;
                    self.hero.grab -= whole as f32;
                    index = neighbor(index, -whole, count);
                    self.hero.active = Some(identity(index));
                }
                offset = self.hero.grab;
                self.hero.since = time;
                if hit.drag_stopped() {
                    step = fling(
                        offset,
                        ui.input(|i| i.pointer.velocity().x),
                        center.width(),
                        count,
                    );
                    if step == 0 {
                        self.hero.motion = Some((time, offset));
                        ui.ctx().request_repaint();
                    }
                }
            } else if self.hero.motion.is_none() {
                if hit.clicked() {
                    step = hover;
                } else if !paused
                    && self.hero.paused.is_none()
                    && !ui.input(|i| i.pointer.any_down())
                    && time - self.hero.since >= self.ambient.interval()
                {
                    step = 1;
                }
            }
            if step != 0 {
                index = neighbor(index, step, count);
                self.hero.active = Some(identity(index));
                self.hero.since = time;
                offset += step as f32;
                self.hero.motion = Some((time, offset));
                ui.ctx().request_repaint();
            }
            if paused {
                let start = *self.hero.paused.get_or_insert(time);
                self.hero.paused = Some(start.max(self.hero.since));
            } else if let Some(start) = self.hero.paused.take() {
                self.hero.since += time - start;
            }
        }
        let p = ui.painter_at(r);
        let featured_game = featured[index];
        let mark_size = physical_size(
            (height * 0.375).min(deck.main * 0.165),
            ui.ctx().pixels_per_point(),
        );
        let color = |team: &Team, fallback| self.crest_color(ui, team, mark_size, fallback);
        self.featured_colors = Some([
            balanced_tint(color(&featured_game.a, 0x205da1)),
            balanced_tint(color(&featured_game.b, 0x614493)),
        ]);
        let visibility = 0.32 + 0.68 * reveal;
        let size = (height * 0.375).min(deck.main * 0.165);
        let anchor = -(offset.round() as i32);
        for n in anchor - 2..=anchor + 2 {
            if count == 1 && n != 0 {
                continue;
            }
            let slot = n as f32 + offset;
            if slot.abs() >= 2. {
                continue;
            }
            let card = deck.rect(r, slot);
            if !card.intersects(r) {
                continue;
            }
            let slot_id = neighbor(index, n, count);
            let g = featured[slot_id];
            let depth = slot.abs().min(1.);
            let focused = n == hover && engaged && !hit.dragged();
            let lift = ui.ctx().animate_bool_with_time(
                ui.id().with(("preview-lift", n)),
                focused && n != 0,
                0.16,
            );
            let card = card.expand2(vec2(0., lift * r.height() * 0.026));
            p.add(
                epaint::Shadow {
                    offset: [0, 4],
                    blur: 15,
                    spread: 0,
                    color: Color32::from_black_alpha((130. - depth * 70. + lift * 45.) as u8),
                }
                .as_shape(card, 18),
            );
            let mut inner = ui.new_child(UiBuilder::new().max_rect(card));
            inner.set_clip_rect(ui.clip_rect().intersect(r).intersect(card));
            let texture = self.backdrop(ui, deck.rect(full, 0.), g, size);
            // Crop toward the outer crest instead of compressing the whole backdrop.
            let span = (card.aspect_ratio() / center.aspect_ratio()).min(1.);
            let span = span * 0.94;
            let start = (1. - span) * (0.5 + slot.clamp(-1., 1.) * 0.32)
                - self.hero.cursor.x * 0.016 * (1. - depth);
            let vertical = 0.94 - 0.46 * collapse;
            let horizon = 0.5 - self.hero.cursor.y * 0.022 + 0.06 * collapse;
            // Project rounded strips into a shallow plane. The far edge recedes towards the outside.
            let mut photo = Mesh::with_texture(texture);
            let mut rim = Vec::new();
            let mut bottom = Vec::new();
            let radius = 18_f32.min(card.width() * 0.48);
            let k = slot.signum() * depth * 0.075;
            let tint = Color32::from_gray((255. - depth * (120. - lift * 82.)) as u8);
            for j in 0..=32 {
                let f = 0.5 - 0.5 * (std::f32::consts::PI * j as f32 / 32.).cos();
                let x = f * card.width();
                let z = 1. + k * (2. * f - 1.);
                let edge = (radius - x.min(card.width() - x)).max(0.);
                let cut = radius - (radius * radius - edge * edge).max(0.).sqrt();
                let half = (card.height() * 0.5 - cut) * (1. - k.abs()) / z;
                for dir in [-1., 1.] {
                    let pt = pos2(card.left() + x, card.center().y + dir * half);
                    if dir < 0. {
                        rim.push(pt);
                    } else {
                        bottom.push(pt);
                    }
                    photo.vertices.push(epaint::Vertex {
                        pos: pt,
                        uv: pos2(
                            start + span * f * (1. + k) / z,
                            horizon + dir * vertical * (0.5 - cut / card.height()),
                        ),
                        color: tint,
                    });
                }
                if j > 0 {
                    let i = 2 * j;
                    photo.add_triangle(i - 2, i - 1, i);
                    photo.add_triangle(i, i - 1, i + 1);
                }
            }
            rim.extend(bottom.into_iter().rev());
            p.add(photo);
            p.add(Shape::closed_line(
                rim,
                Stroke::new(
                    1_f32,
                    Color32::from_gray(215).gamma_multiply(0.13 + lift * 0.45 + (1. - depth) * 0.1),
                ),
            ));
            let blend = ease(((depth - 0.24) / 0.5).clamp(0., 1.));
            if blend < 1. {
                inner.multiply_opacity(1. - blend);
                self.slide(
                    &mut inner,
                    Rect::from_center_size(
                        card.center() + vec2(-slot * center.width() * 0.085, 0.),
                        center.size(),
                    ),
                    g,
                    size,
                    if personal {
                        self.teams.owners.get(slot_id).cloned()
                    } else {
                        None
                    },
                );
            }
            if blend > 0. {
                let mut preview = ui.new_child(UiBuilder::new().max_rect(card));
                preview.set_clip_rect(inner.clip_rect());
                preview.multiply_opacity(blend * (0.85 + lift * 0.15));
                self.preview(&preview, card, g, size);
            }
        }
        if count > 1 && r.height() > 180. {
            let visibility = visibility * ease(((r.height() - 180.) / 36.).clamp(0., 1.));
            let at = r.center_bottom() - vec2(0., 14.);
            let segments = count.min(7);
            let length = (deck.main * 0.32).clamp(86., 245.);
            let slot = length / segments as f32;
            let elapsed = ((self.hero.paused.unwrap_or(time) - self.hero.since)
                / self.ambient.interval())
            .clamp(0., 1.) as f32;
            for i in 0..segments {
                let bar = Rect::from_min_size(
                    at + vec2(-length / 2. + slot * i as f32 + 2., -1.5),
                    vec2(slot - 4., 3.),
                );
                p.rect_filled(bar, 2, Color32::from_gray(95).gamma_multiply(visibility));
                if i == index % segments {
                    let mut fill = bar;
                    if self.ambient.interval().is_finite() {
                        fill.set_width((elapsed * bar.width()).max(3.));
                    }
                    p.rect_filled(fill, 2, self.accent().gamma_multiply(visibility));
                }
            }
            if !paused && self.ambient.interval().is_finite() {
                ui.ctx().request_repaint_after(Duration::from_millis(32));
            }
        }
        if fade > 0.5
            && featured[index].state == 1
            && hit.clicked()
            && self.hero.motion.is_none()
            && pointer.is_some_and(|pos| center.contains(pos))
        {
            self.watch_game(featured[index]);
        }
        let cursor = if hit.dragged() {
            CursorIcon::Grabbing
        } else if hover != 0 || featured[index].state == 1 {
            CursorIcon::PointingHand
        } else if count > 1 {
            CursorIcon::Grab
        } else {
            CursorIcon::Default
        };
        hit.on_hover_cursor(cursor);
    }
    fn preview(&mut self, ui: &Ui, r: Rect, g: &Game, full: f32) {
        let p = ui.painter();
        let c = r.center();
        let w = r.width();
        let h = r.height();
        if g.state == -1 {
            let size = (w * 0.51).min(h * 0.45);
            self.logo(ui, &g.a, c, size);
            return;
        }
        let small = w < 80. || h < 128.;
        let mark = (w * 0.43).min(h * 0.22).max(8.);
        for (side, t) in [(-1., &g.a), (1., &g.b)] {
            let at = c + vec2(0., side * h * 0.205);
            let pixels = physical_size(full, ui.ctx().pixels_per_point());
            self.preload(&t.logo, pixels);
            if let Some((tex, dark, _)) = [
                pixels,
                physical_size(poster::CREST, ui.ctx().pixels_per_point()),
            ]
            .into_iter()
            .find_map(|n| self.logos.get(&(t.logo.clone(), n))?.as_ref())
            {
                let dim = tex.size_vec2();
                if *dark {
                    p.circle_filled(at, mark * 0.55, Color32::from_gray(225));
                }
                p.image(
                    tex.id(),
                    Rect::from_center_size(at, dim * (mark / dim.max_elem())),
                    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                    Color32::WHITE,
                );
            } else if !small {
                heading(p, at, &t.code, 14., w - 8., Color32::WHITE);
            }
        }
        if !small {
            heading(
                p,
                c - vec2(0., h * 0.365),
                LEAGUES[g.l].0,
                12.,
                w - 10.,
                Color32::LIGHT_GRAY,
            );
            let score = if g.state == 0 {
                g.score(false)
            } else if self.hide || g.a.score.is_empty() || g.b.score.is_empty() {
                "VS".into()
            } else {
                g.score(false)
            };
            score_heading(
                p,
                c,
                &score,
                (w * 0.14).clamp(13., 22.),
                w - 8.,
                Color32::WHITE,
            );
        }
    }
    fn slide(&mut self, ui: &mut Ui, r: Rect, g: &Game, full_size: f32, owner: Option<String>) {
        let w = r.width();
        let h = r.height();
        let small = w < 620.;
        let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(r));
        let compact = 1. - ease(((h - 108.) / 90.).clamp(0., 1.));
        let size = full_size.min(h * 0.375).min(w * 0.165);
        let foreground = p.clone();
        let mut p = p;
        let details = ease(((h - 144.) / 52.).clamp(0., 1.));
        p.multiply_opacity(details);

        let c = r.center();
        let top = r.center_top() + vec2(0., h * 0.115);
        let league = LEAGUES[g.l].0;
        if g.state == -1 {
            let logo_size = (h * 0.37).min(108.);
            self.logo(ui, &g.a, c - vec2(0., h * 0.14), logo_size);
            heading(
                &p,
                c + vec2(0., h * 0.14),
                &g.a.name,
                20.,
                w * 0.85,
                Color32::WHITE,
            );
            heading(
                &p,
                c + vec2(0., h * 0.30),
                if self.busy {
                    "Checking schedule…"
                } else {
                    "Next fixture unavailable"
                },
                14.,
                w * 0.85,
                Color32::LIGHT_GRAY,
            );
            return;
        }
        let venue = if let Some(owner) = owner {
            let t = if teams::owner(&self.fav, &key(g.l, &g.a)) == Some(&owner) {
                &g.a
            } else {
                &g.b
            };
            format!("★  {}", t.name)
        } else if g.venue.is_empty() {
            g.start.format("Start · %H:%M").to_string()
        } else {
            g.venue.clone()
        };
        let x = r.left() + if small { 13. } else { 22. };
        let pill = Rect::from_center_size(pos2(x + 27., top.y), vec2(54., 22.));
        if g.state == 1 {
            p.rect_filled(pill, 11, style::rgb(0xc62f43));
            let pulse =
                (self.hero.suspended.unwrap_or_else(|| ui.input(|i| i.time)) * 3.).sin() as f32;
            p.circle_filled(
                pill.left_center() + vec2(11., 0.),
                5. + pulse,
                Color32::from_white_alpha(60),
            );
            p.circle_filled(pill.left_center() + vec2(11., 0.), 3., Color32::WHITE);
            heading(
                &p,
                pill.center() + vec2(5., 0.),
                "LIVE",
                11.,
                37.,
                Color32::WHITE,
            );
        } else {
            let upcoming = g.state == 0;
            p.rect_filled(
                pill,
                11,
                if upcoming {
                    self.accent()
                } else {
                    Color32::from_gray(220)
                },
            );
            heading(
                &p,
                pill.center(),
                if upcoming && g.day() != today() {
                    "NEXT"
                } else if upcoming {
                    "LATER"
                } else {
                    "FINAL"
                },
                11.,
                50.,
                style::rgb(0x10141b),
            );
        }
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
            let mut meta = ui.new_child(UiBuilder::new().max_rect(r));
            meta.multiply_opacity(details);
            self.artwork(
                &meta,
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
            (if w < 440. { w - 14. } else { w * 0.52 }) - (league_x - r.left()),
            false,
            font,
            Color32::WHITE,
        );
        if w >= 440. {
            line(
                pos2(r.right() - if small { 13. } else { 22. }, top.y),
                &venue,
                w * 0.45 - 15.,
                true,
                font,
                Color32::from_gray(244),
            );
        }
        let mut p = foreground.clone();
        p.multiply_opacity(ease(((h - 100.) / 54.).clamp(0., 1.)));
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
                let at = c + vec2(
                    dir * w * (0.265 - 0.024 * compact),
                    -h * 0.075 * (1. - compact),
                );
                // Keep using the expanded texture while scrolling, including at fractional DPI.
                let key = (
                    team.logo.clone(),
                    physical_size(full_size, ui.ctx().pixels_per_point()),
                );
                self.preload(&team.logo, key.1);
                if let Some((texture, dark, _)) =
                    self.logos.get(&key).and_then(Option::as_ref).or_else(|| {
                        self.logos
                            .get(&(
                                team.logo.clone(),
                                physical_size(poster::CREST, ui.ctx().pixels_per_point()),
                            ))
                            .and_then(Option::as_ref)
                    })
                {
                    if *dark {
                        foreground.circle_filled(at, size * 0.535, Color32::from_gray(237));
                    }
                    let dim = texture.size_vec2();
                    foreground.image(
                        texture.id(),
                        Rect::from_center_size(at, dim * (size / dim.max_elem())),
                        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                        Color32::WHITE,
                    );
                } else {
                    let initials: String = team
                        .name
                        .split_whitespace()
                        .filter_map(|s| s.chars().next())
                        .take(2)
                        .collect();
                    foreground.circle_filled(at, size * 0.47, Color32::from_black_alpha(65));
                    heading(
                        &foreground,
                        at,
                        &initials,
                        size * 0.34,
                        size,
                        Color32::WHITE,
                    );
                }
                let name = if small && !team.code.is_empty() {
                    &team.code
                } else {
                    &team.name
                };
                heading(
                    &p,
                    pos2(at.x, r.top() + h * (0.69 + 0.095 * compact)),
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
                if h > 176. && summary.size().x < w * 0.30 {
                    let mut p = foreground.clone();
                    p.multiply_opacity(ease(((h - 176.) / 38.).clamp(0., 1.)));
                    p.galley(
                        (pos2(
                            at.x,
                            r.top() + h * (0.795 + compact * 0.095) + (23. - h * 0.105).max(0.),
                        ) - summary.size() / 2.)
                            .round(),
                        summary,
                        Color32::WHITE,
                    );
                }
            }
            let score = if g.state == 0 {
                g.score(false)
            } else if self.hide || g.a.score.is_empty() || g.b.score.is_empty() {
                "VS".into()
            } else {
                format!("{} – {}", g.a.score, g.b.score)
            };
            let font = (h * 0.2).min(w * 0.43 / score.chars().count() as f32);
            score_heading(
                &foreground,
                c - vec2(0., h * details * if g.state == 1 { 0.11 } else { 0.045 }),
                &score,
                font.max(13.),
                w * 0.32,
                Color32::WHITE,
            );
            if g.state == 1 && !self.hide {
                let mut p = foreground.clone();
                p.multiply_opacity(details);
                heading(
                    &p,
                    c + vec2(0., h * (0.035 + 0.15 * (1. - details))),
                    &g.status,
                    if small { 11. } else { 14. },
                    w * 0.33,
                    Color32::from_gray(238),
                );
            }
        }
        if g.state != 1 {
            let detail = if g.b.name.is_empty() {
                g.score(self.hide)
            } else if g.state == 0 {
                if g.day() == today() {
                    "Later today".to_owned()
                } else {
                    g.start.format("%a %d %b").to_string()
                }
            } else if self.hide {
                "Score hidden".to_owned()
            } else {
                "Full time".to_owned()
            };
            let mut p = foreground.clone();
            p.multiply_opacity(details);
            heading(
                &p,
                c + vec2(0., h * (0.102 + 0.055 * (1. - details))),
                &detail,
                if small { 11. } else { 14. },
                w * 0.32,
                Color32::LIGHT_GRAY,
            );
            return;
        }
        if details == 0. {
            return;
        }
        let mut p = foreground;
        p.multiply_opacity(ease(((h - 174.) / 38.).clamp(0., 1.)));
        let play = Rect::from_center_size(
            c + vec2(0., h * 0.21),
            vec2(
                if small { 88. } else { 134. },
                if small { 30. } else { 38. },
            ),
        );
        if ui.rect_contains_pointer(play) {
            for i in 1..=6 {
                p.rect_filled(
                    play.expand(i as f32 * 1.5),
                    25,
                    self.accent().gamma_multiply(0.042),
                );
            }
        }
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

#[test]
fn carousel_spacing() {
    for w in [340., 840., 1900.] {
        let r = Rect::from_min_size(Pos2::ZERO, vec2(w, 280.));
        let d = Deck::new(w, 4);
        for i in 0..=10 {
            let t = i as f32 / 10.;
            let a = d.rect(r, -t);
            let b = d.rect(r, 1. - t);
            assert!((b.left() - a.right() - d.gap).abs() < 0.001);
        }
        assert_eq!(Deck::new(w, 1).rect(r, 0.), r);
    }
}

#[test]
fn banner_priority() {
    let mut items:Vec<_>=(0..9).map(|i|{
 let mut g=parse_game(&json!({"date":format!("2026-12-27T0{i}:00Z"),"id":i.to_string(),"competitions":[{"competitors":[{},{}]}]}),0).unwrap();
 g.state=2;g
 }).collect();
    assert!(featured_games(&[]).is_empty());
    let ids = |items: &[Game]| {
        featured_games(items)
            .iter()
            .map(|g| g.id.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&items), ["8", "7", "6", "5", "4"]);
    items[7].state = 0;
    items[8].state = 0;
    assert_eq!(ids(&items), ["7", "8"]);
    items[0].state = 1;
    items[2].state = 1;
    assert_eq!(ids(&items), ["0", "2"]);
    items[0].state = 2;
    items[2].state = 2;
    assert_eq!(ids(&items), ["7", "8"]);
}

#[test]
fn spring_settles() {
    assert_eq!(spring(0.), 1.);
    assert!(spring(0.53) < 0.);
    assert!(spring(0.99).abs() < 0.002);
    assert_eq!(spring(1.), 0.);
}

// Keep very dark crests visible and limit the brightness of white kits.
pub(super) fn balanced_tint(rgb: u32) -> u32 {
    let c = style::rgb(rgb);
    let peak = c.r().max(c.g()).max(c.b()) as f32;
    if peak < 12. {
        return 0x687187;
    }
    let gain = (peak.clamp(125., 210.) / peak).min(3.);
    [c.r(), c.g(), c.b()]
        .into_iter()
        .fold(0, |v, k| (v << 8) | ((k as f32 * gain).round() as u32))
}
#[test]
fn team_tint_limits() {
    assert_eq!(balanced_tint(0xffffff), 0xd2d2d2);
    assert_eq!(balanced_tint(0x800040), 0x800040);
    assert_eq!(balanced_tint(0), 0x687187);
}

impl App {
    pub(super) fn crest_color(&self, ui: &Ui, team: &Team, mark_size: u32, fallback: u32) -> u32 {
        if let Some(tint) = team.tint {
            return tint;
        }
        let Some(Some((tex, _, img))) = self.logos.get(&(team.logo.clone(), mark_size)) else {
            return fallback;
        };
        ui.ctx().data_mut(|d| {
            *d.get_temp_mut_or_insert_with(Id::new(("crest-color", tex.id())), || {
                let mut bins = [(0u32, [0u32; 3]); 64];
                for pixel in img.pixels.iter().step_by((img.pixels.len() / 1600).max(1)) {
                    if pixel.a() < 200 {
                        continue;
                    }
                    let rgb = [pixel.r(), pixel.g(), pixel.b()];
                    if rgb.iter().max().unwrap() - rgb.iter().min().unwrap() < 35 {
                        continue;
                    }
                    let idx = rgb.iter().fold(0usize, |a, c| a * 4 + (*c as usize / 64));
                    bins[idx].0 += 1;
                    for (sum, c) in bins[idx].1.iter_mut().zip(rgb) {
                        *sum += c as u32;
                    }
                }
                let (n, sum) = bins.into_iter().max_by_key(|b| b.0).unwrap();
                if n == 0 {
                    fallback
                } else {
                    sum.into_iter().fold(0, |v, c| (v << 8) + (c / n))
                }
            })
        })
    }
}

#[test]
fn quick_swipes_coast_without_skipping_a_full_deck() {
    assert_eq!(fling(-0.05, -500., 900., 6), 1);
    assert_eq!(fling(-0.25, -6000., 900., 6), 2);
    assert_eq!(fling(0.35, 9000., 500., 9), -3);
    assert_eq!(fling(0.35, 9000., 500., 2), -1);
    assert_eq!(fling(0.03, -9000., 500., 2), 0);
    assert_eq!(fling(0.50, 9000., 500., 1), 0);
    for from in [-2.7, -1.5, 0., 0.7, 1.9, 3.] {
        assert!((settle(from, 0.) - from).abs() < 0.001);
        assert_eq!(settle(from, 1.), 0.);
        assert!((settle(from, 0.59999) - settle(from, 0.60001)).abs() < 0.001);
    }
}
#[test]
fn banner_collapses_without_changing_feed_extent() {
    let full = Rect::from_min_size(pos2(10., 50.), vec2(320., 240.));
    for top in [0., 50., 120., 270., 310.] {
        let (visible, fraction) = visible_banner(full, top);
        assert_eq!(visible.bottom(), full.bottom());
        assert!((0.0..=1.).contains(&fraction));
        assert!((visible.height() - 240. * (1. - fraction)).abs() < 0.001);
    }
}
#[test]
fn freeze_preserves_rotation_and_slide_time() {
    let mut deck = Carousel {
        since: 1.,
        paused: Some(2.),
        motion: Some((1.8, 1.)),
        ..Default::default()
    };
    deck.suspend(3.);
    deck.suspend(15.);
    deck.resume(63.);
    assert_eq!(deck.since, 61.);
    assert_eq!(deck.paused, Some(62.));
    assert_eq!(deck.motion, Some((61.8, 1.)));
}
