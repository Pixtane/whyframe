//! Checks a script for things that make an explainer hard to follow, and for layout faults.
use crate::draw;
use crate::scene::{Dir, Kind, Scene, AREA};
use crate::script::{plain, Item, Script};
use rayon::prelude::*;
use tiny_skia::Pixmap;

const GEOMETRY: [&str; 25] = ["plot", "curve", "param", "area", "rects", "dot", "seg", "line", "path", "arrow", "poly", "circle", "angle", "brace",
    "mesh", "field", "node", "edge", "cells", "set", "zoom", "each", "focus", "pulse", "put"];

/// Something drawn in the wrong place. These would spoil the video, so `make` stops on them.
pub struct Fault { pub line: usize, pub msg: String, names: Vec<String> }

/// Layout faults, looked at where each caption ends and in the middle of its motion.
pub fn layout(s: &Scene) -> Vec<Fault> {
    let mut w: Vec<Fault> = s.warnings.iter().map(|(line, msg)| Fault { line: *line, msg: msg.clone(), names: vec![] }).collect();
    let mut seen: std::collections::HashSet<(String, String)> = Default::default();
    let times: Vec<f64> = s.caps.iter().flat_map(|c| [(c.act + c.t1) / 2.0, c.t1 - 0.3]).collect();
    let boxes: Vec<_> = times.par_iter().map_init(|| Pixmap::new(64, 36).unwrap(), |pm, t| draw::frame(s, *t, pm)).collect();
    for (t, b) in times.into_iter().zip(boxes) {
        for (i, x) in b.iter().enumerate() {
            let r = x.2;
            if (r[0] < 20.0 || r[2] > 1900.0 || r[1] < 90.0 || r[3] > AREA[3] + 24.0) && seen.insert((x.0.clone(), String::new())) {
                w.push(Fault { line: x.1, msg: format!("`{}` runs off the stage at {t:.1} s", x.0), names: vec![x.0.clone()] });
            }
            for y in &b[i + 1..] {
                let q = y.2;
                let (ox, oy) = (r[2].min(q[2]) - r[0].max(q[0]), r[3].min(q[3]) - r[1].max(q[1]));
                if ox > 6.0 && oy > 6.0 && seen.insert((x.0.clone(), y.0.clone())) {
                    w.push(Fault { line: y.1, msg: format!("`{}` overlaps `{}` at {t:.1} s: use dir=, move or hide one", y.0, x.0), names: vec![y.0.clone(), x.0.clone()] });
                }
            }
        }
        for (i, o) in s.objs.iter().enumerate() {
            if t >= o.born && t < o.dead && draw::outside(s, i, t) && seen.insert((o.name.clone(), "outside".into())) {
                w.push(Fault { line: o.line, msg: format!("`{}` lies outside its plot at {t:.1} s: check the point, or name the right plot after it", o.name), names: vec![] });
            }
        }
    }
    w
}

/// Move labels that clash to another side of their point, unless the script chose the side.
pub fn settle(s: &mut Scene) {
    let sides = [(1., -1.), (-1., -1.), (1., 1.), (-1., 1.), (0., -1.), (0., 1.), (1., 0.), (-1., 0.)];
    let mut now = layout(s);
    for _ in 0..6 {
        let clash: Vec<usize> = (0..s.objs.len()).filter(|&i| !s.objs[i].fixed_dir && now.iter().any(|f| f.names.contains(&s.objs[i].name))).collect();
        let mut better = false;
        for i in clash {
            let Some(old) = s.objs[i].label_dir().map(|d| *d) else { continue };
            for (x, y) in sides {
                *s.objs[i].label_dir().unwrap() = Dir(x, y);
                let new = layout(s);
                if new.len() < now.len() { now = new; better = true; break }
                *s.objs[i].label_dir().unwrap() = old;
            }
        }
        if !better { return }
    }
}

/// All warnings, as (script line, text), in script order.
pub fn check(sc: &Script, s: &Scene) -> Vec<(usize, String)> {
    let mut w = vec![];
    // too much, too fast
    for c in &s.caps {
        let n = plain(&c.text).chars().count();
        if n > 125 { w.push((c.line, format!("caption has {n} characters: split it (max 125)"))) }
        if c.fresh > 3 { w.push((c.line, format!("{} new things in one step: show at most 3, better 1", c.fresh))) }
        if c.t1 - c.act > 14.0 && c.ask.is_none() { w.push((c.line, format!("the picture moves for {:.0} s under one caption: split the step", c.t1 - c.act))) }
        if c.t1 - c.act < 0.5 && c.ask.is_none() { w.push((c.line, "nothing happens on screen in this step: show it, or merge the caption".into())) }
    }
    // pictures first
    let beats: Vec<_> = sc.items.iter().filter_map(|i| match i { Item::Beat { line, text, acts, ask, .. } if !text.is_empty() => Some((*line, acts, ask)), _ => None }).collect();
    let visual = |acts: &Vec<crate::script::Action>| acts.iter().any(|a| GEOMETRY.contains(&a.verb.as_str()));
    let said: Vec<_> = beats.iter().filter(|b| b.2.is_none()).collect();
    let seen = said.iter().filter(|b| visual(b.1)).count();
    if said.len() >= 4 && seen * 100 < said.len() * 60 {
        w.push((1, format!("only {seen} of {} steps move or draw a picture: aim for 60% or more; formulas should label shapes the viewer already sees", said.len())));
    }
    let first_tex = beats.iter().position(|b| b.1.iter().any(|a| a.verb == "tex"));
    let first_pic = beats.iter().position(|b| visual(b.1));
    if let Some(t) = first_tex { if first_pic.is_none_or(|p| p > t) { w.push((beats[t].0, "a formula comes before any picture: start with a concrete case the viewer can see".into())) } }
    // the viewer has to do something
    if beats.len() >= 10 && !beats.iter().any(|b| b.2.is_some()) { w.push((1, "no question for the viewer: add `? ... | 8` before a key reveal".into())) }
    if s.end > 480.0 { w.push((1, format!("{:.0} minutes long: split it into two videos of one idea each", s.end / 60.0))) }
    w.extend(layout(s).into_iter().map(|f| (f.line, f.msg)));
    for c in &s.caps {
        let t = c.t1 - 0.3;
        let n = s.objs.iter().filter(|o| t >= o.born && t < o.dead && o.fade.at(t) > 0.5 && !o.name.contains('[') && !matches!(o.kind, Kind::Node { .. } | Kind::Edge { .. } | Kind::Box { .. })).count();
        if n > 13 { w.push((c.line, format!("{n} things on screen at once: hide what is no longer needed"))) }
    }
    w.sort_by_key(|x| x.0);
    w.dedup();
    w
}

/// One line per caption: when it starts, how long it stays, what it says.
pub fn outline(s: &Scene) -> String {
    let mut o = String::new();
    for (i, c) in s.caps.iter().enumerate() {
        let q = if c.ask.is_some() { "?" } else { " " };
        let t: String = plain(&c.text).chars().take(70).collect();
        o += &format!("{:>3}{q} {:>6.1}s +{:<4.1} L{:<4} {t}\n", i + 1, c.t0, c.t1 - c.t0, c.line);
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    fn warn(src: &str) -> String {
        let sc = crate::script::parse(src).unwrap();
        let s = crate::scene::build(&sc, None).unwrap();
        check(&sc, &s).into_iter().map(|w| w.1).collect::<Vec<_>>().join("\n")
    }
    #[test]
    fn a_good_step_is_quiet() {
        assert_eq!(warn("> A parabola.\n  plot P x=-2..2 y=-1..4\n  curve f x^2"), "");
    }
    #[test]
    fn finds_common_faults() {
        assert!(warn("> A.\n  plot P x=0..1 y=0..1\n  dot d (5,5)").contains("outside its plot"));
        assert!(warn("> A.\n  plot P x=0..1 y=0..1\n  note a (0.5,0.5) \"one\"\n  note b (0.5,0.5) \"two\"").contains("overlaps"));
        assert!(warn("> A.\n  tex e $x$\n> B.\n  plot P x=0..1 y=0..1").contains("before any picture"));
        assert!(warn("> Just talking.").contains("nothing happens"));
        assert!(warn("> A.\n  plot P x=0..1 y=0..1\n  dot a (0,0)\n  dot b (1,1)\n  dot c (1,0)").contains("4 new things"));
    }
    #[test]
    fn clashing_labels_move_apart() {
        let src = "> A.\n  plot P x=0..1 y=0..1\n  dot a (0.5,0.5) \"one\"\n  dot b (0.51,0.5) \"two\"";
        assert!(warn(src).contains("overlaps"));
        let mut s = crate::scene::build(&crate::script::parse(src).unwrap(), None).unwrap();
        settle(&mut s);
        assert!(layout(&s).is_empty());
    }
    #[test]
    fn every_example_is_sound() {
        for f in std::fs::read_dir("examples").unwrap() {
            let p = f.unwrap().path();
            if p.extension().is_none_or(|e| e != "why") { continue }
            let sc = crate::script::parse(&std::fs::read_to_string(&p).unwrap()).unwrap();
            let s = crate::scene::build(&sc, None).unwrap_or_else(|e| panic!("{}:{}: {}", p.display(), e.line, e.msg));
            for (l, m) in check(&sc, &s) {
                assert!(m.contains("new things"), "{}:{l}: {m}", p.display());
            }
        }
    }
}
