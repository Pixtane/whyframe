//! Draws the scene at one moment. No state is carried between frames, so frames can be made in any order.
use crate::expr::E;
use crate::r#type::{self as ty, Layout, Mode, Spec};
use crate::scene::{ease, Dir, Kind, Obj, Scene, Sel, Tmpl, AREA, H, W};
use std::sync::Arc;
use tiny_skia::*;

pub type Rgb = [f32; 3];

pub struct Theme { pub bg: Rgb, pub ink: Rgb, pub faint: Rgb, named: [Rgb; 8] }

fn hex(h: u32) -> Rgb { [(h >> 16 & 255) as f32 / 255.0, (h >> 8 & 255) as f32 / 255.0, (h & 255) as f32 / 255.0] }
pub fn theme(name: &str) -> Theme {
    // blue orange green red purple yellow teal gray
    if name == "paper" {
        Theme { bg: hex(0xfaf6ee), ink: hex(0x23262f), faint: hex(0xc9c4b8),
            named: [0x1d6fc2, 0xc8620b, 0x23874b, 0xc93a3a, 0x7a4fc0, 0xa87900, 0x0f8585, 0x767268].map(hex) }
    } else {
        Theme { bg: hex(0x12151c), ink: hex(0xf0ede6), faint: hex(0x3a4050),
            named: [0x5fb0ff, 0xffa552, 0x7bd88f, 0xff7272, 0xc6a0ff, 0xffd866, 0x5fd4cf, 0x949aab].map(hex) }
    }
}
impl Theme {
    pub fn get(&self, n: &str) -> Rgb {
        crate::script::COLORS.iter().position(|c| *c == n).and_then(|i| self.named.get(i)).copied().unwrap_or(self.ink)
    }
}
fn mix(a: Rgb, b: Rgb, p: f32) -> Rgb { [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * p) }

/// Everything visible at one moment, plus boxes of the text for the layout checks.
pub struct Canvas<'a> {
    pub pm: &'a mut Pixmap,
    k: f32,
    th: Theme,
    global: f32,
    pub boxes: Vec<(String, usize, [f32; 4])>,
}

type P2 = (f32, f32);

impl Canvas<'_> {
    fn paint(&self, c: Rgb, a: f32) -> Paint<'static> {
        let a = (a * self.global).clamp(0.0, 1.0);
        Paint { shader: Shader::SolidColor(Color::from_rgba(c[0], c[1], c[2], a).unwrap()), anti_alias: true, ..Default::default() }
    }
    fn fill(&mut self, p: &Path, ts: Transform, c: Rgb, a: f32) {
        if a * self.global < 0.004 { return }
        let paint = self.paint(c, a);
        self.pm.fill_path(p, &paint, FillRule::Winding, ts.post_scale(self.k, self.k), None);
    }
    fn stroke(&mut self, p: &Path, ts: Transform, w: f32, c: Rgb, a: f32, dash: Option<StrokeDash>) {
        if a * self.global < 0.004 { return }
        let s = Stroke { width: w, line_cap: LineCap::Round, line_join: LineJoin::Round, dash, ..Default::default() };
        let paint = self.paint(c, a);
        self.pm.stroke_path(p, &paint, &s, ts.post_scale(self.k, self.k), None);
    }
    fn lines(&mut self, runs: &[Vec<P2>], w: f32, c: Rgb, a: f32, dash: bool) {
        let mut b = PathBuilder::new();
        for r in runs {
            if r.len() < 2 { continue }
            b.move_to(r[0].0, r[0].1);
            for p in &r[1..] { b.line_to(p.0, p.1) }
        }
        if let Some(p) = b.finish() {
            let d = if dash { StrokeDash::new(vec![w * 2.6, w * 2.6], 0.0) } else { None };
            self.stroke(&p, Transform::identity(), w, c, a, d);
        }
    }
    fn poly(&mut self, pts: &[P2], c: Rgb, a: f32) {
        if pts.len() < 3 { return }
        let mut b = PathBuilder::new();
        b.move_to(pts[0].0, pts[0].1);
        for p in &pts[1..] { b.line_to(p.0, p.1) }
        b.close();
        if let Some(p) = b.finish() { self.fill(&p, Transform::identity(), c, a) }
    }
    fn disc(&mut self, c: P2, r: f32, col: Rgb, a: f32) {
        if let Some(p) = PathBuilder::from_circle(c.0, c.1, r.max(0.1)) { self.fill(&p, Transform::identity(), col, a) }
    }
    fn round_rect(&self, r: [f32; 4], q: f32) -> Option<Path> {
        let q = q.min((r[2] - r[0]) / 2.0).min((r[3] - r[1]) / 2.0).max(0.0);
        let mut b = PathBuilder::new();
        b.move_to(r[0] + q, r[1]);
        b.line_to(r[2] - q, r[1]);
        b.quad_to(r[2], r[1], r[2], r[1] + q);
        b.line_to(r[2], r[3] - q);
        b.quad_to(r[2], r[3], r[2] - q, r[3]);
        b.line_to(r[0] + q, r[3]);
        b.quad_to(r[0], r[3], r[0], r[3] - q);
        b.line_to(r[0], r[1] + q);
        b.quad_to(r[0], r[1], r[0] + q, r[1]);
        b.close();
        b.finish()
    }
    /// Draw a laid-out text with its top left corner at (x, y).
    fn text(&mut self, l: &Layout, at: P2, k: f32, c: Rgb, a: f32, halo: bool) {
        if halo {
            let bg = self.th.bg;
            for g in &l.glyphs {
                if let Some(p) = &g.path {
                    let ts = Transform::from_row(k, 0., 0., k, at.0 + g.x * k, at.1 + g.y * k);
                    self.stroke(p, ts, 12.0 / k, bg, a, None);
                }
            }
        }
        let accent = self.th.get("yellow");
        for g in &l.glyphs {
            if let Some(p) = &g.path {
                let ts = Transform::from_row(k, 0., 0., k, at.0 + g.x * k, at.1 + g.y * k);
                self.fill(p, ts, if g.accent { accent } else { c }, a);
            }
        }
    }
}

/// Maps plot coordinates to the stage.
#[derive(Clone, Copy)]
struct Map { r: [f32; 4], x: (f64, f64), y: (f64, f64) }
impl Map {
    fn p(&self, x: f64, y: f64) -> P2 {
        let fx = ((x - self.x.0) / (self.x.1 - self.x.0)).clamp(-50.0, 50.0) as f32;
        let fy = ((y - self.y.0) / (self.y.1 - self.y.0)).clamp(-50.0, 50.0) as f32;
        (self.r[0] + fx * (self.r[2] - self.r[0]), self.r[3] - fy * (self.r[3] - self.r[1]))
    }
    fn has(&self, p: P2) -> bool {
        p.0 >= self.r[0] - 1.0 && p.0 <= self.r[2] + 1.0 && p.1 >= self.r[1] - 1.0 && p.1 <= self.r[3] + 1.0
    }
    /// Cut a polyline to the plot area.
    fn clip(&self, pts: &[P2]) -> Vec<Vec<P2>> {
        let mut out: Vec<Vec<P2>> = vec![];
        for s in pts.windows(2) {
            let (a, b) = (s[0], s[1]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let (mut t0, mut t1) = (0f32, 1f32);
            let mut ok = a.0.is_finite() && a.1.is_finite() && b.0.is_finite() && b.1.is_finite();
            for (p, q) in [(-dx, a.0 - self.r[0]), (dx, self.r[2] - a.0), (-dy, a.1 - self.r[1]), (dy, self.r[3] - a.1)] {
                if p == 0.0 { if q < 0.0 { ok = false } } else {
                    let r = q / p;
                    if p < 0.0 { t0 = t0.max(r) } else { t1 = t1.min(r) }
                }
            }
            if !ok || t0 > t1 { continue }
            let (p, q) = ((a.0 + dx * t0, a.1 + dy * t0), (a.0 + dx * t1, a.1 + dy * t1));
            match out.last_mut() {
                Some(l) if t0 == 0.0 && l.last() == Some(&p) => l.push(q),
                _ => out.push(vec![p, q]),
            }
        }
        out
    }
}

fn plot_map(o: &Obj, env: &[f64]) -> Option<Map> {
    let Kind::Plot { rng, equal, .. } = &o.kind else { return None };
    let (x, y) = ((env[rng[0]], env[rng[1]]), (env[rng[2]], env[rng[3]]));
    let mut r = [o.rect[0] + 12.0, o.rect[1] + 12.0, o.rect[2] - 12.0, o.rect[3] - 12.0];
    if *equal {
        let (w, h) = (r[2] - r[0], r[3] - r[1]);
        let u = (w as f64 / (x.1 - x.0)).min(h as f64 / (y.1 - y.0));
        let (nw, nh) = ((u * (x.1 - x.0)) as f32, (u * (y.1 - y.0)) as f32);
        let (cx, cy) = ((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0);
        r = [cx - nw / 2.0, cy - nh / 2.0, cx + nw / 2.0, cy + nh / 2.0];
    }
    Some(Map { r, x, y })
}

fn nice(span: f64, px: f32) -> f64 {
    let raw = span / (px as f64 / 130.0).clamp(2.0, 10.0);
    let p = 10f64.powf(raw.log10().floor());
    let m = raw / p;
    p * if m < 1.5 { 1.0 } else if m < 3.5 { 2.0 } else if m < 7.5 { 5.0 } else { 10.0 }
}

/// Keep the first `f` (0..1) of a polyline by length.
fn trim(pts: &[P2], f: f32) -> Vec<P2> {
    if f >= 1.0 { return pts.to_vec() }
    let d = |a: P2, b: P2| ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
    let mut left = pts.windows(2).map(|w| d(w[0], w[1])).sum::<f32>() * f.max(0.0);
    let mut out = vec![pts[0]];
    for w in pts.windows(2) {
        let l = d(w[0], w[1]);
        if l >= left {
            let q = if l > 0.0 { left / l } else { 0.0 };
            out.push((w[0].0 + (w[1].0 - w[0].0) * q, w[0].1 + (w[1].1 - w[0].1) * q));
            break;
        }
        out.push(w[1]);
        left -= l;
    }
    out
}

struct Ctx<'a> { s: &'a Scene, env: Vec<f64>, t: f64 }

impl Ctx<'_> {
    fn v(&self, e: &E) -> f64 { self.s.val(e, &self.env, 0.0) }
    fn v2(&self, e: &E, x: f64, y: f64) -> f64 { e.eval(&self.env, &self.s.names.funcs, &mut [x, y, 0., 0., 0., 0., 0., 0.]) }
    fn map(&self, plot: usize) -> Map { plot_map(&self.s.objs[plot], &self.env).unwrap() }
    fn pt(&self, m: &Map, p: &(E, E)) -> P2 { m.p(self.v(&p.0), self.v(&p.1)) }
    fn color(&self, th: &Theme, o: &Obj) -> Rgb {
        let mut c = th.ink;
        for (t0, d, n) in &o.color {
            if self.t >= *t0 { c = mix(c, th.get(n), if *d == 0.0 { 1.0 } else { ease((self.t - t0) / d) as f32 }) }
        }
        c
    }
    fn pulse(&self, o: &Obj) -> f32 {
        o.pulses.iter().map(|p| {
            let q = (self.t - p) / 0.8;
            if (0.0..1.0).contains(&q) { (q * std::f64::consts::PI).sin() as f32 } else { 0.0 }
        }).fold(0.0, f32::max)
    }
    /// Where a text version sits in its box.
    fn origin(&self, o: &Obj, l: &Layout, live: bool) -> P2 {
        let (w, h) = (l.w * o.scale, l.h * o.scale);
        let x = if o.centered && !live { (o.rect[0] + o.rect[2] - w) / 2.0 } else { o.rect[0] };
        (x, (o.rect[1] + o.rect[3] - h) / 2.0)
    }
    /// Stage box of a part of an object, for frames and tags.
    fn part(&self, i: usize, sel: &Option<Sel>) -> Option<[f32; 4]> {
        let o = &self.s.objs[i];
        match &o.kind {
            Kind::Text { v } => {
                let m = &v.iter().rev().find(|v| self.t >= v.0).unwrap_or(&v[0]).2;
                let l = self.s.lay(m, &self.env);
                let (x, y) = self.origin(o, &l, m.live());
                let bb = match sel {
                    Some(Sel::Part(p, nth)) => {
                        let f = ty::find(&l, &self.s.lay(p, &self.env));
                        let r = f.get(nth.unwrap_or(1) - 1)?.clone();
                        l.glyphs[r].iter().map(|g| g.bb).reduce(ty::union)?
                    }
                    _ => [0.0, 0.0, l.w, l.h],
                };
                let k = o.scale;
                Some([x + bb[0] * k, y + bb[1] * k, x + bb[2] * k, y + bb[3] * k])
            }
            Kind::Grid { cells, boxed, index, .. } => {
                let (cw, rh, _) = self.s.grid(i, &self.env);
                let k = o.scale;
                let cols = cells[0].len();
                let from = if *boxed { index.unwrap_or(1) } else { 1 };
                let rect = |r: usize, c: usize| {
                    let (x, y) = (o.rect[0] + cw[..c].iter().sum::<f32>() * k, o.rect[1] + rh[..r].iter().sum::<f32>() * k);
                    [x, y, x + cw[c] * k, y + rh[r] * k]
                };
                let ids: Vec<(usize, usize)> = match sel {
                    Some(Sel::Index(v)) => v.iter().map(|n| { let k = (*n as i64 - from).max(0) as usize; (k / cols, k % cols) }).collect(),
                    Some(Sel::Row(r)) => (0..cols).map(|c| (r - 1, c)).collect(),
                    Some(Sel::Col(c)) => (0..cells.len()).map(|r| (r, c - 1)).collect(),
                    _ => (0..cells.len()).flat_map(|r| (0..cols).map(move |c| (r, c))).collect(),
                };
                ids.into_iter().filter(|(r, c)| *r < cells.len() && *c < cols).map(|(r, c)| rect(r, c)).reduce(ty::union)
            }
            _ => Some(o.rect),
        }
    }
    /// Colour of each glyph after all marks up to now.
    fn glyph_colors(&self, th: &Theme, o: &Obj, l: &Layout) -> Vec<Rgb> {
        let base = self.color(th, o);
        let mut c: Vec<Rgb> = l.glyphs.iter().map(|g| if g.accent { th.get("yellow") } else { base }).collect();
        for m in o.marks.iter().filter(|m| self.t >= m.t0) {
            let p = ease((self.t - m.t0) / m.dur) as f32;
            match &m.sel {
                Sel::Off => for x in &mut c { *x = mix(*x, base, p) },
                Sel::Part(t, nth) => {
                    for (i, r) in ty::find(l, &self.s.lay(t, &self.env)).into_iter().enumerate() {
                        if nth.is_none_or(|n| n == i + 1) { for g in r { c[g] = mix(c[g], th.get(&m.color), p) } }
                    }
                }
                _ => {}
            }
        }
        c
    }
}

fn label(cv: &mut Canvas, cx: &Ctx, o: &Obj, m: &Tmpl, at: P2, d: Dir, off: f32, c: Rgb, a: f32) {
    if a < 0.004 { return }
    let l = cx.s.lay(m, &cx.env);
    let n = if d.0 != 0.0 && d.1 != 0.0 { 0.75 } else { 1.0 };
    let x = at.0 + d.0 * off * n + (d.0 - 1.0) / 2.0 * l.w;
    let y = at.1 + d.1 * off * n + (d.1 - 1.0) / 2.0 * l.h;
    // text placed on a point sits inside a shape and needs no outline
    let inside = d.0 == 0.0 && d.1 == 0.0 && !matches!(o.kind, Kind::Edge { .. });
    cv.text(&l, (x, y), 1.0, c, a, !inside);
    if a > 0.5 { cv.boxes.push((o.name.clone(), o.line, [x, y, x + l.w, y + l.h])) }
}

fn arrow_head(cv: &mut Canvas, from: P2, to: P2, size: f32, c: Rgb, a: f32) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let l = (dx * dx + dy * dy).sqrt();
    if l < 1.0 { return }
    let s = size.min(l);
    let (u, v) = (dx / l * s, dy / l * s);
    cv.poly(&[to, (to.0 - u - v * 0.42, to.1 - v + u * 0.42), (to.0 - u * 0.8, to.1 - v * 0.8), (to.0 - u + v * 0.42, to.1 - v - u * 0.42)], c, a);
}

fn axes(cv: &mut Canvas, cx: &Ctx, o: &Obj, r: f32, a: f32) {
    let Kind::Plot { bare, grid, tick, pi, noticks, names, .. } = &o.kind else { return };
    let m = plot_map(o, &cx.env).unwrap();
    let (gray, faint) = (cv.th.get("gray"), cv.th.faint);
    let (w, h) = (m.r[2] - m.r[0], m.r[3] - m.r[1]);
    let zero = m.p(0.0f64.clamp(m.x.0, m.x.1), 0.0f64.clamp(m.y.0, m.y.1));
    let sx = if *pi { std::f64::consts::FRAC_PI_2 * if m.x.1 - m.x.0 > 14.0 { 2.0 } else { 1.0 } } else { tick.unwrap_or_else(|| nice(m.x.1 - m.x.0, w)) };
    let sy = nice(m.y.1 - m.y.0, h);
    let steps = |(lo, hi): (f64, f64), s: f64| ((lo / s - 1e-6).ceil() as i64..=(hi / s + 1e-6).floor() as i64).take(60).map(move |i| i as f64 * s);
    if *grid {
        for x in steps(m.x, sx) { let p = m.p(x, 0.0).0; cv.lines(&[vec![(p, m.r[1]), (p, m.r[3])]], 1.5, faint, a * r * 0.6, false) }
        for y in steps(m.y, sy) { let p = m.p(0.0, y).1; cv.lines(&[vec![(m.r[0], p), (m.r[2], p)]], 1.5, faint, a * r * 0.6, false) }
    }
    if *bare { return }
    let (cx0, cy0) = zero;
    cv.lines(&[vec![(cx0 + (m.r[0] - cx0) * r, cy0), (cx0 + (m.r[2] - cx0) * r, cy0)], vec![(cx0, cy0 + (m.r[1] - cy0) * r), (cx0, cy0 + (m.r[3] - cy0) * r)]], 2.5, gray, a * 0.8, false);
    if !*noticks {
        let spec = |src: String, mode| Spec { src, mode, size: 28, wrap: 0, center: false, bold: false, sans: cx.s.sans, uk: cx.s.uk };
        let num = |v: f64, s: f64| {
            let d = (-(s.log10() + 1e-9).floor()).max(0.0) as usize;
            let t = format!("{:.*}", d, v.abs());
            format!("{}{}", if v < 0.0 { "−" } else { "" }, if cx.s.uk { t.replace('.', ",") } else { t })
        };
        for x in steps(m.x, sx) {
            let p = m.p(x, 0.0).0;
            if x.abs() < sx * 0.01 && m.y.0 < 0.0 || p > m.r[2] - 60.0 && !names.is_empty() { continue }
            cv.lines(&[vec![(p, cy0 - 6.0), (p, cy0 + 6.0)]], 2.5, gray, a * r * 0.8, false);
            let sp = if *pi {
                let k = (x / std::f64::consts::FRAC_PI_2).round() as i64;
                let s = if k < 0 { "-" } else { "" };
                let k = k.abs();
                spec(match (k % 2, k / 2) { (0, 1) => format!("{s}pi"), (0, n) => format!("{s}{n} pi"), (_, 0) => format!("{s}pi/2"), _ => format!("{s}{k} pi/2") }, Mode::Math)
            } else { spec(num(x, sx), Mode::Text) };
            if let Ok(l) = ty::layout(&sp) { cv.text(&l, (p - l.w / 2.0, cy0 + 14.0), 1.0, gray, a * r, false) }
        }
        for y in steps(m.y, sy) {
            let p = m.p(0.0, y).1;
            if y.abs() < sy * 0.01 && m.x.0 < 0.0 { continue }
            cv.lines(&[vec![(cx0 - 6.0, p), (cx0 + 6.0, p)]], 2.5, gray, a * r * 0.8, false);
            if let Ok(l) = ty::layout(&spec(num(y, sy), Mode::Text)) { cv.text(&l, (cx0 - 14.0 - l.w, p - l.h / 2.0), 1.0, gray, a * r, false) }
        }
    }
    if let Some(n) = names.first() { label(cv, cx, o, n, (m.r[2], cy0), Dir(-1.0, 1.0), 20.0, gray, a * r) }
    if let Some(n) = names.get(1) { label(cv, cx, o, n, (cx0, m.r[1]), Dir(1.0, 1.0), 20.0, gray, a * r) }
}

/// Samples of y = e(x) as stage points, broken at gaps and poles.
fn sample(cx: &Ctx, m: &Map, e: &E, a: f64, b: f64) -> Vec<Vec<P2>> {
    let n = (((b - a) / (m.x.1 - m.x.0)).abs() * (m.r[2] - m.r[0]) as f64 / 3.0).clamp(2.0, 1200.0) as usize;
    let h = m.r[3] - m.r[1];
    let mut runs = vec![vec![]];
    for i in 0..=n {
        let x = a + (b - a) * i as f64 / n as f64;
        let y = cx.s.val(e, &cx.env, x);
        if !y.is_finite() { runs.push(vec![]); continue }
        let p = m.p(x, y);
        let jump = runs.last().and_then(|r: &Vec<P2>| r.last()).is_some_and(|q| (q.1 - p.1).abs() > h * 1.5 && (q.1 < m.r[1]) != (p.1 < m.r[1]) && (q.1 > m.r[3] || p.1 > m.r[3]));
        if jump { runs.push(vec![]) }
        runs.last_mut().unwrap().push(p);
    }
    runs
}

fn draw_obj(cv: &mut Canvas, cx: &Ctx, i: usize) {
    let o = &cx.s.objs[i];
    let (r, a) = (o.reveal.at(cx.t) as f32, o.fade.at(cx.t) as f32);
    if r <= 0.0 || a <= 0.0 { return }
    let c = cx.color(&cv.th, o);
    let pu = cx.pulse(o);
    let id = Transform::identity();
    match &o.kind {
        Kind::Plot { .. } => axes(cv, cx, o, r, a),
        Kind::Curve { plot, e, x0, x1, width, dash, label: lb, at, dir } => {
            let m = cx.map(*plot);
            let (lo, hi) = (cx.v(x0), cx.v(x1));
            let (lo, hi) = (lo.max(m.x.0), hi.min(m.x.1));
            if lo >= hi { return }
            let end = lo + (hi - lo) * r as f64;
            let runs: Vec<Vec<P2>> = sample(cx, &m, e, lo, end).iter().flat_map(|p| m.clip(p)).collect();
            cv.lines(&runs, width * (1.0 + pu), c, a, *dash);
            if let Some(l) = lb {
                let p = match at {
                    Some(x) => { let x = cx.v(x); Some(m.p(x, cx.s.val(e, &cx.env, x))) }
                    None => runs.last().and_then(|r| r.last()).map(|p| (p.0.min(m.r[2] - 60.0), p.1.max(m.r[1] + 40.0))),
                };
                if let Some(p) = p.filter(|p| m.has(*p)) { label(cv, cx, o, l, p, *dir, 26.0, c, a * ((r - 0.8) * 5.0).max(0.0)) }
            }
        }
        Kind::Param { plot, p, t0, t1, width, dash } => {
            let m = cx.map(*plot);
            let (lo, hi) = (cx.v(t0), cx.v(t1));
            let hi = lo + (hi - lo) * r as f64;
            let pts: Vec<P2> = (0..=600).map(|i| { let t = lo + (hi - lo) * i as f64 / 600.0; m.p(cx.s.val(&p.0, &cx.env, t), cx.s.val(&p.1, &cx.env, t)) }).collect();
            cv.lines(&m.clip(&pts), width * (1.0 + pu), c, a, *dash);
        }
        Kind::Area { plot, a: f, b: g, x0, x1 } => {
            let m = cx.map(*plot);
            let (lo, hi) = (cx.v(x0).max(m.x.0), cx.v(x1).min(m.x.1));
            if lo >= hi { return }
            let hi = lo + (hi - lo) * r as f64;
            let n = 800;
            let y = |e: &E, x: f64| { let v = cx.s.val(e, &cx.env, x); (x, if v.is_finite() { v.clamp(m.y.0, m.y.1) } else { 0.0 }) };
            let xs = (0..=n).map(|i| lo + (hi - lo) * i as f64 / n as f64);
            let mut pts: Vec<P2> = xs.clone().map(|x| { let q = y(f, x); m.p(q.0, q.1) }).collect();
            pts.extend(xs.rev().map(|x| { let q = y(g, x); m.p(q.0, q.1) }));
            cv.poly(&pts, c, a * (0.3 + 0.25 * pu));
        }
        Kind::Rects { plot, e, n, x0, x1, at } => {
            let m = cx.map(*plot);
            let (lo, hi) = (cx.v(x0), cx.v(x1));
            let n = cx.v(n).round().clamp(1.0, 400.0);
            let (dx, at) = ((hi - lo) / n, cx.v(at));
            for k in 0..n as usize {
                let x = lo + dx * k as f64;
                let grow = ease((r as f64 * (n + n / 2.0) - k as f64) / (n / 2.0));
                let y = cx.s.val(e, &cx.env, x + at * dx) * grow;
                let (p, q) = (m.p(x, 0.0), m.p(x + dx, y.clamp(m.y.0, m.y.1)));
                let pts = [p, (p.0, q.1), q, (q.0, p.1)];
                cv.poly(&pts, c, a * 0.35);
                if (q.0 - p.0).abs() > 5.0 { cv.lines(&[vec![pts[0], pts[1], pts[2], pts[3]]], 2.0, c, a * grow as f32, false) }
            }
        }
        Kind::Mesh { plot, p, step } => {
            let m = cx.map(*plot);
            let (sx, sy) = (m.x.1 - m.x.0, m.y.1 - m.y.0);
            let (nx, ny) = (((sx * 0.8 + m.x.1.abs().max(m.x.0.abs())) / step).ceil().min(40.0) as i64, ((sy * 0.8 + m.y.1.abs().max(m.y.0.abs())) / step).ceil().min(40.0) as i64);
            for flip in [false, true] {
                let (n, len) = if flip { (ny, nx) } else { (nx, ny) };
                for k in -n..=n {
                    let q = 120;
                    let pts: Vec<P2> = (0..=q).map(|j| {
                        let u = k as f64 * step;
                        let v = (j as f64 / q as f64 * 2.0 - 1.0) * len as f64 * step * r as f64;
                        let (x, y) = if flip { (v, u) } else { (u, v) };
                        m.p(cx.v2(&p.0, x, y), cx.v2(&p.1, x, y))
                    }).collect();
                    cv.lines(&m.clip(&pts), if k == 0 { 4.0 } else { 2.0 }, c, a * if k == 0 { 1.0 } else { 0.5 }, false);
                }
            }
        }
        Kind::Field { plot, p, step } => {
            let m = cx.map(*plot);
            let cells = |(lo, hi): (f64, f64)| ((lo / step).ceil() as i64..=(hi / step).floor() as i64).take(60);
            for i in cells(m.x) { for j in cells(m.y) {
                let (x, y) = (i as f64 * step, j as f64 * step);
                let (u, v) = (cx.v2(&p.0, x, y), cx.v2(&p.1, x, y));
                let l = (u * u + v * v).sqrt();
                if !l.is_finite() || l < 1e-9 { continue }
                let s = step * 0.9 * (l / (l + 1.0)) / l * r as f64;
                let (f, t) = (m.p(x - u * s / 2.0, y - v * s / 2.0), m.p(x + u * s / 2.0, y + v * s / 2.0));
                let al = a * (0.35 + 0.65 * (l / (l + 1.0)) as f32);
                cv.lines(&[vec![f, ((f.0 + t.0 * 3.0) / 4.0, (f.1 + t.1 * 3.0) / 4.0)]], 3.0, c, al, false);
                arrow_head(cv, f, t, 14.0, c, al);
            } }
        }
        Kind::Dot { plot, p, label: lb, dir, open } => {
            let m = cx.map(*plot);
            let q = cx.pt(&m, p);
            if !m.has(q) { return }
            let rad = 11.0 * r * (1.0 + 0.6 * pu);
            let bg = cv.th.bg;
            cv.disc(q, rad + 4.0, bg, a);
            cv.disc(q, rad, c, a);
            if *open { cv.disc(q, rad - 4.0, bg, a) }
            if let Some(l) = lb { label(cv, cx, o, l, q, *dir, 24.0, c, a * r) }
        }
        Kind::Seg { plot, pts, arrow, dash, width, label: lb, dir, closed, fill } => {
            let m = cx.map(*plot);
            let mut q: Vec<P2> = pts.iter().map(|p| cx.pt(&m, p)).collect();
            if q.iter().any(|p| !p.0.is_finite() || !p.1.is_finite()) { return }
            if *fill { cv.poly(&q, c, a * r * (0.28 + 0.25 * pu)) }
            if *closed { q.push(q[0]) }
            let mid = q.iter().take(pts.len()).fold((0.0, 0.0), |s, p| (s.0 + p.0 / pts.len() as f32, s.1 + p.1 / pts.len() as f32));
            let shown = trim(&q, r);
            if *arrow && shown.len() > 1 {
                let (f, t) = (shown[shown.len() - 2], shown[shown.len() - 1]);
                let l = ((t.0 - f.0).powi(2) + (t.1 - f.1).powi(2)).sqrt().max(1.0);
                let cut = 14f32.min(l) / l;
                let mut body = shown.clone();
                *body.last_mut().unwrap() = (t.0 - (t.0 - f.0) * cut, t.1 - (t.1 - f.1) * cut);
                cv.lines(&[body], width * (1.0 + pu), c, a, *dash);
                arrow_head(cv, f, t, 24.0, c, a);
            } else { cv.lines(&m.clip(&shown), width * (1.0 + pu), c, a, *dash) }
            if let Some(l) = lb {
                let d = if *closed { Dir(0.0, 0.0) } else { *dir };
                // a label leaves once its shape gets too small for it
                let mut a = a;
                if *closed {
                    let t = cx.s.lay(l, &cx.env);
                    let side = |f: fn(&P2) -> f32| q.iter().map(f).fold(f32::MIN, f32::max) - q.iter().map(f).fold(f32::MAX, f32::min);
                    let room = (side(|p| p.0) / (t.w + 12.0)).min(side(|p| p.1) / (t.h + 12.0));
                    a *= ((room - 0.9) * 8.0).clamp(0.0, 1.0);
                }
                label(cv, cx, o, l, mid, d, 18.0, if *closed { cv.th.ink } else { c }, a * r)
            }
        }
        Kind::Circle { plot, c: ct, r: rad, fill, dash } => {
            let m = cx.map(*plot);
            let (x, y, q) = (cx.v(&ct.0), cx.v(&ct.1), cx.v(rad));
            let pts: Vec<P2> = (0..=160).map(|i| { let t = i as f64 / 160.0 * std::f64::consts::TAU; m.p(x + q * t.cos(), y + q * t.sin()) }).collect();
            if *fill { cv.poly(&pts, c, a * r * 0.28) }
            cv.lines(&m.clip(&trim(&pts, r)), 4.0 * (1.0 + pu), c, a, *dash);
        }
        Kind::Angle { plot, v, a: p, b: q, label: lb } => {
            let m = cx.map(*plot);
            let (v, p, q) = (cx.pt(&m, v), cx.pt(&m, p), cx.pt(&m, q));
            let (s, e) = ((p.1 - v.1).atan2(p.0 - v.0), (q.1 - v.1).atan2(q.0 - v.0));
            let pi = std::f32::consts::PI;
            let d = (e - s + 3.0 * pi).rem_euclid(2.0 * pi) - pi;
            let rad = 54.0;
            let arc: Vec<P2> = (0..=40).map(|i| { let t = s + d * r * i as f32 / 40.0; (v.0 + rad * t.cos(), v.1 + rad * t.sin()) }).collect();
            let mut wedge = arc.clone();
            wedge.push(v);
            cv.poly(&wedge, c, a * 0.25);
            cv.lines(&[arc], 4.0, c, a, false);
            if let Some(l) = lb {
                let t = s + d / 2.0;
                label(cv, cx, o, l, (v.0 + (rad + 34.0) * t.cos(), v.1 + (rad + 34.0) * t.sin()), Dir(0., 0.), 0.0, c, a * r)
            }
        }
        Kind::Brace { plot, a: p, b: q, label: lb } => {
            let m = cx.map(*plot);
            let (p, q) = (cx.pt(&m, p), cx.pt(&m, q));
            let len = ((q.0 - p.0).powi(2) + (q.1 - p.1).powi(2)).sqrt();
            if len < 4.0 { return }
            let u = ((q.0 - p.0) / len, (q.1 - p.1) / len);
            let n = (u.1, -u.0);
            let h = 26f32.min(len / 2.0);
            let at = |s: f32, k: f32| (p.0 + u.0 * s + n.0 * (12.0 + k), p.1 + u.1 * s + n.1 * (12.0 + k));
            let mut b = PathBuilder::new();
            let (s0, mid) = (at(0.0, 0.0), at(len / 2.0, h));
            b.move_to(s0.0, s0.1);
            for (x1, y1, x2, y2) in [(0.0, h / 2.0, h / 2.0, h / 2.0)] { let (c1, e1) = (at(x1, y1), at(x2, y2)); b.quad_to(c1.0, c1.1, e1.0, e1.1) }
            let e = at(len / 2.0 - h / 2.0, h / 2.0);
            b.line_to(e.0, e.1);
            let k1 = at(len / 2.0, h / 2.0);
            b.quad_to(k1.0, k1.1, mid.0, mid.1);
            let e = at(len / 2.0 + h / 2.0, h / 2.0);
            b.quad_to(k1.0, k1.1, e.0, e.1);
            let e = at(len - h / 2.0, h / 2.0);
            b.line_to(e.0, e.1);
            let (k2, e) = (at(len, h / 2.0), at(len, 0.0));
            b.quad_to(k2.0, k2.1, e.0, e.1);
            if let Some(path) = b.finish() { cv.stroke(&path, id, 4.0 * (1.0 + pu), c, a * r, None) }
            if let Some(l) = lb {
                let side = Dir(if n.0.abs() > 0.38 { n.0.signum() } else { 0.0 }, if n.1.abs() > 0.38 { n.1.signum() } else { 0.0 });
                label(cv, cx, o, l, mid, side, 16.0, c, a * r)
            }
        }
        Kind::Note { plot, p, text, dir } => {
            let m = cx.map(*plot);
            let q = cx.pt(&m, p);
            if m.has(q) { label(cv, cx, o, text, q, *dir, 18.0, c, a * r) }
        }
        Kind::Edge { a: x, b: y, arrow, dash, label: lb } => {
            let pos = |i: usize| match &cx.s.objs[i].kind { Kind::Node { plot, p, .. } => cx.pt(&cx.map(*plot), p), _ => (0.0, 0.0) };
            let (p, q) = (pos(*x), pos(*y));
            let l = ((p.0 - q.0).powi(2) + (p.1 - q.1).powi(2)).sqrt().max(1.0);
            let u = ((q.0 - p.0) / l, (q.1 - p.1) / l);
            let (s, e) = ((p.0 + u.0 * 40.0, p.1 + u.1 * 40.0), (q.0 - u.0 * 40.0, q.1 - u.1 * 40.0));
            let e = (s.0 + (e.0 - s.0) * r, s.1 + (e.1 - s.1) * r);
            cv.lines(&[vec![s, if *arrow { (e.0 - u.0 * 14.0, e.1 - u.1 * 14.0) } else { e }]], 4.0 * (1.0 + pu), c, a, *dash);
            if *arrow { arrow_head(cv, s, e, 24.0, c, a) }
            if let Some(t) = lb { label(cv, cx, o, t, ((p.0 + q.0) / 2.0, (p.1 + q.1) / 2.0), Dir(0., 0.), 0.0, cv.th.ink, a * r) }
        }
        Kind::Node { plot, p, text } => {
            let q = cx.pt(&cx.map(*plot), p);
            let rad = 40.0 * r * (1.0 + 0.25 * pu);
            let bg = cv.th.bg;
            cv.disc(q, rad, bg, a);
            cv.disc(q, rad, c, a * 0.22);
            if let Some(p) = PathBuilder::from_circle(q.0, q.1, rad.max(0.1)) { cv.stroke(&p, id, 4.0, c, a, None) }
            let l = cx.s.lay(text, &cx.env);
            let k = (58.0 / l.w.max(1.0)).min(1.0);
            let ink = cv.th.ink;
            cv.text(&l, (q.0 - l.w * k / 2.0, q.1 - l.h * k / 2.0), k, ink, a * r, false);
        }
        Kind::Text { v } => {
            let n = v.iter().rposition(|v| cx.t >= v.0).unwrap_or(0);
            let (t0, d, m) = &v[n];
            let l = cx.s.lay(m, &cx.env);
            let at = cx.origin(o, &l, m.live());
            let k = o.scale * (1.0 + 0.08 * pu);
            let col = cx.glyph_colors(&cv.th, o, &l);
            let place = |g: &ty::Glyph, at: P2| (at.0 + g.x * k, at.1 + g.y * k);
            let draw = |cv: &mut Canvas, g: &ty::Glyph, p: P2, k: f32, c: Rgb, a: f32| if let Some(path) = &g.path {
                cv.fill(path, Transform::from_row(k, 0., 0., k, p.0, p.1), c, a)
            };
            let q = if *d > 0.0 { ((cx.t - t0) / d).min(1.0) } else { 1.0 };
            if q < 1.0 && n > 0 {
                let ol = cx.s.lay(&v[n - 1].2, &cx.env);
                let oat = cx.origin(o, &ol, v[n - 1].2.live());
                let ocol = cx.glyph_colors(&cv.th, o, &ol);
                let pairs = ty::matching(&ol, &l);
                let e = ease(q) as f32;
                let (out, inn) = (1.0 - ease(q / 0.4) as f32, ease((q - 0.5) / 0.5) as f32);
                for (i, g) in ol.glyphs.iter().enumerate() {
                    if !pairs.iter().any(|p| p.0 == i) { draw(cv, g, place(g, oat), k, ocol[i], a * out) }
                }
                for (j, g) in l.glyphs.iter().enumerate() {
                    match pairs.iter().find(|p| p.1 == j) {
                        Some(&(i, _)) => {
                            let og = &ol.glyphs[i];
                            let (p0, p1) = (place(og, oat), place(g, at));
                            let p = (p0.0 + (p1.0 - p0.0) * e, p0.1 + (p1.1 - p0.1) * e);
                            // rules change length, letters change size
                            let c = mix(ocol[i], col[j], e);
                            if g.key == "─" {
                                let (w0, w1) = (og.bb[2] - og.bb[0], (g.bb[2] - g.bb[0]).max(0.1));
                                let sx = (w0 + (w1 - w0) * e) / w1;
                                if let Some(path) = &g.path { cv.fill(path, Transform::from_row(k * sx, 0., 0., k, p.0, p.1), c, a) }
                            } else { draw(cv, g, p, k * (og.size + (g.size - og.size) * e) / g.size, c, a) }
                        }
                        None => draw(cv, g, place(g, at), k, col[j], a * inn),
                    }
                }
            } else {
                let n = l.glyphs.len() as f32;
                for (j, g) in l.glyphs.iter().enumerate() {
                    let q = ease(((r * (n + 8.0) - j as f32) / 8.0) as f64) as f32;
                    let p = place(g, at);
                    draw(cv, g, (p.0, p.1 + 10.0 * (1.0 - q)), k, col[j], a * q);
                }
            }
            if a > 0.5 { cv.boxes.push((o.name.clone(), o.line, [at.0, at.1, at.0 + l.w * k, at.1 + l.h * k])) }
        }
        Kind::Grid { cells, rows, boxed, index } => {
            let (cw, rh, _) = cx.s.grid(i, &cx.env);
            let k = o.scale;
            let shown = rows.at(cx.t) as f32 * r;
            let cols = cells[0].len();
            // later marks replace earlier ones on the same cell
            for (mi, m) in o.marks.iter().enumerate().filter(|(_, m)| cx.t >= m.t0) {
                if matches!(m.sel, Sel::Off) { continue }
                let off = o.marks[mi + 1..].iter().filter(|n| cx.t >= n.t0 && matches!(n.sel, Sel::Off)).map(|n| ease((cx.t - n.t0) / n.dur) as f32).fold(0.0, f32::max);
                let list: Vec<Option<Sel>> = match &m.sel { Sel::Index(v) => v.iter().map(|n| Some(Sel::Index(vec![*n]))).collect(), s => vec![Some(s.clone())] };
                for s in list {
                    if let Some(b) = cx.part(i, &s) {
                        let col = cv.th.get(&m.color);
                        if let Some(p) = cv.round_rect(b, 8.0) { cv.fill(&p, id, col, a * 0.35 * (1.0 - off) * ease((cx.t - m.t0) / m.dur) as f32) }
                    }
                }
            }
            let mut y = o.rect[1];
            for (ri, row) in cells.iter().enumerate() {
                let ra = ease((shown - ri as f32) as f64) as f32 * a;
                let mut x = o.rect[0];
                for (ci, vs) in row.iter().enumerate() {
                    let (w, h) = (cw[ci] * k, rh[ri] * k);
                    if *boxed {
                        if let Some(p) = cv.round_rect([x + 3.0, y + 3.0, x + w - 3.0, y + h - 3.0], 8.0) { cv.stroke(&p, id, 3.0, c, ra * 0.7, None) }
                        if let (Some(from), 0) = (index, ri) {
                            let sp = Spec { src: format!("{}", from + ci as i64), mode: Mode::Text, size: 28, wrap: 0, center: false, bold: false, sans: false, uk: false };
                            if let Ok(l) = ty::layout(&sp) {
                                let g = cv.th.get("gray");
                                let yb = o.rect[1] + rh.iter().sum::<f32>() * k + 14.0;
                                cv.text(&l, (x + (w - l.w) / 2.0, yb), 1.0, g, ra, false)
                            }
                        }
                    }
                    let n = vs.iter().rposition(|v| cx.t >= v.0).unwrap_or(0);
                    let q = if vs[n].1 > 0.0 { ease((cx.t - vs[n].0) / vs[n].1) as f32 } else { 1.0 };
                    for (m, al) in [(Some(&vs[n].2), q), (if q < 1.0 && n > 0 { Some(&vs[n - 1].2) } else { None }, 1.0 - q)] {
                        let Some(m) = m else { continue };
                        let l = cx.s.lay(m, &cx.env);
                        let head = !*boxed && ri == 0 && cells.len() > 1;
                        let tc = if head { cv.th.get("gray") } else { c };
                        // words share a baseline across the row; fractions are centred
                        let ty = if l.glyphs.iter().any(|g| g.key == "─") { y + (h - l.h * k) / 2.0 } else { y + h / 2.0 + (0.34 * m.size as f32 - l.glyphs.first().map_or(0.0, |g| g.y)) * k };
                        cv.text(&l, (x + (w - l.w * k) / 2.0, ty), k, tc, ra * al, false);
                    }
                    x += w;
                }
                y += rh[ri] * k;
                if !*boxed && ri == 0 && cells.len() > 1 {
                    let g = cv.th.get("gray");
                    cv.lines(&[vec![(o.rect[0], y), (o.rect[0] + (x - o.rect[0]) * ra.min(1.0), y)]], 2.5, g, ra, false);
                }
            }
            let _ = cols;
            if a > 0.5 { cv.boxes.push((o.name.clone(), o.line, o.rect)) }
        }
        Kind::Code { t, lines } => {
            let k = o.scale;
            let lh = 50.0 * k;
            let faint = cv.th.faint;
            if let Some(p) = cv.round_rect(o.rect, 16.0) { cv.fill(&p, id, faint, a * r * 0.35) }
            let ms: Vec<_> = o.marks.iter().filter(|m| cx.t >= m.t0).collect();
            if let Some(m) = ms.last() {
                let row = |m: &crate::scene::Mark| match &m.sel { Sel::Index(v) => Some((v[0] as f32, *v.last().unwrap() as f32)), _ => None };
                let p = ease((cx.t - m.t0) / m.dur) as f32;
                let prev = ms.len().checked_sub(2).and_then(|i| row(ms[i]));
                if let Some((x, y)) = row(m).or(prev) {
                    let (x0, y0) = prev.unwrap_or((x, y));
                    let al = if row(m).is_none() { 1.0 - p } else if prev.is_none() { p } else { 1.0 };
                    let top = o.rect[1] + 20.0 * k;
                    let (s, e) = (x0 + (x - x0) * p, y0 + (y - y0) * p);
                    let b = [o.rect[0] + 8.0, top + (s - 1.0) * lh, o.rect[2] - 8.0, top + e * lh];
                    let col = cv.th.get(&m.color);
                    if let Some(p) = cv.round_rect(b, 8.0) { cv.fill(&p, id, col, a * al * 0.3) }
                }
            }
            for (n, line) in t.source().lines().enumerate().take(*lines) {
                if line.trim().is_empty() { continue }
                let one = Spec { src: line.trim_start().into(), mode: Mode::Code, size: 32, wrap: 0, center: false, bold: false, sans: false, uk: false };
                let Ok(l) = ty::layout(&one) else { continue };
                // sit on a common baseline: place by the first glyph's baseline
                let base = l.glyphs.first().map_or(l.h, |g| g.y);
                let indent = (line.len() - line.trim_start().len()) as f32 * 19.2;
                let ra = ease(((r * (*lines as f32 + 2.0) - n as f32) / 2.0) as f64) as f32;
                cv.text(&l, (o.rect[0] + (36.0 + indent) * k, o.rect[1] + (20.0 + 36.0) * k + n as f32 * lh - base * k), k, c, a * ra, false);
            }
            if a > 0.5 { cv.boxes.push((o.name.clone(), o.line, o.rect)) }
        }
        Kind::Box { of, sel } => {
            if let Some(b) = cx.part(*of, sel) {
                let q = 14.0;
                let b = [b[0] - q, b[1] - q, b[2] + q, b[3] + q];
                if let Some(p) = cv.round_rect(b, 12.0) {
                    let len = 2.0 * (b[2] - b[0] + b[3] - b[1]);
                    let d = if r < 1.0 { StrokeDash::new(vec![len * r + 0.1, len * 2.0], 0.0) } else { None };
                    cv.stroke(&p, id, 4.0 * (1.0 + pu), c, a, d);
                }
            }
        }
        Kind::Tag { of, sel, text, above } => {
            if let Some(b) = cx.part(*of, sel) {
                let l = cx.s.lay(text, &cx.env);
                let s = if *above { -1.0 } else { 1.0 };
                let y = if *above { b[1] - 14.0 } else { b[3] + 14.0 };
                let mid = (b[0] + b[2]) / 2.0;
                let half = (b[2] - b[0]) / 2.0 * r;
                cv.lines(&[vec![(mid - half, y - 7.0 * s), (mid - half, y), (mid + half, y), (mid + half, y - 7.0 * s)]], 3.5, c, a, false);
                let x = (mid - l.w / 2.0).clamp(AREA[0], AREA[2] - l.w);
                let ty = if *above { y - 14.0 - l.h } else { y + 14.0 };
                cv.text(&l, (x, ty), 1.0, c, a * r, true);
                if a > 0.5 { cv.boxes.push((o.name.clone(), o.line, [x, ty, x + l.w, ty + l.h])) }
            }
        }
    }
}

/// Is an object placed entirely outside its plot, where nobody can see it?
pub fn outside(s: &Scene, i: usize, t: f64) -> bool {
    let cx = Ctx { s, env: s.env(t), t };
    let (plot, pts) = match &s.objs[i].kind {
        Kind::Dot { plot, p, .. } | Kind::Note { plot, p, .. } | Kind::Node { plot, p, .. } => (*plot, vec![p]),
        Kind::Seg { plot, pts, .. } => (*plot, pts.iter().collect()),
        Kind::Brace { plot, a, b, .. } => (*plot, vec![a, b]),
        Kind::Angle { plot, v, .. } => (*plot, vec![v]),
        _ => return false,
    };
    let m = cx.map(plot);
    let q: Vec<P2> = pts.iter().map(|p| cx.pt(&m, p)).collect();
    let all = |f: &dyn Fn(&P2) -> bool| q.iter().all(f);
    all(&|p| p.0 < m.r[0] - 2.0) || all(&|p| p.0 > m.r[2] + 2.0) || all(&|p| p.1 < m.r[1] - 2.0) || all(&|p| p.1 > m.r[3] + 2.0)
}

fn layer(k: &Kind) -> u8 {
    match k {
        Kind::Mesh { .. } => 0, Kind::Area { .. } | Kind::Rects { .. } => 1, Kind::Plot { .. } => 2, Kind::Field { .. } => 3,
        Kind::Circle { .. } | Kind::Angle { .. } => 4, Kind::Seg { fill: true, .. } => 4, Kind::Curve { .. } | Kind::Param { .. } => 5,
        Kind::Seg { .. } | Kind::Edge { .. } | Kind::Brace { .. } => 6, Kind::Dot { .. } | Kind::Node { .. } => 7, _ => 8,
    }
}

/// Draw the whole picture at time `t`. Returns the text boxes seen (name, script line, box).
pub fn frame(s: &Scene, t: f64, pm: &mut Pixmap) -> Vec<(String, usize, [f32; 4])> {
    let th = theme(&s.theme);
    let bg = th.bg;
    pm.fill(Color::from_rgba(bg[0], bg[1], bg[2], 1.0).unwrap());
    let k = pm.height() as f32 / H;
    let global = 1.0 - ease((t - (s.end - 0.7)) / 0.6) as f32;
    let mut cv = Canvas { pm, k, th, global, boxes: vec![] };
    let cx = Ctx { s, env: s.env(t), t };
    let ink = cv.th.ink;
    let spec = |src: &str, size, wrap, bold| Spec { src: src.into(), mode: Mode::Text, size, wrap, center: true, bold, sans: s.sans, uk: s.uk };
    let lay = |sp: &Spec| -> Arc<Layout> { ty::layout(sp).unwrap_or_default() };

    if let Some((d, title)) = &s.title {
        if t < *d {
            let a = (ease(t / 0.6) - ease((t - d + 0.5) / 0.5)) as f32;
            let l = lay(&spec(title, 88, 1500, true));
            cv.text(&l, ((W - l.w) / 2.0, (H - l.h) / 2.0 - 20.0), 1.0, ink, a, false);
        }
    }
    let gray = cv.th.get("gray");
    let shown: Vec<_> = s.heads.iter().filter(|h| !h.2.is_empty()).collect();
    for (i, (a0, a1, name)) in shown.iter().enumerate() {
        let a = (ease((t - a0) / 0.4) - ease((t - a1) / 0.4)) as f32;
        if a <= 0.0 { continue }
        let l = lay(&spec(name, 32, 0, true));
        cv.text(&l, (AREA[0], 52.0), 1.0, gray, a, false);
        // where we are: one short bar per section
        let n = shown.len();
        if n > 1 {
            for j in 0..n {
                let x = AREA[2] - (n - j) as f32 * 40.0 + 10.0;
                cv.lines(&[vec![(x, 66.0), (x + 26.0, 66.0)]], 5.0, gray, a * if j <= i { 0.95 } else { 0.3 }, false);
            }
        }
    }

    let mut order: Vec<usize> = (0..s.objs.len()).filter(|&i| t >= s.objs[i].born && t < s.objs[i].dead).collect();
    order.sort_by_key(|&i| (layer(&s.objs[i].kind), i));
    for i in order { draw_obj(&mut cv, &cx, i) }

    for c in &s.caps {
        if t < c.t0 || t >= c.t1 { continue }
        let mut a = (ease((t - c.t0) / 0.3) - ease((t - c.t1 + 0.25) / 0.25)) as f32;
        // once the picture moves, the caption steps back
        if !s.voiced && c.ask.is_none() { a *= 1.0 - 0.3 * ease((t - c.act) / 0.4) as f32 }
        let l = lay(&spec(&c.text, 46, c.wrap, false));
        let y = 974.0 - l.h / 2.0;
        cv.text(&l, ((W - l.w) / 2.0, y), 1.0, ink, a, false);
        if let Some((r0, d)) = c.ask {
            let yellow = cv.th.get("yellow");
            let q = lay(&spec(if s.uk { "Спробуй самостійно. Став на паузу, якщо треба" } else { "Your turn. Pause if you need longer" }, 28, 0, true));
            cv.text(&q, ((W - q.w) / 2.0, y - 24.0 - q.h), 1.0, yellow, a, false);
            let left = 1.0 - ((t - r0) / d).clamp(0.0, 1.0) as f32;
            let (x, y) = (AREA[2] - 34.0, 974.0);
            let arc: Vec<P2> = (0..=90).map(|i| { let g = (i as f32 / 90.0 * left - 0.25) * std::f32::consts::TAU; (x + 30.0 * g.cos(), y + 30.0 * g.sin()) }).collect();
            if left > 0.0 { cv.lines(&[arc], 6.0, yellow, a, false) }
        }
    }
    cv.boxes
}
