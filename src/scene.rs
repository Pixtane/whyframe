//! Turns a script into a timeline. Every value on screen is a pure function of time.
use crate::expr::{self, Names, E};
use crate::r#type::{self as ty, Layout, Mode, Spec};
use crate::script::{err, plain, Action, Item, Script, R};
use std::collections::HashMap;
use std::sync::Arc;

pub const W: f32 = 1920.0;
pub const H: f32 = 1080.0;
/// where content may go: left, top, right, bottom
pub const AREA: [f32; 4] = [96.0, 124.0, 1824.0, 842.0];
const GAP: f32 = 44.0;

pub fn ease(p: f64) -> f64 {
    let p = p.clamp(0.0, 1.0);
    p * p * p * (p * (6.0 * p - 15.0) + 10.0)
}

/// A number that changes over time: start value plus (start, duration, target) moves.
#[derive(Clone, Debug, Default)]
pub struct Track { pub start: f64, pub keys: Vec<(f64, f64, f64)> }
impl Track {
    pub fn new(start: f64) -> Self { Track { start, keys: vec![] } }
    pub fn at(&self, t: f64) -> f64 {
        let mut v = self.start;
        for &(t0, d, to) in &self.keys {
            if t < t0 { break }
            v = if t >= t0 + d { to } else { v + (to - v) * ease((t - t0) / d) };
        }
        v
    }
    pub fn last(&self) -> f64 { self.keys.last().map_or(self.start, |k| k.2) }
}

/// Text with live numbers: `{=expr:.3}`.
#[derive(Clone, Debug)]
pub struct Tmpl { parts: Vec<Part>, pub mode: Mode, pub size: u32, pub wrap: u32, pub center: bool, pub bold: bool }
#[derive(Clone, Debug)]
enum Part { Lit(String), Num { e: E, prec: Option<usize>, sci: bool, math: bool } }

pub struct Mark { pub t0: f64, pub dur: f64, pub sel: Sel, pub color: String }
#[derive(Clone)]
pub enum Sel { Part(Tmpl, Option<usize>), Index(Vec<usize>), Row(usize), Col(usize), Off }

pub enum Kind {
    Plot { rng: [usize; 4], bare: bool, equal: bool, grid: bool, tick: Option<f64>, pi: bool, noticks: bool, names: Vec<Tmpl> },
    Curve { plot: usize, e: E, x0: E, x1: E, width: f32, dash: bool, label: Option<Tmpl>, at: Option<E>, dir: Dir },
    Area { plot: usize, a: E, b: E, x0: E, x1: E },
    Dot { plot: usize, p: (E, E), label: Option<Tmpl>, dir: Dir, open: bool },
    Seg { plot: usize, pts: Vec<(E, E)>, arrow: bool, dash: bool, width: f32, label: Option<Tmpl>, dir: Dir, closed: bool, fill: bool },
    Circle { plot: usize, c: (E, E), r: E, fill: bool, dash: bool },
    /// parametric curve; the parameter is local 0
    Param { plot: usize, p: (E, E), t0: E, t1: E, width: f32, dash: bool },
    /// n rectangles under a curve; `mid` = where in each strip the height is taken
    Rects { plot: usize, e: E, n: E, x0: E, x1: E, at: E },
    /// a grid of the plane moved by (x, y) -> (X, Y); locals 0 and 1
    Mesh { plot: usize, p: (E, E), step: f64 },
    /// arrows of a vector field; locals 0 and 1
    Field { plot: usize, p: (E, E), step: f64 },
    Angle { plot: usize, v: (E, E), a: (E, E), b: (E, E), label: Option<Tmpl> },
    /// bracket along a segment, on its left side as you go from a to b
    Brace { plot: usize, a: (E, E), b: (E, E), label: Option<Tmpl> },
    Note { plot: usize, p: (E, E), text: Tmpl, dir: Dir },
    Node { plot: usize, p: (E, E), text: Tmpl },
    Edge { a: usize, b: usize, arrow: bool, dash: bool, label: Option<Tmpl> },
    Text { v: Vec<(f64, f64, Tmpl)> },
    Grid { cells: Vec<Vec<Vec<(f64, f64, Tmpl)>>>, rows: Track, boxed: bool, index: Option<i64> },
    Code { t: Tmpl, lines: usize },
    Box { of: usize, sel: Option<Sel> },
    Tag { of: usize, sel: Option<Sel>, text: Tmpl, above: bool },
}

#[derive(Clone, Copy, Debug)]
pub struct Dir(pub f32, pub f32);

pub struct Obj {
    pub name: String,
    pub line: usize,
    pub kind: Kind,
    pub color: Vec<(f64, f64, String)>,
    /// 0..1 how much is drawn
    pub reveal: Track,
    /// overall opacity (hide, dim)
    pub fade: Track,
    pub pulses: Vec<f64>,
    pub marks: Vec<Mark>,
    pub group: usize,
    pub place: Option<String>,
    pub born: f64,
    pub dead: f64,
    /// box on the stage, set by the layout pass (px)
    pub rect: [f32; 4],
    pub scale: f32,
    pub centered: bool,
    /// the script chose the label's side, so it is not moved automatically
    pub fixed_dir: bool,
}

pub struct Cap { pub t0: f64, pub t1: f64, pub act: f64, pub text: String, pub ask: Option<(f64, f64)>, pub line: usize, pub fresh: usize, pub wrap: u32 }

pub struct Scene {
    pub objs: Vec<Obj>,
    pub vars: Vec<Track>,
    pub names: Names,
    pub caps: Vec<Cap>,
    pub heads: Vec<(f64, f64, String)>,
    pub title: Option<(f64, String)>,
    pub end: f64,
    pub theme: String,
    pub uk: bool,
    pub sans: bool,
    pub voiced: bool,
    /// time spans in which something moves; between them frames repeat
    pub busy: Vec<(f64, f64)>,
    pub warnings: Vec<(usize, String)>,
}

/// Reading time: about 13 characters a second plus a moment to look down and up.
fn reading(s: &str) -> f64 {
    let math = s.split('$').skip(1).step_by(2).map(|m| m.chars().count()).sum::<usize>();
    (0.7 + (plain(s).chars().count() + math) as f64 / 13.0).max(1.8)
}

impl Tmpl {
    fn parse(src: &str, mode: Mode, size: u32, names: &Names) -> Result<Tmpl, String> {
        let (mut parts, mut rest, mut math) = (vec![], src, mode == Mode::Math);
        while let Some(i) = rest.find("{=") {
            let j = rest[i..].find('}').ok_or("missing } after {=")? + i;
            let lit = &rest[..i];
            if mode == Mode::Text && lit.matches('$').count() % 2 == 1 { math = !math }
            parts.push(Part::Lit(lit.into()));
            let (ex, f) = rest[i + 2..j].rsplit_once(':').unwrap_or((&rest[i + 2..j], ""));
            let sci = f.starts_with('e');
            let prec = f.trim_start_matches(['.', 'e']).parse().ok();
            if !f.is_empty() && prec.is_none() { return Err(format!("bad number format `:{f}`, use `:.3` or `:e2`")) }
            parts.push(Part::Num { e: expr::parse(ex, names, &[])?, prec, sci, math });
            rest = &rest[j + 1..];
        }
        parts.push(Part::Lit(rest.into()));
        Ok(Tmpl { parts, mode, size, wrap: 0, center: false, bold: false })
    }
    pub fn live(&self) -> bool { self.parts.len() > 1 }
    fn len(&self) -> usize {
        self.parts.iter().map(|p| match p { Part::Lit(s) => s.chars().filter(|c| !c.is_whitespace()).count(), _ => 5 }).sum()
    }
    fn first(&self) -> String { self.parts.iter().map(|p| match p { Part::Lit(s) => s.as_str(), _ => "0" }).collect() }
}

fn number(v: f64, prec: Option<usize>, sci: bool, math: bool, uk: bool) -> String {
    if !v.is_finite() { return if math { "\"—\"".into() } else { "—".into() } }
    let small = prec.is_none() && v != 0.0 && (v.abs() < 1e-3 || v.abs() >= 1e7);
    let dec = |s: String| if uk { s.replace('.', ",") } else { s };
    if sci || small {
        let ex = if v == 0.0 { 0 } else { v.abs().log10().floor() as i32 };
        let m = v / 10f64.powi(ex);
        let s = format!("\"{}\" dot 10^({ex})", dec(format!("{:.*}", prec.unwrap_or(1), m.abs())));
        let s = if v < 0.0 { format!("-{s}") } else { s };
        return if math { s } else { format!("${s}$") };
    }
    let mut s = match prec {
        Some(p) => format!("{:.*}", p, v.abs()),
        None => {
            let s = format!("{:.4}", v.abs());
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        }
    };
    let neg = v < 0.0 && s.chars().any(|c| c.is_ascii_digit() && c != '0');
    s = dec(s);
    match (math, neg) {
        (true, true) => format!("-\"{s}\""),
        (true, false) => format!("\"{s}\""),
        (false, true) => format!("−{s}"),
        _ => s,
    }
}

impl Scene {
    pub fn env(&self, t: f64) -> Vec<f64> { self.vars.iter().map(|v| v.at(t)).collect() }
    pub fn val(&self, e: &E, env: &[f64], x: f64) -> f64 {
        e.eval(env, &self.names.funcs, &mut [x, 0., 0., 0., 0., 0., 0., 0.])
    }
    pub fn spec(&self, m: &Tmpl, env: &[f64]) -> Spec {
        let mut src = String::new();
        for p in &m.parts {
            match p {
                Part::Lit(s) => src += s,
                Part::Num { e, prec, sci, math } => src += &number(self.val(e, env, 0.0), *prec, *sci, *math, self.uk),
            }
        }
        Spec { src, mode: m.mode, size: m.size, wrap: m.wrap, center: m.center, bold: m.bold, sans: self.sans, uk: self.uk }
    }
    /// Errors were reported when the scene was built, so a failed layout is just empty here.
    pub fn lay(&self, m: &Tmpl, env: &[f64]) -> Arc<Layout> { ty::layout(&self.spec(m, env)).unwrap_or_default() }
}

struct B {
    s: Scene,
    map: HashMap<String, usize>,
    group: usize,
    splits: HashMap<usize, f32>,
    t: f64,
    pace: f64,
}

fn dir(s: Option<&String>, default: &str, line: usize) -> R<Dir> {
    Ok(match s.map_or(default, |s| s.as_str()) {
        "n" => Dir(0., -1.), "s" => Dir(0., 1.), "e" => Dir(1., 0.), "w" => Dir(-1., 0.),
        "ne" => Dir(1., -1.), "nw" => Dir(-1., -1.), "se" => Dir(1., 1.), "sw" => Dir(-1., 1.),
        d => return err(line, format!("dir={d}: use n, s, e, w, ne, nw, se or sw")),
    })
}

const PLOTTED: [&str; 17] = ["param", "rects", "mesh", "field", "angle", "brace", "curve", "area", "dot", "seg", "arrow", "poly", "circle", "note", "node", "line", "path"];

impl B {
    fn ex(&self, s: &str, loc: &[&str], line: usize) -> R<E> {
        expr::parse(s, &self.s.names, loc).map_err(|msg| crate::script::Err { line, msg })
    }
    fn tmpl(&self, st: &(bool, String), size: u32, line: usize) -> R<Tmpl> {
        let mode = if st.0 { Mode::Math } else { Mode::Text };
        let t = Tmpl::parse(&st.1, mode, size, &self.s.names).map_err(|msg| crate::script::Err { line, msg })?;
        self.check(&t, line)?;
        Ok(t)
    }
    fn check(&self, t: &Tmpl, line: usize) -> R<()> {
        ty::layout(&self.s.spec(t, &self.s.env(self.t))).map(|_| ()).map_err(|msg| crate::script::Err { line, msg })
    }
    fn find(&self, n: &str, line: usize) -> R<usize> {
        match self.map.get(n) {
            Some(&i) => Ok(i),
            None => err(line, format!("nothing is called `{n}` here")),
        }
    }
    fn range(&self, s: &str, line: usize) -> R<(E, E)> {
        match s.split_once("..") {
            Some((a, b)) => Ok((self.ex(a, &[], line)?, self.ex(b, &[], line)?)),
            None => err(line, format!("`{s}` should be a range such as -2..2")),
        }
    }
    fn point(&self, s: &str, line: usize) -> R<(E, E)> { self.point_in(s, &[], line) }
    fn point_in(&self, s: &str, loc: &[&str], line: usize) -> R<(E, E)> {
        let Some(inner) = s.strip_prefix('(').and_then(|s| s.strip_suffix(')')) else {
            return err(line, format!("`{s}` should be a point such as (1, f(1))"));
        };
        let mut depth = 0;
        for (i, c) in inner.char_indices() {
            match c { '(' => depth += 1, ')' => depth -= 1,
                ',' if depth == 0 => return Ok((self.ex(&inner[..i], loc, line)?, self.ex(&inner[i + 1..], loc, line)?)),
                _ => {} }
        }
        err(line, format!("`{s}` should be a point such as (1, f(1))"))
    }
    fn sel(&self, a: &Action, words: &[String]) -> R<Option<Sel>> {
        if let Some(st) = a.strs.first() {
            let nth = words.iter().find_map(|w| w.strip_prefix('#')).and_then(|w| w.parse().ok());
            return Ok(Some(Sel::Part(self.tmpl(st, 40, a.line)?, nth)));
        }
        let Some(w) = words.first() else { return Ok(None) };
        let num = |s: &str| s.parse::<usize>().ok();
        if let Some(n) = w.strip_prefix('r').and_then(num) { return Ok(Some(Sel::Row(n))) }
        if let Some(n) = w.strip_prefix('c').and_then(num) { return Ok(Some(Sel::Col(n))) }
        let mut v = vec![];
        for p in w.split(',') {
            match p.split_once("..") {
                Some((a, b)) if num(a).is_some() && num(b).is_some() => v.extend(num(a).unwrap()..=num(b).unwrap()),
                _ => match num(p) {
                    Some(n) => v.push(n),
                    None => return err(a.line, format!("`{w}`: use a part in $...$ or \"...\", an index like 3 or 2..4, a row r2 or a column c2")),
                },
            }
        }
        Ok(Some(Sel::Index(v)))
    }

    /// Names of a family made by `each` stand for all its members.
    fn expand(&self, words: &[String]) -> Vec<String> {
        words.iter().flat_map(|w| {
            if self.map.contains_key(w) { return vec![w.clone()] }
            let pre = format!("{w}[");
            let mut v: Vec<&String> = self.map.keys().filter(|k| k.starts_with(&pre)).collect();
            v.sort_by_key(|k| self.map[*k]);
            if v.is_empty() { vec![w.clone()] } else { v.into_iter().cloned().collect() }
        }).collect()
    }

    /// Run one action at time `t`; returns how long it takes and whether it adds something new.
    fn act(&mut self, a: &Action, t: f64) -> R<(f64, bool)> {
        let line = a.line;
        let grouped;
        let mut a = a;
        if matches!(a.verb.as_str(), "hide" | "show" | "dim" | "undim" | "focus" | "pulse" | "color") {
            grouped = Action { words: self.expand(&a.words), ..a.clone() };
            a = &grouped;
        }
        let w = |i: usize| a.words.get(i).map(|s| s.as_str()).unwrap_or("");
        let need = |n: usize, how: &str| if a.words.len() < n { err(line, format!("write `{how}`")) } else { Ok(()) };
        match a.verb.as_str() {
            "let" => {
                let v = self.ex(w(1), &[], line)?;
                let v = self.s.val(&v, &self.s.env(t), 0.0);
                self.s.vars.push(Track::new(v));
                self.s.names.vars.insert(w(0).into(), self.s.vars.len() - 1);
                return Ok((0.0, false));
            }
            "fn" => {
                let Some((name, args)) = w(0).strip_suffix(')').and_then(|s| s.split_once('(')) else {
                    return err(line, "write `fn f(x) = ...`");
                };
                let args: Vec<&str> = args.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
                let body = self.ex(w(1), &args, line)?;
                self.s.names.funcs.push(expr::Func { args: args.len(), body });
                self.s.names.fns.insert(name.trim().into(), self.s.names.funcs.len() - 1);
                return Ok((0.0, false));
            }
            "set" | "zoom" => {
                let d = a.dur.unwrap_or(2.0);
                if a.kv.is_empty() { return err(line, format!("`{}` needs values such as a=2", a.verb)) }
                let env = self.s.env(t);
                for (k, v) in &a.kv {
                    let mut goals = vec![];
                    if a.verb == "zoom" {
                        let i = self.find(w(0), line)?;
                        let Kind::Plot { rng, .. } = &self.s.objs[i].kind else { return err(line, "zoom works on a plot") };
                        let (lo, hi) = self.range(v, line)?;
                        let o = match k.as_str() { "x" => 0, "y" => 2, _ => return err(line, "zoom P x=a..b y=c..d") };
                        goals.push((rng[o], self.s.val(&lo, &env, 0.0)));
                        goals.push((rng[o + 1], self.s.val(&hi, &env, 0.0)));
                    } else {
                        let Some(&i) = self.s.names.vars.get(k) else { return err(line, format!("no variable `{k}` (use `let {k} = ...` first)")) };
                        goals.push((i, self.s.val(&self.ex(v, &[], line)?, &env, 0.0)));
                    }
                    for (i, g) in goals { self.s.vars[i].keys.push((t, d, g)) }
                }
                return Ok((d, false));
            }
            "each" => {
                let (Some(k), Some(e)) = (a.words.first(), &a.each) else { return err(line, "write `each k=1..5 seg s (k,0) (k,f(k))`") };
                let env = self.s.env(t);
                let (lo, hi) = self.range(&a.words[1], line)?;
                let (lo, hi) = (self.s.val(&lo, &env, 0.0).round() as i64, self.s.val(&hi, &env, 0.0).round() as i64);
                if hi - lo > 200 { return err(line, "`each` makes at most 200 objects") }
                // the counter is a constant while its member is parsed
                let old = self.s.names.vars.get(k).copied();
                let total = e.dur.unwrap_or(1.2);
                let n = (hi - lo + 1).max(1) as f64;
                let mut end = t;
                for i in lo..=hi {
                    self.s.vars.push(Track::new(i as f64));
                    self.s.names.vars.insert(k.clone(), self.s.vars.len() - 1);
                    let mut m = (**e).clone();
                    if let Some(w) = m.words.first_mut() { *w = format!("{w}[{i}]") }
                    m.dur = Some((total / n * 2.0).min(0.6));
                    let st = t + total * (i - lo) as f64 / n;
                    let (d, _) = self.act(&m, st)?;
                    end = end.max(st + d);
                }
                match old { Some(o) => { self.s.names.vars.insert(k.clone(), o); } None => { self.s.names.vars.remove(k); } }
                return Ok((end - t, true));
            }
            "wait" => {
                let d = a.dur.or(w(0).parse().ok()).unwrap_or(1.0);
                return Ok((d, false));
            }
            "split" => {
                self.splits.insert(self.group, w(0).parse().unwrap_or(0.5));
                return Ok((0.0, false));
            }
            "clear" => {
                let d = a.dur.unwrap_or(0.5);
                self.clear(t, d);
                return Ok((d, false));
            }
            "hide" | "show" | "dim" | "undim" | "focus" | "unfocus" | "pulse" => {
                let d = a.dur.unwrap_or(0.5);
                let mut ids = vec![];
                for n in &a.words { ids.push(self.find(n, line)?) }
                if ids.is_empty() && a.verb != "unfocus" { return err(line, format!("`{}` needs a name", a.verb)) }
                if a.verb == "focus" || a.verb == "unfocus" {
                    let all: Vec<usize> = (0..self.s.objs.len()).filter(|&i| self.s.objs[i].dead > t && self.s.objs[i].born <= t).collect();
                    for i in all {
                        // a plot stays readable when something on it is in focus
                        let host = ids.iter().any(|&j| self.host(j) == Some(i));
                        let on = a.verb == "unfocus" || ids.contains(&i) || host;
                        let o = &mut self.s.objs[i];
                        if o.fade.last() > 0.0 { o.fade.keys.push((t, d, if on { 1.0 } else { 0.22 })) }
                    }
                    return Ok((d, false));
                }
                let mut shown = false;
                for i in ids {
                    let kids: Vec<usize> = (0..self.s.objs.len()).filter(|&j| j == i || self.host(j) == Some(i)).collect();
                    let o = &mut self.s.objs[i];
                    match a.verb.as_str() {
                        "pulse" => o.pulses.push(t),
                        "show" => {
                            shown = true;
                            if o.reveal.last() == 0.0 {
                                o.born = t;
                                o.reveal.keys.push((t, a.dur.unwrap_or(1.0), 1.0));
                            } else { o.fade.keys.push((t, d, 1.0)) }
                            o.dead = f64::MAX;
                        }
                        "dim" => o.fade.keys.push((t, d, 0.22)),
                        "undim" => o.fade.keys.push((t, d, 1.0)),
                        _ => for j in kids {
                            let o = &mut self.s.objs[j];
                            if o.dead > t { o.fade.keys.push((t, d, 0.0)); o.dead = t + d }
                        },
                    }
                }
                return Ok((if a.verb == "pulse" { 0.8 } else { d }, shown));
            }
            "color" => {
                let c = a.color.clone().unwrap_or("ink".into());
                for n in &a.words {
                    let i = self.find(n, line)?;
                    self.s.objs[i].color.push((t, 0.5, c.clone()));
                }
                return Ok((0.5, false));
            }
            "mark" | "unmark" => {
                need(1, "mark name $part$ red")?;
                let i = self.find(w(0), line)?;
                let sel = if a.verb == "unmark" { Sel::Off } else {
                    self.sel(a, &a.words[1..])?.ok_or(crate::script::Err { line, msg: "write `mark name $part$ red` or `mark name 3 red`".into() })?
                };
                if let (Sel::Part(p, _), Kind::Text { v }) = (&sel, &self.s.objs[i].kind) {
                    let env = self.s.env(t);
                    if ty::find(&self.s.lay(&v.last().unwrap().2, &env), &self.s.lay(p, &env)).is_empty() {
                        return err(line, format!("`{}` does not contain that part", w(0)));
                    }
                }
                self.s.objs[i].marks.push(Mark { t0: t, dur: 0.5, sel, color: a.color.clone().unwrap_or("orange".into()) });
                return Ok((0.5, false));
            }
            "morph" => {
                need(1, "morph name $new$")?;
                let Some(st) = a.strs.first() else { return err(line, "write `morph name $new$`") };
                let i = self.find(w(0), line)?;
                let Kind::Text { v } = &self.s.objs[i].kind else { return err(line, "morph works on tex and text") };
                let old = &v.last().unwrap().2;
                let (size, wrap) = (old.size, old.wrap);
                let mut m = self.tmpl(st, size, line)?;
                m.wrap = wrap;
                let d = a.dur.unwrap_or(1.2);
                if let Kind::Text { v } = &mut self.s.objs[i].kind { v.push((t, d, m)) }
                return Ok((d, true));
            }
            "rows" => {
                need(2, "rows T 3")?;
                let i = self.find(w(0), line)?;
                let n = w(1).parse::<f64>().ok();
                let (Kind::Grid { rows, .. }, Some(n)) = (&mut self.s.objs[i].kind, n) else { return err(line, "write `rows T 3` for a table T") };
                let d = a.dur.unwrap_or(0.6 * (n - rows.last()).abs().max(1.0));
                rows.keys.push((t, d, n));
                return Ok((d, true));
            }
            "put" => {
                need(2, "put A 3 \"7\"")?;
                let i = self.find(w(0), line)?;
                let Some(st) = a.strs.first() else { return err(line, "write `put A 3 \"7\"`") };
                let m = self.tmpl(st, 40, line)?;
                let n: i64 = w(1).parse().unwrap_or(-1);
                let Kind::Grid { cells, index, boxed, .. } = &mut self.s.objs[i].kind else { return err(line, "put works on cells and tables") };
                let from = if *boxed { index.unwrap_or(1) } else { 1 };
                let cols = cells[0].len() as i64;
                let k = n - from;
                match cells.get_mut((k.max(0) / cols) as usize).and_then(|r| r.get_mut((k.max(0) % cols) as usize)) {
                    Some(c) if k >= 0 => c.push((t, 0.6, m)),
                    _ => return err(line, format!("`{}` has no cell {n}", w(0))),
                }
                return Ok((0.6, true));
            }
            _ => {}
        }
        self.make(a, t)
    }

    /// The plot (or formula) an object sits on.
    fn host(&self, i: usize) -> Option<usize> {
        match &self.s.objs[i].kind {
            Kind::Curve { plot, .. } | Kind::Area { plot, .. } | Kind::Dot { plot, .. } | Kind::Seg { plot, .. }
            | Kind::Param { plot, .. } | Kind::Rects { plot, .. } | Kind::Mesh { plot, .. } | Kind::Field { plot, .. }
            | Kind::Angle { plot, .. } | Kind::Brace { plot, .. }
            | Kind::Circle { plot, .. } | Kind::Note { plot, .. } | Kind::Node { plot, .. } => Some(*plot),
            Kind::Edge { a, .. } => self.host(*a),
            Kind::Box { of, .. } | Kind::Tag { of, .. } => Some(*of),
            _ => None,
        }
    }

    fn clear(&mut self, t: f64, d: f64) {
        for o in &mut self.s.objs {
            if o.dead > t {
                if o.fade.last() > 0.0 { o.fade.keys.push((t, d, 0.0)) }
                o.dead = t + d;
            }
        }
        self.map.clear();
        self.group += 1;
    }

    /// Actions that put a new object on the stage.
    fn make(&mut self, a: &Action, t: f64) -> R<(f64, bool)> {
        let line = a.line;
        let verb = a.verb.as_str();
        let mut words = a.words.clone();
        if words.is_empty() { return err(line, format!("`{verb}` needs a name, for example `{verb} a ...`")) }
        // `edge a b` is named after its ends
        let name = if verb == "edge" { words.join("-") } else { words.remove(0) };
        let mut plot = 0;
        if PLOTTED.contains(&verb) {
            let named = words.first().and_then(|n| self.map.get(n)).copied().filter(|&i| matches!(self.s.objs[i].kind, Kind::Plot { .. }));
            plot = match named {
                Some(i) => { words.remove(0); i }
                None => match (0..self.s.objs.len()).rev().find(|&i| matches!(self.s.objs[i].kind, Kind::Plot { .. }) && self.s.objs[i].dead > t) {
                    Some(i) => i,
                    None => return err(line, format!("`{verb}` needs a plot on the stage first (`plot P x=-3..3 y=-2..2`)")),
                },
            };
        }
        let label = |b: &B, size| a.strs.first().map(|s| b.tmpl(s, size, line)).transpose();
        let kvx = |b: &B| match a.kv.get("x") {
            Some(r) => b.range(r, line),
            None => {
                let Kind::Plot { rng, .. } = &b.s.objs[plot].kind else { unreachable!() };
                Ok((E::Var(rng[0]), E::Var(rng[1])))
            }
        };
        let points = |b: &B, n: usize| -> R<Vec<(E, E)>> {
            let p = words.iter().map(|w| b.point(w, line)).collect::<R<Vec<_>>>()?;
            if p.len() < n { return err(line, format!("`{verb}` needs {n} point(s) such as (1, 2)")) }
            Ok(p)
        };
        let width = if a.flag("thin") { 2.5 } else if a.flag("thick") { 8.0 } else { 5.0 };
        let dash = a.flag("dash");
        let mut dur = 0.7;
        let mut color = "ink";
        let kind = match verb {
            "plot" => {
                let mut rng = [0; 4];
                for (k, key) in ["x", "y"].iter().enumerate() {
                    let r = match a.kv.get(*key) { Some(r) => self.range(r, line)?, None => return err(line, "write `plot P x=-3..3 y=-2..2`") };
                    let env = self.s.env(t);
                    let (lo, hi) = (self.s.val(&r.0, &env, 0.0), self.s.val(&r.1, &env, 0.0));
                    if lo >= hi { return err(line, format!("{key}: {lo} should be less than {hi}")) }
                    self.s.vars.push(Track::new(lo));
                    self.s.vars.push(Track::new(hi));
                    rng[2 * k] = self.s.vars.len() - 2;
                    rng[2 * k + 1] = self.s.vars.len() - 1;
                }
                let tk = a.kv.get("ticks").map(|s| s.as_str());
                let tick = match tk { Some("none") | Some("pi") | None => None, Some(s) => { let e = self.ex(s, &[], line)?; Some(self.s.val(&e, &[], 0.0)) } };
                let names = a.strs.iter().map(|s| self.tmpl(s, 38, line)).collect::<R<Vec<_>>>()?;
                dur = 0.9;
                Kind::Plot { rng, bare: a.flag("bare"), equal: a.flag("equal") || a.flag("bare"), grid: a.flag("grid"), tick, pi: tk == Some("pi"), noticks: tk == Some("none"), names }
            }
            "curve" => {
                let (x0, x1) = kvx(self)?;
                dur = 1.6;
                color = ["blue", "orange", "green", "purple", "red"][self.s.objs.iter().filter(|o| matches!(o.kind, Kind::Curve { .. }) && o.group == self.group).count() % 5];
                let at = a.kv.get("at").map(|s| self.ex(s, &[], line)).transpose()?;
                Kind::Curve { plot, e: self.ex(&words.join(" "), &["x"], line)?, x0, x1, width, dash, label: label(self, 42)?, at, dir: dir(a.kv.get("dir"), "n", line)? }
            }
            "area" => {
                let Some(f) = words.first() else { return err(line, "write `area s P f(x) x=0..1` or `area s P f(x) g(x) x=0..1`") };
                let (x0, x1) = kvx(self)?;
                dur = 1.0;
                color = "blue";
                let (f, g) = (self.ex(f, &["x"], line)?, words.get(1).map(|g| self.ex(g, &["x"], line)).transpose()?);
                Kind::Area { plot, a: f, b: g.unwrap_or(E::Num(0.0)), x0, x1 }
            }
            "dot" => {
                dur = 0.5;
                color = "yellow";
                Kind::Dot { plot, p: points(self, 1)?.remove(0), label: label(self, 40)?, dir: dir(a.kv.get("dir"), "ne", line)?, open: a.flag("open") }
            }
            "seg" | "line" | "arrow" | "poly" | "path" => {
                let pts = points(self, 2)?;
                color = if verb == "poly" { "blue" } else { "ink" };
                Kind::Seg { plot, pts, arrow: verb == "arrow" || a.flag("->"), dash, width: if a.flag("thick") { 8.0 } else if a.flag("thin") { 2.0 } else { 4.0 },
                    label: label(self, 40)?, dir: dir(a.kv.get("dir"), "n", line)?, closed: verb == "poly", fill: verb == "poly" || a.flag("fill") }
            }
            "circle" => {
                let Some(r) = words.get(1) else { return err(line, "write `circle c P (0,0) 1`") };
                color = "blue";
                Kind::Circle { plot, c: self.point(&words[0], line)?, r: self.ex(r, &[], line)?, fill: a.flag("fill"), dash }
            }
            "param" => {
                let Some((v, r)) = a.kv.iter().next() else { return err(line, "write `param c P (cos(t), sin(t)) t=0..2pi`") };
                let (t0, t1) = self.range(r, line)?;
                let Some(p) = words.first() else { return err(line, "write `param c P (cos(t), sin(t)) t=0..2pi`") };
                dur = 1.6;
                color = "blue";
                Kind::Param { plot, p: self.point_in(p, &[v], line)?, t0, t1, width, dash }
            }
            "rects" => {
                if words.len() < 2 { return err(line, "write `rects r P f(x) n x=0..2`") }
                let (x0, x1) = kvx(self)?;
                dur = 1.2;
                color = "blue";
                let at = self.ex(a.kv.get("at").map_or("0.5", |s| s), &[], line)?;
                Kind::Rects { plot, e: self.ex(&words[0], &["x"], line)?, n: self.ex(&words[1], &[], line)?, x0, x1, at }
            }
            "mesh" | "field" => {
                let Some(p) = words.first() else { return err(line, format!("write `{verb} g P (x + s*y, y)`")) };
                let p = self.point_in(p, &["x", "y"], line)?;
                let step = a.kv.get("step").and_then(|s| s.parse().ok()).filter(|s| *s > 0.0).unwrap_or(1.0);
                dur = 1.2;
                color = "blue";
                if verb == "mesh" { Kind::Mesh { plot, p, step } } else { Kind::Field { plot, p, step } }
            }
            "angle" => {
                let mut p = points(self, 3)?;
                color = "orange";
                Kind::Angle { plot, v: p.remove(0), a: p.remove(0), b: p.remove(0), label: label(self, 40)? }
            }
            "brace" => {
                let mut p = points(self, 2)?;
                color = "orange";
                Kind::Brace { plot, a: p.remove(0), b: p.remove(0), label: label(self, 40)? }
            }
            "note" => {
                let Some(m) = label(self, 40)? else { return err(line, "write `note n P (1,2) $...$`") };
                let d = if a.kv.contains_key("dir") { dir(a.kv.get("dir"), "n", line)? } else { Dir(0., 0.) };
                Kind::Note { plot, p: points(self, 1)?.remove(0), text: m, dir: d }
            }
            "node" => {
                let text = match label(self, 38)? { Some(m) => m, None => self.tmpl(&(false, name.clone()), 38, line)? };
                dur = 0.4;
                Kind::Node { plot, p: points(self, 1)?.remove(0), text }
            }
            "edge" => {
                if words.len() != 2 { return err(line, "write `edge a b`") }
                let (x, y) = (self.find(&words[0], line)?, self.find(&words[1], line)?);
                dur = 0.4;
                color = "gray";
                Kind::Edge { a: x, b: y, arrow: a.flag("->"), dash, label: label(self, 38)? }
            }
            "tex" | "text" => {
                let Some(st) = a.strs.first() else { return err(line, format!("write `{verb} {name} {}`", if verb == "tex" { "$...$" } else { "\"...\"" })) };
                let base = if st.0 { 68.0 } else { 46.0 };
                let k: f64 = match a.kv.get("size") { Some(s) => match s.parse() { Ok(k) => k, _ => return err(line, "size=1.2 is a factor") }, None => 1.0 };
                let mut m = self.tmpl(st, (base * k) as u32, line)?;
                m.bold = a.flag("bold");
                dur = (0.5 + 0.03 * m.len() as f64).min(1.6);
                Kind::Text { v: vec![(t, 0.0, m)] }
            }
            "table" | "cells" => {
                let boxed = verb == "cells";
                let size = if boxed { 48 } else { 44 };
                let raw: Vec<Vec<String>> = if !a.block.is_empty() {
                    a.block.iter().map(|r| crate::script::cells(r)).collect()
                } else if boxed && !words.is_empty() { vec![words.clone()] } else {
                    return err(line, format!("`{verb}` needs rows below it: `| a | b`"));
                };
                let raw: Vec<Vec<String>> = if boxed { raw.into_iter().map(|r| if r.len() == 1 { r[0].split_whitespace().map(String::from).collect() } else { r }).collect() } else { raw };
                let n = raw.iter().map(|r| r.len()).max().unwrap_or(0);
                let mut cells = vec![];
                for (i, r) in raw.iter().enumerate() {
                    if r.len() != n { return err(line + 1 + i, format!("this row has {} cells, others have {n}", r.len())) }
                    cells.push(r.iter().map(|c| Ok(vec![(0.0, 0.0, self.tmpl(&(false, c.clone()), size, line + 1 + i)?)])).collect::<R<Vec<_>>>()?);
                }
                let shown = a.kv.get("rows").and_then(|s| s.parse().ok()).unwrap_or(cells.len() as f64);
                dur = 0.5 + 0.3 * shown;
                let from = a.kv.get("from").and_then(|s| s.parse().ok()).unwrap_or(1);
                Kind::Grid { cells, rows: Track::new(shown), boxed, index: (a.flag("index") || a.kv.contains_key("from")).then_some(from) }
            }
            "code" => {
                if a.block.is_empty() { return err(line, "`code` needs lines below it: `| x = 1`") }
                let t = Tmpl { parts: vec![Part::Lit(a.block.join("\n"))], mode: Mode::Code, size: 32, wrap: 0, center: false, bold: false };
                dur = 1.0;
                Kind::Code { t, lines: a.block.len() }
            }
            "box" | "tag" => {
                let Some(n) = words.first() else { return err(line, format!("write `{verb} {name} formula $part$`")) };
                let of = self.find(n, line)?;
                color = "orange";
                let mut b = a.clone();
                let text = if verb == "tag" {
                    match b.strs.pop() { Some(s) => Some(self.tmpl(&s, 38, line)?), None => return err(line, "write `tag t formula $part$ \"meaning\"`") }
                } else { None };
                let sel = self.sel(&b, &words[1..])?;
                if let (Some(Sel::Part(p, _)), Kind::Text { v }) = (&sel, &self.s.objs[of].kind) {
                    let env = self.s.env(t);
                    if ty::find(&self.s.lay(&v.last().unwrap().2, &env), &self.s.lay(p, &env)).is_empty() {
                        return err(line, format!("`{n}` does not contain that part"));
                    }
                }
                match text { Some(text) => Kind::Tag { of, sel, text, above: a.flag("above") || a.kv.get("dir").is_some_and(|d| d == "n") }, None => Kind::Box { of, sel } }
            }
            _ => return err(line, format!("unknown action `{verb}`. Objects: plot curve param area rects dot seg arrow poly circle angle brace mesh field note node edge tex text table cells code box tag. Changes: set zoom morph mark unmark color put rows show hide dim undim focus unfocus pulse clear split wait let fn")),
        };
        let dur = a.dur.unwrap_or(dur);
        let hidden = a.flag("hidden");
        let mut reveal = Track::new(0.0);
        if !hidden { reveal.keys.push((t, dur, 1.0)) }
        if let Some(p) = &a.place {
            if !["left", "right", "center", "top", "bottom"].contains(&p.as_str()) { return err(line, format!("@{p}: use @left @right @center @top @bottom")) }
        }
        self.s.objs.push(Obj {
            name: name.clone(), line, kind, reveal, group: self.group, place: a.place.clone(), born: t, dead: f64::MAX,
            color: vec![(0.0, 0.0, a.color.clone().unwrap_or(color.into()))], fade: Track::new(1.0), pulses: vec![], marks: vec![],
            rect: [0.0; 4], scale: 1.0, centered: false, fixed_dir: a.kv.contains_key("dir"),
        });
        self.map.insert(name, self.s.objs.len() - 1);
        Ok((if hidden { 0.0 } else { dur }, !hidden))
    }

    /// Geometry without axes fills its place: shrink or grow the range to what is ever drawn on it.
    fn fit(&mut self) {
        for p in 0..self.s.objs.len() {
            let Kind::Plot { rng, bare: true, .. } = self.s.objs[p].kind else { continue };
            if rng.iter().any(|&r| !self.s.vars[r].keys.is_empty()) { continue }
            let on: Vec<usize> = (0..self.s.objs.len()).filter(|&i| i != p && self.host(i) == Some(p)).collect();
            // these are drawn to fill the range the script gave
            if on.is_empty() || on.iter().any(|&i| matches!(self.s.objs[i].kind, Kind::Mesh { .. } | Kind::Field { .. } | Kind::Curve { .. } | Kind::Area { .. } | Kind::Rects { .. })) { continue }
            let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
            let times: Vec<f64> = self.s.vars.iter().flat_map(|v| &v.keys).flat_map(|k| (0..=8).map(|q| k.0 + k.1 * q as f64 / 8.0)).collect();
            for &i in &on {
                let o = &self.s.objs[i];
                for t in times.iter().copied().filter(|t| *t > o.born && *t < o.dead).chain([o.born + 1e-6]) {
                    let env = self.s.env(t);
                    let v = |e: &E, x: f64| self.s.val(e, &env, x);
                    let mut add = |x: f64, y: f64| if x.is_finite() && y.is_finite() { b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)] };
                    match &o.kind {
                        Kind::Seg { pts, .. } => pts.iter().for_each(|p| add(v(&p.0, 0.0), v(&p.1, 0.0))),
                        Kind::Dot { p, .. } | Kind::Note { p, .. } | Kind::Node { p, .. } => add(v(&p.0, 0.0), v(&p.1, 0.0)),
                        Kind::Brace { a, b, .. } => { add(v(&a.0, 0.0), v(&a.1, 0.0)); add(v(&b.0, 0.0), v(&b.1, 0.0)) }
                        Kind::Circle { c, r, .. } => { let (x, y, r) = (v(&c.0, 0.0), v(&c.1, 0.0), v(r, 0.0).abs()); add(x - r, y - r); add(x + r, y + r) }
                        Kind::Param { p, t0, t1, .. } => { let (a, z) = (v(t0, 0.0), v(t1, 0.0)); for q in 0..=60 { let t = a + (z - a) * q as f64 / 60.0; add(v(&p.0, t), v(&p.1, t)) } }
                        _ => {}
                    }
                }
            }
            let (w, h) = (b[2] - b[0], b[3] - b[1]);
            if !(w.is_finite() && h.is_finite()) || w.max(h) <= 0.0 { continue }
            // room for braces and labels around the shape
            let pad = 0.17 * w.max(h);
            for (r, v) in rng.into_iter().zip([b[0] - pad, b[2] + pad, b[1] - pad, b[3] + pad]) { self.s.vars[r].start = v }
        }
    }

    /// Natural size of a non-plot object: the largest it gets while it is visible.
    fn measure(&mut self, i: usize, max_w: f32) -> (f32, f32) {
        let o = &self.s.objs[i];
        let mut times = vec![o.born + 1e-6];
        for v in &self.s.vars { for k in &v.keys { for q in 0..=4 { times.push(k.0 + k.1 * q as f64 / 4.0) } } }
        times.retain(|&t| t >= o.born && t < o.dead.min(self.s.end));
        // text wraps at the zone width
        if let Kind::Text { v } = &mut self.s.objs[i].kind {
            for (_, _, m) in v { if m.mode == Mode::Text { m.wrap = max_w as u32 } }
        }
        let (mut w, mut h) = (1f32, 1f32);
        for t in times {
            let env = self.s.env(t);
            let (a, b) = match &self.s.objs[i].kind {
                Kind::Text { v } => v.iter().map(|(_, _, m)| self.s.lay(m, &env)).fold((0f32, 0f32), |a, l| (a.0.max(l.w), a.1.max(l.h))),
                Kind::Code { t, lines } => { let l = self.s.lay(t, &env); (l.w + 72.0, *lines as f32 * 50.0 + 40.0) }
                Kind::Grid { .. } => { let g = self.s.grid(i, &env); (g.0.iter().sum(), g.1.iter().sum::<f32>() + g.2) }
                _ => (0.0, 0.0),
            };
            w = w.max(a);
            h = h.max(b);
        }
        (w, h)
    }

    /// Give every free-standing object a fixed place for its whole life, so nothing jumps.
    fn arrange(&mut self) {
        for g in 0..=self.group {
            let mut ids: Vec<usize> = (0..self.s.objs.len()).filter(|&i| self.s.objs[i].group == g && self.host(i).is_none()).collect();
            if ids.is_empty() { continue }
            let is_plot = |b: &B, i: usize| matches!(b.s.objs[i].kind, Kind::Plot { .. });
            let mut zones: HashMap<&str, Vec<usize>> = HashMap::new();
            let has = |b: &B, z: &str| ids.iter().any(|&i| b.s.objs[i].place.as_deref() == Some(z));
            let plots = ids.iter().filter(|&&i| is_plot(self, i) && self.s.objs[i].place.is_none()).count();
            let rest = ids.iter().filter(|&&i| !is_plot(self, i) && self.s.objs[i].place.is_none()).count();
            let sides = has(self, "left") || has(self, "right");
            for &i in &ids {
                let z = match self.s.objs[i].place.as_deref() {
                    Some("left") => "left", Some("right") => "right", Some("top") => "top", Some("bottom") => "bottom", Some(_) => "center",
                    None if is_plot(self, i) => if rest > 0 || has(self, "right") { "left" } else if has(self, "left") { "right" } else { "center" },
                    None => if plots > 0 || sides { if has(self, "right") || !has(self, "left") || plots > 0 { "right" } else { "right" } } else { "center" },
                };
                zones.entry(z).or_default().push(i);
            }
            ids.clear();
            let mut mid = AREA;
            for z in ["top", "bottom"] {
                let Some(v) = zones.get(z).cloned() else { continue };
                let h = self.stack(&v, AREA, true, true) + GAP;
                if z == "top" { mid[1] += h; self.stack(&v, [AREA[0], AREA[1], AREA[2], AREA[1] + h - GAP], true, false); }
                else { mid[3] -= h; self.stack(&v, [AREA[0], AREA[3] - h + GAP, AREA[2], AREA[3]], true, false); }
            }
            if let Some(v) = zones.get("center").cloned() { self.stack(&v, mid, true, false); }
            let pl = |b: &B, z: &str| zones.get(z).is_some_and(|v| v.iter().any(|&i| is_plot(b, i)));
            let split = self.splits.get(&g).copied().unwrap_or(match (pl(self, "left"), pl(self, "right")) { (true, false) => 0.62, (false, true) => 0.38, _ => 0.5 });
            let x = mid[0] + (mid[2] - mid[0]) * split;
            if let Some(v) = zones.get("left").cloned() { self.stack(&v, [mid[0], mid[1], x - 30.0, mid[3]], false, false); }
            if let Some(v) = zones.get("right").cloned() { self.stack(&v, [x + 30.0, mid[1], mid[2], mid[3]], false, false); }
        }
    }

    /// Stack objects in a zone. Objects whose lives do not overlap share a slot. Returns the natural height.
    fn stack(&mut self, ids: &[usize], z: [f32; 4], centered: bool, dry: bool) -> f32 {
        let zw = z[2] - z[0];
        let mut slots: Vec<(Vec<usize>, f32, bool)> = vec![];
        let mut sizes = HashMap::new();
        for &i in ids {
            let flex = matches!(self.s.objs[i].kind, Kind::Plot { .. });
            let (w, mut h) = if flex { (zw, 0.0) } else { self.measure(i, zw) };
            let k = (zw / w).min(1.0);
            // room for tags below or above the formula
            let tags = (0..self.s.objs.len()).filter(|&j| matches!(&self.s.objs[j].kind, Kind::Tag { of, .. } if *of == i)).count();
            h = h * k + if tags > 0 { 150.0 } else { 0.0 };
            sizes.insert(i, (w * k, h, k));
            let o = &self.s.objs[i];
            let free = slots.iter().position(|(v, _, f)| *f == flex && v.iter().all(|&j| self.s.objs[j].dead <= o.born + 0.51));
            match free {
                Some(s) => { slots[s].0.push(i); slots[s].1 = slots[s].1.max(h) }
                None => slots.push((vec![i], h, flex)),
            }
        }
        let flex = slots.iter().filter(|s| s.2).count() as f32;
        let gaps = GAP * (slots.len() - 1) as f32;
        let fixed: f32 = slots.iter().map(|s| s.1).sum::<f32>();
        if dry { return fixed + gaps }
        let room = z[3] - z[1] - gaps;
        let want = if flex > 0.0 { room - (200.0 * flex) } else { room };
        let k = (want / fixed.max(1.0)).min(1.0);
        let plot_h = if flex > 0.0 { (room - fixed * k) / flex } else { 0.0 };
        let total = fixed * k + plot_h * flex + gaps;
        let mut y = z[1] + ((z[3] - z[1]) - total) / 2.0;
        let bw = ids.iter().filter(|i| !matches!(self.s.objs[**i].kind, Kind::Plot { .. })).map(|i| sizes[i].0 * k).fold(0.0, f32::max);
        for (v, h, f) in &slots {
            let h = if *f { plot_h } else { h * k };
            for &i in v {
                let (w, _, k0) = sizes[&i];
                let o = &mut self.s.objs[i];
                if *f { o.rect = [z[0], y, z[2], y + h] } else {
                    let x = if centered { (z[0] + z[2] - w * k) / 2.0 } else { z[0] + (zw - bw) / 2.0 };
                    o.rect = [x, y, x + w * k, y + h];
                    o.scale = k0 * k;
                    o.centered = centered;
                    if k0 * k < 0.72 {
                        let line = o.line;
                        self.s.warnings.push((line, format!("shrunk to {:.0}% to fit: shorten it or give it more room", k0 * k * 100.0)));
                    }
                }
            }
            y += h + GAP;
        }
        total
    }
}

impl Scene {
    /// Column widths, row heights and extra height (index row) of a table or cell row.
    pub fn grid(&self, i: usize, env: &[f64]) -> (Vec<f32>, Vec<f32>, f32) {
        let Kind::Grid { cells, boxed, index, .. } = &self.objs[i].kind else { return Default::default() };
        let (px, py) = if *boxed { (44.0, 48.0) } else { (56.0, 54.0) };
        let mut cw = vec![0f32; cells[0].len()];
        let mut rh = vec![0f32; cells.len()];
        for (r, row) in cells.iter().enumerate() {
            for (c, vs) in row.iter().enumerate() {
                for (_, _, m) in vs {
                    let l = self.lay(m, env);
                    cw[c] = cw[c].max(l.w + px);
                    rh[r] = rh[r].max(l.h.max(26.0) + py);
                }
            }
        }
        if *boxed {
            let w = cw.iter().copied().fold(84.0, f32::max);
            cw.iter_mut().for_each(|c| *c = w);
            rh.iter_mut().for_each(|c| *c = c.max(84.0));
        }
        (cw, rh, if index.is_some() { 44.0 } else { 0.0 })
    }
}

/// The narrowest wrap that keeps the number of lines, so the last line is not one lonely word.
fn balanced(text: &str, line: usize, uk: bool, sans: bool) -> R<u32> {
    let lay = |wrap| ty::layout(&Spec { src: text.into(), mode: Mode::Text, size: 46, wrap, center: true, bold: false, sans, uk });
    let h = lay(1500).map_err(|msg| crate::script::Err { line, msg })?.lines();
    if h < 2 { return Ok(1500) }
    let (mut lo, mut hi) = (700, 1500);
    while hi - lo > 20 {
        let m = (lo + hi) / 2;
        if lay(m).is_ok_and(|l| l.lines() <= h) { hi = m } else { lo = m }
    }
    Ok(hi)
}

/// Build the timeline. `voice` holds the length in seconds of each spoken caption, if any.
pub fn build(sc: &Script, voice: Option<&[f64]>) -> R<Scene> {
    let uk = sc.lang == "uk";
    let mut b = B {
        s: Scene {
            objs: vec![], vars: vec![], names: Names::default(), caps: vec![], heads: vec![], title: None, end: 0.0,
            theme: sc.theme.clone(), uk, sans: sc.sans, voiced: voice.is_some(), busy: vec![], warnings: vec![],
        },
        map: HashMap::new(), group: 0, splits: HashMap::new(), t: 0.0, pace: sc.pace,
    };
    if let Some(t) = &sc.title {
        let d = (reading(t) * sc.pace).max(2.4);
        b.s.title = Some((d, t.clone()));
        b.t = d;
    }
    let mut nth = 0;
    for it in &sc.items {
        match it {
            Item::Section { name, keep, .. } => {
                let t = b.t;
                if !keep && b.s.objs.iter().any(|o| o.dead > t) { b.clear(t, 0.5); b.t += 0.5 }
                if let Some(h) = b.s.heads.last_mut() { h.1 = t }
                b.s.heads.push((b.t, f64::MAX, name.clone()));
                b.t += 0.3;
            }
            Item::Beat { line, text, ask, acts, .. } => {
                let t0 = b.t;
                if text.is_empty() {
                    for a in acts { b.act(a, t0)?; }
                    continue;
                }
                let spoken = voice.and_then(|v| v.get(nth)).copied();
                nth += 1;
                // Read first, then watch. A voice frees the eyes, so then both run together.
                let read = spoken.map_or(reading(text) * b.pace, |v| (v * 0.35).min(1.6));
                let act = t0 + read;
                let (mut end, mut prev, mut fresh, mut size) = (act, act, 0, 0);
                for a in acts {
                    let st = if a.with_prev { prev } else { end + if end > act { 0.25 } else { 0.0 } };
                    b.t = st;
                    let (d, new) = b.act(a, st)?;
                    if d > 0.0 { prev = st }
                    end = end.max(st + d);
                    if new { if !a.with_prev { fresh += 1 } size += a.strs.iter().map(|s| s.1.len()).sum::<usize>() }
                }
                // time to take in what just appeared
                let settle = if acts.is_empty() { 0.3 } else { (0.9 + 0.035 * size as f64 + 0.3 * fresh as f64).min(4.0) * b.pace };
                end += settle;
                if let Some(v) = spoken { end = end.max(t0 + v + 0.5) }
                let mut ring = None;
                if let Some(s) = ask { ring = Some((end, *s)); end += s }
                b.s.caps.push(Cap { t0, t1: end, act, text: text.clone(), ask: ring, line: *line, fresh, wrap: balanced(text, *line, uk, sc.sans)? });
                b.t = end;
            }
        }
    }
    b.s.end = b.t + 0.8;
    b.fit();
    b.arrange();
    let mut s = b.s;
    let mut busy = vec![(s.end - 0.8, s.end)];
    if let Some((d, _)) = &s.title { busy.push((0.0, 0.6)); busy.push((d - 0.5, d + 0.1)) }
    for v in s.vars.iter() { busy.extend(v.keys.iter().map(|k| (k.0, k.0 + k.1))) }
    for (a, e, _) in &s.heads { busy.push((*a, a + 0.5)); if *e < s.end { busy.push((*e, e + 0.5)) } }
    for c in &s.caps {
        busy.push((c.t0, c.t0 + 0.3));
        busy.push((c.t1 - 0.25, c.t1));
        if c.act < c.t1 { busy.push((c.act, c.act + 0.4)) }
        if let Some((a, d)) = c.ask { busy.push((a, a + d)) }
    }
    for o in &s.objs {
        for k in o.reveal.keys.iter().chain(&o.fade.keys) { busy.push((k.0, k.0 + k.1)) }
        for p in &o.pulses { busy.push((*p, p + 0.8)) }
        for m in &o.marks { busy.push((m.t0, m.t0 + m.dur)) }
        for c in &o.color { busy.push((c.0, c.0 + c.1)) }
        match &o.kind {
            Kind::Text { v } => busy.extend(v.iter().map(|v| (v.0, v.0 + v.1))),
            Kind::Grid { cells, rows, .. } => {
                busy.extend(rows.keys.iter().map(|k| (k.0, k.0 + k.1)));
                busy.extend(cells.iter().flatten().flatten().map(|v| (v.0, v.0 + v.1)));
            }
            _ => {}
        }
    }
    busy.retain(|b| b.1 > b.0);
    busy.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged: Vec<(f64, f64)> = vec![];
    for (a, e) in busy {
        match merged.last_mut() { Some(l) if a <= l.1 + 0.02 => l.1 = l.1.max(e), _ => merged.push((a, e)) }
    }
    s.busy = merged;
    Ok(s)
}

impl Obj {
    /// The side of its point a label sits on, if it can be moved.
    pub fn label_dir(&mut self) -> Option<&mut Dir> {
        match &mut self.kind {
            Kind::Dot { dir, label: Some(_), .. } | Kind::Curve { dir, label: Some(_), .. } | Kind::Seg { dir, label: Some(_), closed: false, .. } => Some(dir),
            _ => None,
        }
    }
}

impl Tmpl {
    /// Source text with live numbers blanked: used by the checks.
    pub fn source(&self) -> String { self.first() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tracks_move_smoothly() {
        let t = Track { start: 1.0, keys: vec![(2.0, 1.0, 3.0), (5.0, 1.0, 0.0)] };
        assert_eq!((t.at(0.0), t.at(2.5), t.at(4.0), t.at(9.0)), (1.0, 2.0, 3.0, 0.0));
    }
    #[test]
    fn numbers_follow_the_language() {
        assert_eq!(number(0.54030, Some(4), false, false, true), "0,5403");
        assert_eq!(number(-0.5, None, false, true, false), "-\"0.5\"");
        assert_eq!(number(-0.00001, Some(3), false, false, false), "0.000");
        assert_eq!(number(0.000025, None, false, true, true), "\"2,5\" dot 10^(-5)");
    }
    #[test]
    fn picture_waits_for_the_reader() {
        let sc = crate::script::parse("> A caption that takes a while to read, on purpose.\n  tex e $x$").unwrap();
        let s = build(&sc, None).unwrap();
        assert!(s.objs[0].born > 3.0);
        assert!(build(&sc, Some(&[4.0])).unwrap().objs[0].born < 2.0);
    }
}
