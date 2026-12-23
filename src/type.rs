//! Text and formulas: laid out by Typst inside the process, returned as glyph outlines.
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use tiny_skia::{Path, PathBuilder, Transform};
use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::layout::{Frame, FrameItem};
use typst::syntax::{FileId, Source};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::visualize::{CurveItem, Geometry, Paint};
use typst::{Library, LibraryExt, World};
use typst_layout::PagedDocument;

static LIB: LazyLock<LazyHash<Library>> = LazyLock::new(|| LazyHash::new(Library::default()));
static FONTS: LazyLock<(Vec<Font>, LazyHash<FontBook>)> = LazyLock::new(|| {
    let raw: [&'static [u8]; 5] = [
        include_bytes!("../assets/Onest-400.ttf"),
        include_bytes!("../assets/Onest-600.ttf"),
        include_bytes!("../assets/STIXTwoMath.ttf"),
        include_bytes!("../assets/FiraMath.otf"),
        include_bytes!("../assets/JetBrainsMono-400.ttf"),
    ];
    let fonts: Vec<Font> = raw.iter().map(|b| Font::new(Bytes::new(*b), 0).expect("bundled font")).collect();
    let book = FontBook::from_fonts(&fonts);
    (fonts, LazyHash::new(book))
});

struct Doc(Source);
impl World for Doc {
    fn library(&self) -> &LazyHash<Library> { &LIB }
    fn book(&self) -> &LazyHash<FontBook> { &FONTS.1 }
    fn main(&self) -> FileId { self.0.id() }
    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.0.id() { Ok(self.0.clone()) } else { Err(FileError::AccessDenied) }
    }
    fn file(&self, _: FileId) -> FileResult<Bytes> { Err(FileError::AccessDenied) }
    fn font(&self, i: usize) -> Option<Font> { FONTS.0.get(i).cloned() }
    fn today(&self, _: Option<Duration>) -> Option<Datetime> { None }
}

/// One glyph or rule, ready to draw. The path is relative to (x, y).
#[derive(Clone, Debug)]
pub struct Glyph {
    /// what it says: used to match glyphs between formulas and to find parts
    pub key: String,
    pub path: Option<Arc<Path>>,
    pub x: f32,
    pub y: f32,
    pub size: f32,
    /// ink box, relative to the layout origin
    pub bb: [f32; 4],
    pub accent: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub glyphs: Vec<Glyph>,
    /// ink size; glyph positions are shifted so that ink starts at (0, 0)
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Mode { Text, Math, Code }

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Spec {
    pub src: String,
    pub mode: Mode,
    pub size: u32,
    /// wrap width in px, 0 = never wrap
    pub wrap: u32,
    pub center: bool,
    pub bold: bool,
    pub sans: bool,
    pub uk: bool,
}

type Cache = Mutex<HashMap<Spec, Result<Arc<Layout>, String>>>;
static CACHE: LazyLock<Cache> = LazyLock::new(Default::default);

const ACCENT: [u8; 3] = [1, 2, 3];

fn escape_text(s: &str) -> String {
    let (mut out, mut math) = (String::new(), false);
    for c in s.chars() {
        if c == '$' { math = !math }
        if !math && matches!(c, '#' | '@' | '<' | '>' | '_' | '[' | ']' | '`' | '~' | '/' | '\\') { out.push('\\') }
        out.push(c);
    }
    out
}

/// Lay out a string. Results are cached, so a static label costs nothing after the first frame.
pub fn layout(sp: &Spec) -> Result<Arc<Layout>, String> {
    if let Some(r) = CACHE.lock().unwrap().get(sp) { return r.clone() }
    let r = compile(sp).map(Arc::new);
    CACHE.lock().unwrap().insert(sp.clone(), r.clone());
    r
}

fn compile(sp: &Spec) -> Result<Layout, String> {
    let math = if sp.sans { "Fira Math" } else { "STIX Two Math" };
    let width = if sp.wrap == 0 { "auto".into() } else { format!("{}pt", sp.wrap) };
    let body = match sp.mode {
        Mode::Math => format!("$ {} $", sp.src),
        Mode::Text => format!("#h(0pt){}", escape_text(&sp.src)),
        Mode::Code => format!("#raw({:?}, block: true)", sp.src),
    };
    let src = format!(
        "#set page(width:{width},height:auto,margin:0pt,fill:none)\n\
         #set text(font:(\"Onest\",\"{math}\"),size:{}pt,lang:\"{}\",weight:{},hyphenate:false)\n\
         #show math.equation: set text(font:(\"{math}\",\"Onest\"),weight:400)\n\
         #show math.equation.where(block:false): it => box(it)\n\
         #show raw: set text(font:\"JetBrains Mono\",size:{}pt)\n#set raw(theme:none)\n\
         #set par(leading:{}em,spacing:{}em)\n#set align({})\n\
         #show strong: set text(weight:600,fill:rgb(1,2,3))\n{body}",
        sp.size, if sp.uk { "uk" } else { "en" }, if sp.bold { 600 } else { 400 }, sp.size,
        if sp.mode == Mode::Code { 0.75 } else { 0.62 }, 0.9, if sp.center { "center" } else { "left" },
    );
    let doc = typst::compile::<PagedDocument>(&Doc(Source::detached(src))).output.map_err(|errs| {
        let m = errs.first().map(|e| {
            let hint = e.hints.first().map(|h| format!(" ({})", h.v)).unwrap_or_default();
            format!("{}{hint}", e.message)
        });
        format!("cannot typeset `{}`: {}", sp.src, m.unwrap_or_default())
    })?;
    let mut out = Layout::default();
    if let Some(p) = doc.pages().first() { walk(&p.frame, Transform::identity(), &mut out.glyphs) }
    let bb = out.glyphs.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |a, g| union(a, g.bb));
    if bb[0] < bb[2] {
        for g in &mut out.glyphs {
            g.x -= bb[0];
            g.y -= bb[1];
            g.bb = [g.bb[0] - bb[0], g.bb[1] - bb[1], g.bb[2] - bb[0], g.bb[3] - bb[1]];
        }
        out.w = bb[2] - bb[0];
        out.h = bb[3] - bb[1];
    }
    Ok(out)
}

pub fn union(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

fn is_accent(p: &Paint) -> bool {
    matches!(p, Paint::Solid(c) if c.to_rgb().into_format::<u8, u8>().color == ACCENT.into())
}

struct Pen { b: PathBuilder, k: f32 }
impl ttf_parser::OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) { self.b.move_to(x * self.k, -y * self.k) }
    fn line_to(&mut self, x: f32, y: f32) { self.b.line_to(x * self.k, -y * self.k) }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.b.quad_to(a * self.k, -b * self.k, x * self.k, -y * self.k)
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.b.cubic_to(a * self.k, -b * self.k, c * self.k, -d * self.k, x * self.k, -y * self.k)
    }
    fn close(&mut self) { self.b.close() }
}

fn walk(f: &Frame, ts: Transform, out: &mut Vec<Glyph>) {
    for (pos, item) in f.items() {
        let at = ts.pre_translate(pos.x.to_pt() as f32, pos.y.to_pt() as f32);
        match item {
            FrameItem::Group(g) => {
                let t = &g.transform;
                let m = Transform::from_row(
                    t.sx.get() as f32, t.ky.get() as f32, t.kx.get() as f32, t.sy.get() as f32,
                    t.tx.to_pt() as f32, t.ty.to_pt() as f32,
                );
                walk(&g.frame, at.pre_concat(m), out);
            }
            FrameItem::Text(t) => {
                let size = t.size.to_pt() as f32;
                let face = t.font.ttf();
                let k = size / t.font.units_per_em() as f32;
                let mut x = 0.0;
                for g in &t.glyphs {
                    let mut pen = Pen { b: PathBuilder::new(), k };
                    face.outline_glyph(ttf_parser::GlyphId(g.id), &mut pen);
                    let gx = x + g.x_offset.at(t.size).to_pt() as f32;
                    let gy = -(g.y_offset.at(t.size).to_pt() as f32);
                    let mut p = tiny_skia::Point::from_xy(gx, gy);
                    at.map_point(&mut p);
                    let path = pen.b.finish();
                    let key = t.text.get(g.range()).unwrap_or("").to_string();
                    if let Some(path) = path {
                        let b = path.bounds();
                        out.push(Glyph {
                            key, x: p.x, y: p.y, size, accent: is_accent(&t.fill),
                            bb: [p.x + b.left(), p.y + b.top(), p.x + b.right(), p.y + b.bottom()],
                            path: Some(Arc::new(path)),
                        });
                    }
                    x += g.x_advance.at(t.size).to_pt() as f32;
                }
            }
            FrameItem::Shape(s, _) => {
                let th = s.stroke.as_ref().map(|s| s.thickness.to_pt() as f32).unwrap_or(0.0);
                let mut b = PathBuilder::new();
                match &s.geometry {
                    // rules (fraction bars, roots) become thin filled boxes
                    Geometry::Line(to) => {
                        let (x, y) = (to.x.to_pt() as f32, to.y.to_pt() as f32);
                        let l = (x * x + y * y).sqrt().max(1e-6);
                        let (nx, ny) = (-y / l * th / 2.0, x / l * th / 2.0);
                        b.move_to(nx, ny);
                        b.line_to(x + nx, y + ny);
                        b.line_to(x - nx, y - ny);
                        b.line_to(-nx, -ny);
                        b.close();
                    }
                    Geometry::Rect(sz) => {
                        if let Some(r) = tiny_skia::Rect::from_xywh(0.0, 0.0, sz.x.to_pt() as f32, sz.y.to_pt() as f32) {
                            b.push_rect(r)
                        }
                    }
                    Geometry::Curve(c) => for i in &c.0 {
                        let f = |p: &typst::layout::Point| (p.x.to_pt() as f32, p.y.to_pt() as f32);
                        match i {
                            CurveItem::Move(p) => { let p = f(p); b.move_to(p.0, p.1) }
                            CurveItem::Line(p) => { let p = f(p); b.line_to(p.0, p.1) }
                            CurveItem::Cubic(p, q, r) => {
                                let (p, q, r) = (f(p), f(q), f(r));
                                b.cubic_to(p.0, p.1, q.0, q.1, r.0, r.1)
                            }
                            CurveItem::Close => b.close(),
                        }
                    },
                }
                if let Some(path) = b.finish() {
                    let r = path.bounds();
                    out.push(Glyph {
                        key: "─".into(), x: at.tx, y: at.ty, size: 1.0, accent: false,
                        bb: [at.tx + r.left(), at.ty + r.top(), at.tx + r.right(), at.ty + r.bottom()],
                        path: Some(Arc::new(path)),
                    });
                }
            }
            _ => {}
        }
    }
}

impl Layout {
    /// Number of text lines, counted by the baselines of full-size letters.
    pub fn lines(&self) -> usize {
        let big = self.glyphs.iter().map(|g| g.size).fold(0.0, f32::max);
        let mut y: Vec<i32> = self.glyphs.iter().filter(|g| g.size == big && g.key != "─").map(|g| g.y.round() as i32).collect();
        y.sort();
        y.dedup_by(|a, b| (*a - *b).abs() < 24);
        y.len()
    }
}

/// Indices of every place where `part` occurs in `whole`, compared by what the glyphs say.
pub fn find(whole: &Layout, part: &Layout) -> Vec<std::ops::Range<usize>> {
    let (w, p) = (&whole.glyphs, &part.glyphs);
    if p.is_empty() || p.len() > w.len() { return vec![] }
    (0..=w.len() - p.len())
        .filter(|&i| w[i..i + p.len()].iter().zip(p).all(|(a, b)| a.key == b.key))
        .map(|i| i..i + p.len())
        .collect()
}

/// Longest common subsequence of two layouts: pairs (old, new) of glyphs that stay.
pub fn matching(a: &Layout, b: &Layout) -> Vec<(usize, usize)> {
    let (n, m) = (a.glyphs.len(), b.glyphs.len());
    let mut t = vec![0u32; (n + 1) * (m + 1)];
    let at = |i: usize, j: usize| i * (m + 1) + j;
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            t[at(i, j)] = if a.glyphs[i].key == b.glyphs[j].key { t[at(i + 1, j + 1)] + 1 }
                else { t[at(i + 1, j)].max(t[at(i, j + 1)]) };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, vec![]);
    while i < n && j < m {
        if a.glyphs[i].key == b.glyphs[j].key && t[at(i, j)] == t[at(i + 1, j + 1)] + 1 {
            out.push((i, j));
            i += 1;
            j += 1;
        } else if t[at(i + 1, j)] >= t[at(i, j + 1)] { i += 1 } else { j += 1 }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn m(s: &str) -> Arc<Layout> {
        layout(&Spec { src: s.into(), mode: Mode::Math, size: 48, wrap: 0, center: false, bold: false, sans: false, uk: true }).unwrap()
    }
    #[test]
    fn finds_parts_of_a_formula() {
        let w = m("cos x = 1 - x^2/2! + x^4/4!");
        assert_eq!(find(&w, &m("x^2/2!")).len(), 1);
        assert_eq!(find(&w, &m("x")).len(), 3);
        assert!(find(&w, &m("y")).is_empty());
    }
    #[test]
    fn morph_keeps_common_glyphs() {
        let (a, b) = (m("a + b"), m("a + c + b"));
        assert_eq!(matching(&a, &b).len(), a.glyphs.len());
    }
    #[test]
    fn reports_bad_math() {
        let e = layout(&Spec { src: "xy".into(), mode: Mode::Math, size: 48, wrap: 0, center: false, bold: false, sans: false, uk: false });
        assert!(e.unwrap_err().contains("cannot typeset"));
    }
}
