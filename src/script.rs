//! The `.why` script format: lines of narration, each followed by what the picture does.
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub struct Err { pub line: usize, pub msg: String }
pub type R<T> = Result<T, Err>;
pub fn err<T>(line: usize, msg: impl Into<String>) -> R<T> { Err(Err { line, msg: msg.into() }) }

#[derive(Debug, Clone, PartialEq)]
pub enum Tok { Word(String), Text(String), Math(String) }

/// One action line, already split into its parts.
#[derive(Debug, Clone, Default)]
pub struct Action {
    pub line: usize,
    /// `+` prefix: runs together with the previous action
    pub with_prev: bool,
    pub verb: String,
    pub words: Vec<String>,
    /// quoted or $math$ arguments: (is_math, text)
    pub strs: Vec<(bool, String)>,
    pub kv: BTreeMap<String, String>,
    pub color: Option<String>,
    pub place: Option<String>,
    pub dur: Option<f64>,
    pub flags: Vec<String>,
    /// `| ...` lines under the action
    pub block: Vec<String>,
    /// the member action of `each k=1..5 ...`
    pub each: Option<Box<Action>>,
}

impl Action {
    pub fn flag(&self, f: &str) -> bool { self.flags.iter().any(|x| x == f) }
}

#[derive(Debug, Clone)]
pub enum Item {
    /// new section; `keep` leaves the stage as it is (`##`)
    Section { line: usize, name: String, keep: bool },
    /// caption with its actions; `ask` = seconds to think
    Beat { line: usize, text: String, spoken: Option<String>, ask: Option<f64>, acts: Vec<Action> },
}

#[derive(Debug, Clone, Default)]
pub struct Script {
    pub title: Option<String>,
    pub lang: String,
    pub theme: String,
    pub sans: bool,
    pub pace: f64,
    pub items: Vec<Item>,
}

pub const COLORS: [&str; 9] = ["blue", "orange", "green", "red", "purple", "yellow", "teal", "gray", "ink"];
const FLAGS: [&str; 12] = ["dash", "bare", "equal", "hidden", "thin", "thick", "->", "index", "fill", "grid", "bold", "open"];

fn tokens(s: &str, line: usize) -> R<Vec<Tok>> {
    let c: Vec<char> = s.chars().collect();
    let (mut i, mut out) = (0, vec![]);
    while i < c.len() {
        if c[i].is_whitespace() { i += 1; continue }
        if c[i] == '"' || c[i] == '$' {
            let q = c[i];
            let st = i + 1;
            i = st;
            while i < c.len() && c[i] != q { i += 1 }
            if i == c.len() { return err(line, format!("missing closing {q}")) }
            let t: String = c[st..i].iter().collect();
            out.push(if q == '"' { Tok::Text(t) } else { Tok::Math(t.trim().into()) });
            i += 1;
            continue;
        }
        let (st, mut depth) = (i, 0i32);
        while i < c.len() && (depth > 0 || !c[i].is_whitespace()) {
            match c[i] { '(' | '[' | '{' => depth += 1, ')' | ']' | '}' => depth -= 1, _ => {} }
            i += 1;
        }
        if depth != 0 { return err(line, format!("unbalanced brackets in `{}`", c[st..i].iter().collect::<String>())) }
        out.push(Tok::Word(c[st..i].iter().collect()));
    }
    Ok(out)
}

fn duration(w: &str) -> Option<f64> { w.strip_suffix('s')?.parse().ok() }

fn action(src: &str, line: usize) -> R<Action> {
    let mut a = Action { line, ..Default::default() };
    let mut s = src.trim();
    if let Some(r) = s.strip_prefix('+') { a.with_prev = true; s = r.trim() }
    // `let a = 3` and `fn f(x) = ...` keep their right-hand side whole
    for kw in ["let ", "fn "] {
        if let Some(r) = s.strip_prefix(kw) {
            let Some((l, e)) = r.split_once('=') else { return err(line, format!("write `{kw}name = value`")) };
            a.verb = kw.trim().into();
            a.words = vec![l.trim().into(), e.trim().into()];
            return Ok(a);
        }
    }
    if let Some(r) = s.strip_prefix("each ") {
        let r = r.trim();
        let Some(((k, range), rest)) = r.split_once(' ').and_then(|(h, rest)| Some((h.split_once('=')?, rest))) else {
            return err(line, "write `each k=1..5 seg s (k,0) (k,f(k))`");
        };
        a.verb = "each".into();
        a.words = vec![k.into(), range.into()];
        a.each = Some(Box::new(action(rest, line)?));
        return Ok(a);
    }
    let mut spaced = s.to_string();
    if s.starts_with("set ") { spaced = spaced.replace(" = ", "=") }
    let mut t = tokens(&spaced, line)?.into_iter();
    match t.next() {
        Some(Tok::Word(w)) => a.verb = w,
        _ => return err(line, "an action starts with a word such as `plot`, `tex` or `set`"),
    }
    for tok in t {
        match tok {
            Tok::Text(s) => a.strs.push((false, s)),
            Tok::Math(s) => a.strs.push((true, s)),
            Tok::Word(w) => {
                let key = w.split_once('=').filter(|(k, v)| {
                    !k.is_empty() && !v.starts_with('=') && k.chars().all(|c| c.is_alphanumeric() || c == '_')
                });
                if let Some((k, v)) = key { a.kv.insert(k.into(), v.into()); }
                else if let Some(p) = w.strip_prefix('@') { a.place = Some(p.into()) }
                else if let Some(d) = duration(&w) { a.dur = Some(d) }
                else if COLORS.contains(&w.as_str()) { a.color = Some(w) }
                else if FLAGS.contains(&w.as_str()) { a.flags.push(w) }
                else { a.words.push(w) }
            }
        }
    }
    Ok(a)
}

/// Parse a whole script.
pub fn parse(src: &str) -> R<Script> {
    let mut sc = Script { lang: "en".into(), theme: "ink".into(), pace: 1.0, ..Default::default() };
    for (i, raw) in src.lines().enumerate() {
        let line = i + 1;
        let s = raw.trim();
        if s.is_empty() || s.starts_with("//") { continue }
        if let Some(b) = s.strip_prefix('|') {
            let Some(Item::Beat { acts, .. }) = sc.items.last_mut() else { return err(line, "`|` lines belong under an action") };
            let Some(a) = acts.last_mut() else { return err(line, "`|` lines belong under an action") };
            // code keeps its indentation; one space after the bar is ours
            a.block.push(b.strip_prefix(' ').unwrap_or(b).trim_end().into());
        } else if let Some(h) = s.strip_prefix('#') {
            let keep = h.starts_with('#');
            sc.items.push(Item::Section { line, name: h.trim_start_matches('#').trim().into(), keep });
        } else if let Some(t) = s.strip_prefix('>') {
            sc.items.push(Item::Beat { line, text: t.trim().into(), spoken: None, ask: None, acts: vec![] });
        } else if let Some(t) = s.strip_prefix('?') {
            let (text, sec) = match t.rsplit_once('|') {
                Some((a, b)) => match b.trim().trim_end_matches('s').parse::<f64>() {
                    Ok(v) => (a, v),
                    _ => return err(line, "write a question as `? text | seconds`"),
                },
                None => (t, 8.0),
            };
            sc.items.push(Item::Beat { line, text: text.trim().into(), spoken: None, ask: Some(sec), acts: vec![] });
        } else if let Some(t) = s.strip_prefix('~') {
            match sc.items.last_mut() {
                Some(Item::Beat { spoken, .. }) => *spoken = Some(t.trim().into()),
                _ => return err(line, "`~` (spoken version) follows a caption"),
            }
        } else {
            let (k, v) = s.split_once(' ').unwrap_or((s, ""));
            let v = v.trim();
            match k {
                "title" => { sc.title = Some(v.into()); continue }
                "lang" => { sc.lang = v.into(); continue }
                "theme" if ["ink", "paper"].contains(&v) => { sc.theme = v.into(); continue }
                "theme" => return err(line, "theme is `ink` (dark) or `paper` (light)"),
                "font" if ["serif", "sans"].contains(&v) => { sc.sans = v == "sans"; continue }
                "font" => return err(line, "font is `serif` or `sans` (for formulas)"),
                "pace" => match v.parse::<f64>() {
                    Ok(p) if p > 0.2 && p < 5.0 => { sc.pace = p; continue }
                    _ => return err(line, "pace is a number: 1 = normal, 1.3 = slower"),
                },
                _ => {}
            }
            let a = action(s, line)?;
            match sc.items.last_mut() {
                Some(Item::Beat { acts, .. }) => acts.push(a),
                _ if matches!(a.verb.as_str(), "let" | "fn") => {
                    // definitions before the first caption live in a silent beat
                    sc.items.push(Item::Beat { line, text: String::new(), spoken: None, ask: None, acts: vec![a] })
                }
                _ => return err(line, format!("`{}` needs a caption line `> ...` above it", a.verb)),
            }
        }
    }
    if !sc.items.iter().any(|i| matches!(i, Item::Beat { text, .. } if !text.is_empty())) {
        return err(1, "the script has no captions (`> ...`)");
    }
    Ok(sc)
}

/// Split a table row at `|`, leaving bars inside $...$ and {=...} alone.
pub fn cells(row: &str) -> Vec<String> {
    let row = row.trim();
    let row = row.strip_suffix('|').unwrap_or(row);
    let (mut out, mut cur, mut math, mut depth) = (vec![], String::new(), false, 0);
    for c in row.chars() {
        match c { '$' => math = !math, '{' => depth += 1, '}' => depth -= 1, _ => {} }
        if c == '|' && !math && depth == 0 { out.push(cur.trim().to_string()); cur.clear() } else { cur.push(c) }
    }
    out.push(cur.trim().to_string());
    out
}

const SUP: &str = "⁰¹²³⁴⁵⁶⁷⁸⁹";
const SUB: &str = "₀₁₂₃₄₅₆₇₈₉";

/// abs(x) becomes |x|.
fn bars(s: &str) -> String {
    let Some(i) = s.find("abs(") else { return s.into() };
    let mut depth = 0;
    for (k, ch) in s[i + 3..].char_indices() {
        match ch { '(' => depth += 1, ')' => depth -= 1, _ => {} }
        if depth == 0 { return format!("{}|{}|{}", &s[..i], &s[i + 4..i + 3 + k], bars(&s[i + 4 + k..])) }
    }
    s.into()
}

/// Caption markup to plain text for the .srt file and for speech.
pub fn plain(s: &str) -> String {
    let mut out = String::new();
    for (i, part) in s.split('$').enumerate() {
        if i % 2 == 0 { out += &part.replace('*', ""); continue }
        let c: Vec<char> = bars(part).chars().collect();
        let mut j = 0;
        while j < c.len() {
            // x^k, x^(n+1): raised if every sign has a raised form
            if c[j] == '^' {
                let end = if c.get(j + 1) == Some(&'(') { c[j..].iter().position(|x| *x == ')').map(|p| j + p) } else { Some(j + 1) };
                let up: Option<String> = end.filter(|e| *e < c.len()).and_then(|e| {
                    let from = if c[j + 1] == '(' { j + 2 } else { j + 1 };
                    c[from..e + (c[j + 1] != '(') as usize].iter().map(|x| "nkijmxt+-".chars().position(|y| y == *x).and_then(|p| "ⁿᵏⁱʲᵐˣᵗ⁺⁻".chars().nth(p))
                        .or_else(|| x.to_digit(10).and_then(|d| SUP.chars().nth(d as usize)))).collect()
                });
                if let Some(u) = up.filter(|_| c[j + 1] == '(' || !c[j + 1].is_ascii_digit()) { out += &u; j = end.unwrap() + 1; continue }
            }
            if (c[j] == '^' || c[j] == '_') && c.get(j + 1).is_some_and(|d| d.is_ascii_digit()) {
                let set = if c[j] == '^' { SUP } else { SUB };
                j += 1;
                while j < c.len() && c[j].is_ascii_digit() {
                    out.push(set.chars().nth(c[j] as usize - 48).unwrap());
                    j += 1;
                }
                continue;
            }
            if c[j].is_ascii_alphabetic() {
                let st = j;
                while j < c.len() && (c[j].is_ascii_alphabetic() || c[j] == '.') { j += 1 }
                let w: String = c[st..j].iter().collect();
                out += match w.as_str() {
                    "pi" => "π", "alpha" => "α", "beta" => "β", "epsilon" => "ε", "delta" => "δ", "theta" => "θ",
                    "lambda" => "λ", "phi" => "φ", "sigma" => "σ", "oo" | "infinity" => "∞", "dots" | "dots.c" => "…",
                    "sum" => "Σ", "integral" => "∫", "sqrt" => "√", "dot" => "·", "times" => "×", "in" => "∈", "quad" => " ",
                    _ => w.as_str(),
                };
                continue;
            }
            let two: String = c[j..(j + 2).min(c.len())].iter().collect();
            match two.as_str() {
                "<=" => { out.push('≤'); j += 2 }
                ">=" => { out.push('≥'); j += 2 }
                "!=" => { out.push('≠'); j += 2 }
                "->" => { out.push('→'); j += 2 }
                _ => { if c[j] != '"' { out.push(if c[j] == '-' { '−' } else { c[j] }) } j += 1 }
            }
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn splits_actions() {
        let a = action("+ curve c P x^2 + 1 blue dash x=-1..2 2s \"парабола\"", 1).unwrap();
        assert!(a.with_prev && a.flag("dash"));
        assert_eq!(a.words, ["c", "P", "x^2", "+", "1"]);
        assert_eq!(a.kv["x"], "-1..2");
        assert_eq!((a.dur, a.color.as_deref()), (Some(2.0), Some("blue")));
        assert_eq!(a.strs[0].1, "парабола");
    }
    #[test]
    fn beats_and_questions() {
        let s = parse("lang uk\n# A\n> one\n  let a = 1\n? why | 5\n## B\n> two").unwrap();
        assert_eq!(s.items.len(), 5);
        assert!(matches!(&s.items[2], Item::Beat { ask: Some(5.0), .. }));
        assert!(matches!(&s.items[3], Item::Section { keep: true, .. }));
    }
    #[test]
    fn errors_carry_the_line() {
        assert_eq!(parse("> a\n  tex e $x").unwrap_err().line, 2);
        assert!(parse("plot P").unwrap_err().msg.contains("needs a caption"));
    }
    #[test]
    fn table_rows_keep_absolute_values() {
        assert_eq!(cells("$|x|$ | {=|x|:.2} | c |"), ["$|x|$", "{=|x|:.2}", "c"]);
    }
    #[test]
    fn plain_captions() {
        assert_eq!(plain("Тепер *похідна* $x^2 <= pi$"), "Тепер похідна x² ≤ π");
        assert_eq!(plain("$abs(x)^(n+1)/(n+1)!$, $e^10$, $3^k$, $2^(a b)$"), "|x|ⁿ⁺¹/(n+1)!, e¹⁰, 3ᵏ, 2^(a b)");
    }
}
