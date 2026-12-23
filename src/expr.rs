//! Small math expression language: parse once, evaluate many times per frame.
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub enum E {
    Num(f64),
    Var(usize),
    Loc(usize),
    Bin(char, Box<E>, Box<E>),
    Neg(Box<E>),
    Fact(Box<E>),
    F1(fn(f64) -> f64, Box<E>),
    F2(fn(f64, f64) -> f64, Box<E>, Box<E>),
    If(Box<E>, Box<E>, Box<E>),
    Call(usize, Vec<E>),
    /// kind (+,*,i), slot, lo, hi, body
    Fold(char, usize, Box<E>, Box<E>, Box<E>),
    /// derivative of body in a local slot
    Diff(usize, Box<E>),
}

#[derive(Clone, Debug)]
pub struct Func {
    pub args: usize,
    pub body: E,
}

/// Names known to the parser: global variables and user functions.
#[derive(Default, Clone)]
pub struct Names {
    pub vars: HashMap<String, usize>,
    pub fns: HashMap<String, usize>,
    pub funcs: Vec<Func>,
}

pub type Loc = [f64; 8];

impl E {
    pub fn eval(&self, v: &[f64], fs: &[Func], l: &mut Loc) -> f64 {
        match self {
            E::Num(n) => *n,
            E::Var(i) => v[*i],
            E::Loc(i) => l[*i],
            E::Neg(a) => -a.eval(v, fs, l),
            E::Fact(a) => fact(a.eval(v, fs, l)),
            E::F1(f, a) => f(a.eval(v, fs, l)),
            E::F2(f, a, b) => f(a.eval(v, fs, l), b.eval(v, fs, l)),
            E::If(c, a, b) => {
                if c.eval(v, fs, l) != 0.0 { a.eval(v, fs, l) } else { b.eval(v, fs, l) }
            }
            E::Bin(op, a, b) => {
                let (x, y) = (a.eval(v, fs, l), b.eval(v, fs, l));
                let b2f = |b: bool| if b { 1.0 } else { 0.0 };
                match op {
                    '+' => x + y,
                    '-' => x - y,
                    '*' => x * y,
                    '/' => x / y,
                    '%' => x.rem_euclid(y),
                    '^' => pow(x, y),
                    '<' => b2f(x < y),
                    '>' => b2f(x > y),
                    'l' => b2f(x <= y),
                    'g' => b2f(x >= y),
                    _ => b2f((x - y).abs() < 1e-9),
                }
            }
            E::Call(i, a) => {
                let mut n: Loc = [0.0; 8];
                for (k, e) in a.iter().enumerate() {
                    n[k] = e.eval(v, fs, l);
                }
                fs[*i].body.eval(v, fs, &mut n)
            }
            E::Fold(kind, s, lo, hi, body) => {
                let (a, b) = (lo.eval(v, fs, l), hi.eval(v, fs, l));
                let keep = l[*s];
                let mut acc = if *kind == '*' { 1.0 } else { 0.0 };
                if *kind == 'i' {
                    const N: usize = 200;
                    let h = (b - a) / N as f64;
                    for i in 0..=N {
                        l[*s] = a + h * i as f64;
                        let w = if i == 0 || i == N { 1.0 } else if i % 2 == 1 { 4.0 } else { 2.0 };
                        acc += w * body.eval(v, fs, l);
                    }
                    acc *= h / 3.0;
                } else {
                    // A fractional upper bound blends the last term in, so
                    // animating n from 2 to 4 grows the terms smoothly.
                    let mut k = a;
                    let mut guard = 0;
                    while k < b + 1.0 - 1e-9 && guard < 5000 {
                        let w = (b - k + 1.0).min(1.0);
                        l[*s] = k;
                        let y = body.eval(v, fs, l);
                        if *kind == '*' { acc *= 1.0 + (y - 1.0) * w } else { acc += y * w }
                        k += 1.0;
                        guard += 1;
                    }
                }
                l[*s] = keep;
                acc
            }
            E::Diff(s, body) => {
                let x = l[*s];
                let h = 1e-3 * x.abs().max(1.0);
                let mut at = |d: f64| {
                    l[*s] = x + d * h;
                    body.eval(v, fs, l)
                };
                let r = (at(-2.0) - 8.0 * at(-1.0) + 8.0 * at(1.0) - at(2.0)) / (12.0 * h);
                l[*s] = x;
                r
            }
        }
    }
}

fn pow(x: f64, y: f64) -> f64 {
    if y == y.trunc() && y.abs() < 1000.0 { x.powi(y as i32) } else { x.powf(y) }
}
fn fact(n: f64) -> f64 {
    (1..=n.round().max(0.0).min(170.0) as u32).map(|k| k as f64).product()
}
fn sign(x: f64) -> f64 {
    if x > 0.0 { 1.0 } else if x < 0.0 { -1.0 } else { 0.0 }
}

fn f1(n: &str) -> Option<fn(f64) -> f64> {
    Some(match n {
        "sin" => f64::sin, "cos" => f64::cos, "tan" => f64::tan,
        "asin" => f64::asin, "acos" => f64::acos, "atan" => f64::atan,
        "sinh" => f64::sinh, "cosh" => f64::cosh, "tanh" => f64::tanh,
        "exp" => f64::exp, "ln" => f64::ln, "log" => f64::log10, "log2" => f64::log2,
        "sqrt" => f64::sqrt, "cbrt" => f64::cbrt, "abs" => f64::abs, "sign" => sign,
        "floor" => f64::floor, "ceil" => f64::ceil, "round" => f64::round, "fact" => fact,
        _ => return None,
    })
}
fn f2(n: &str) -> Option<fn(f64, f64) -> f64> {
    Some(match n {
        "min" => f64::min, "max" => f64::max, "atan2" => f64::atan2, "mod" => f64::rem_euclid,
        _ => return None,
    })
}

pub struct Parser<'a> {
    s: Vec<char>,
    i: usize,
    names: &'a Names,
    locals: Vec<String>,
}

type R<T> = Result<T, String>;

/// Parse an expression; `locals` are bound names such as `x`.
pub fn parse(src: &str, names: &Names, locals: &[&str]) -> R<E> {
    let mut p = Parser {
        s: src.chars().collect(), i: 0, names,
        locals: locals.iter().map(|s| s.to_string()).collect(),
    };
    let e = p.cmp()?;
    p.ws();
    if p.i < p.s.len() {
        return Err(format!("unexpected `{}` in expression `{src}`", p.s[p.i..].iter().collect::<String>()));
    }
    Ok(e)
}

impl Parser<'_> {
    fn ws(&mut self) {
        while self.i < self.s.len() && self.s[self.i].is_whitespace() { self.i += 1 }
    }
    fn peek(&mut self) -> char {
        self.ws();
        *self.s.get(self.i).unwrap_or(&'\0')
    }
    fn eat(&mut self, c: char) -> bool {
        if self.peek() == c { self.i += 1; true } else { false }
    }
    fn need(&mut self, c: char) -> R<()> {
        if self.eat(c) { Ok(()) } else {
            Err(format!("expected `{c}` in expression `{}`", self.s.iter().collect::<String>()))
        }
    }
    fn cmp(&mut self) -> R<E> {
        let a = self.sum()?;
        let c = self.peek();
        if !matches!(c, '<' | '>' | '=') { return Ok(a) }
        self.i += 1;
        let eq = self.s.get(self.i) == Some(&'=');
        if eq { self.i += 1 }
        let op = match (c, eq) { ('<', true) => 'l', ('>', true) => 'g', ('=', _) => '=', _ => c };
        Ok(E::Bin(op, Box::new(a), Box::new(self.sum()?)))
    }
    fn sum(&mut self) -> R<E> {
        let mut a = self.prod()?;
        loop {
            let c = self.peek();
            if c != '+' && c != '-' { return Ok(a) }
            self.i += 1;
            a = E::Bin(c, Box::new(a), Box::new(self.prod()?));
        }
    }
    fn prod(&mut self) -> R<E> {
        let mut a = self.unary()?;
        loop {
            let c = self.peek();
            if matches!(c, '*' | '/' | '%') {
                self.i += 1;
                a = E::Bin(c, Box::new(a), Box::new(self.unary()?));
            } else if c == '(' || c.is_alphabetic() {
                // implicit product: 2x, 3(x+1), (x)(y)
                a = E::Bin('*', Box::new(a), Box::new(self.power()?));
            } else {
                return Ok(a);
            }
        }
    }
    fn unary(&mut self) -> R<E> {
        if self.eat('-') { return Ok(E::Neg(Box::new(self.unary()?))) }
        self.eat('+');
        self.power()
    }
    fn power(&mut self) -> R<E> {
        let mut a = self.atom()?;
        while self.peek() == '!' { self.i += 1; a = E::Fact(Box::new(a)) }
        if self.eat('^') {
            let b = if self.eat('-') { E::Neg(Box::new(self.power()?)) } else { self.power()? };
            return Ok(E::Bin('^', Box::new(a), Box::new(b)));
        }
        Ok(a)
    }
    fn args(&mut self) -> R<Vec<E>> {
        self.need('(')?;
        let mut v = vec![];
        if self.eat(')') { return Ok(v) }
        loop {
            v.push(self.cmp()?);
            if self.eat(')') { return Ok(v) }
            self.need(',')?;
        }
    }
    fn ident(&mut self) -> String {
        self.ws();
        let st = self.i;
        while self.i < self.s.len() && (self.s[self.i].is_alphanumeric() || self.s[self.i] == '_') { self.i += 1 }
        self.s[st..self.i].iter().collect()
    }
    fn atom(&mut self) -> R<E> {
        let c = self.peek();
        if self.eat('(') {
            let e = self.cmp()?;
            self.need(')')?;
            return Ok(e);
        }
        if self.eat('|') {
            let e = self.sum()?;
            self.need('|')?;
            return Ok(E::F1(f64::abs, Box::new(e)));
        }
        if c.is_ascii_digit() || c == '.' {
            let st = self.i;
            while self.i < self.s.len() {
                let d = self.s[self.i];
                let range = d == '.' && self.s.get(self.i + 1) == Some(&'.');
                if (d.is_ascii_digit() || d == '.') && !range { self.i += 1 } else { break }
            }
            let t: String = self.s[st..self.i].iter().collect();
            return t.parse().map(E::Num).map_err(|_| format!("bad number `{t}`"));
        }
        if !c.is_alphabetic() {
            return Err(format!("expected a value in expression `{}`", self.s.iter().collect::<String>()));
        }
        let id = self.ident();
        if matches!(id.as_str(), "sum" | "prod" | "int") && self.peek() == '(' {
            // sum(k, 0, n, body)
            self.need('(')?;
            let var = self.ident();
            self.need(',')?;
            let lo = self.cmp()?;
            self.need(',')?;
            let hi = self.cmp()?;
            self.need(',')?;
            let slot = self.locals.len();
            if slot >= 8 { return Err("too many nested bound variables".into()) }
            self.locals.push(var);
            let body = self.cmp()?;
            self.locals.pop();
            self.need(')')?;
            let kind = match id.as_str() { "sum" => '+', "prod" => '*', _ => 'i' };
            return Ok(E::Fold(kind, slot, Box::new(lo), Box::new(hi), Box::new(body)));
        }
        if id == "d" && self.peek() == '(' && !self.names.fns.contains_key("d") {
            // d(expr, x): derivative at the current x. d(expr, x, a): at x = a.
            self.need('(')?;
            let save = self.i;
            // find the bound name first
            let (mut depth, mut j, mut cuts) = (0, self.i, vec![]);
            while j < self.s.len() {
                match self.s[j] { '(' => depth += 1, ')' if depth == 0 => break, ')' => depth -= 1,
                    ',' if depth == 0 => cuts.push(j), _ => {} }
                j += 1;
            }
            if cuts.is_empty() { return Err("write a derivative as d(f(x), x)".into()) }
            let end = cuts.get(1).copied().unwrap_or(j);
            let var: String = self.s[cuts[0] + 1..end].iter().collect::<String>().trim().into();
            let at = if cuts.len() > 1 {
                self.i = cuts[1] + 1;
                self.cmp()?
            } else {
                self.lookup(&var)?
            };
            self.i = save;
            let slot = self.locals.len();
            if slot >= 8 { return Err("too many nested bound variables".into()) }
            self.locals.push(var);
            let body = self.cmp()?;
            self.locals.pop();
            self.i = j + 1;
            // bind slot = at, then differentiate: a one-term sum does the binding
            return Ok(E::Fold('+', slot, Box::new(at.clone()), Box::new(at), Box::new(E::Diff(slot, Box::new(body)))));
        }
        if self.peek() == '(' {
            if let Some(&i) = self.names.fns.get(&id) {
                let a = self.args()?;
                if a.len() != self.names.funcs[i].args {
                    return Err(format!("`{id}` takes {} argument(s), got {}", self.names.funcs[i].args, a.len()));
                }
                return Ok(E::Call(i, a));
            }
            if id == "if" {
                let mut a = self.args()?.into_iter();
                return match (a.next(), a.next(), a.next(), a.next()) {
                    (Some(c), Some(x), Some(y), None) => Ok(E::If(Box::new(c), Box::new(x), Box::new(y))),
                    _ => Err("write if(condition, a, b)".into()),
                };
            }
            if let Some(f) = f1(&id) {
                let mut a = self.args()?;
                if a.len() != 1 { return Err(format!("`{id}` takes 1 argument")) }
                return Ok(E::F1(f, Box::new(a.remove(0))));
            }
            if let Some(f) = f2(&id) {
                let mut a = self.args()?;
                if a.len() != 2 { return Err(format!("`{id}` takes 2 arguments")) }
                let b = a.pop().unwrap();
                return Ok(E::F2(f, Box::new(a.pop().unwrap()), Box::new(b)));
            }
        }
        self.lookup(&id)
    }
    fn lookup(&self, id: &str) -> R<E> {
        if let Some(i) = self.locals.iter().rposition(|l| l == id) { return Ok(E::Loc(i)) }
        if let Some(&i) = self.names.vars.get(id) { return Ok(E::Var(i)) }
        match id {
            "pi" => Ok(E::Num(std::f64::consts::PI)),
            "tau" => Ok(E::Num(std::f64::consts::TAU)),
            "e" => Ok(E::Num(std::f64::consts::E)),
            _ => Err(format!("unknown name `{id}` (define it with `let {id} = ...` or `fn {id}(x) = ...`)")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ev(s: &str, x: f64) -> f64 {
        parse(s, &Names::default(), &["x"]).unwrap().eval(&[], &[], &mut [x, 0., 0., 0., 0., 0., 0., 0.])
    }
    #[test]
    fn arithmetic() {
        assert_eq!(ev("2x^2 - 3(x+1)", 3.0), 6.0);
        assert_eq!(ev("-x^2", 3.0), -9.0);
        assert_eq!(ev("(-1)^3 * 4!", 0.0), -24.0);
        assert_eq!(ev("2^-1", 0.0), 0.5);
        assert_eq!(ev("if(x<2, 1, 5)", 3.0), 5.0);
        assert_eq!(ev("|x| + 1", -3.0), 4.0);
    }
    #[test]
    fn folds() {
        let cos6 = ev("sum(k,0,3,(-1)^k*x^(2k)/(2k)!)", 1.0);
        assert!((cos6 - (1.0 - 0.5 + 1.0 / 24.0 - 1.0 / 720.0)).abs() < 1e-12);
        // a fractional bound adds half of the last term
        assert!((ev("sum(k,0,1.5,x^k)", 2.0) - 5.0).abs() < 1e-12);
        assert!((ev("int(t,0,x,t^2)", 3.0) - 9.0).abs() < 1e-9);
    }
    #[test]
    fn derivatives() {
        assert!((ev("d(sin(x),x)", 1.0) - 1f64.cos()).abs() < 1e-9);
        assert!((ev("d(t^3,t,2)", 0.0) - 12.0).abs() < 1e-8);
        assert!((ev("d(d(cos(x),x),x)", 0.0) + 1.0).abs() < 1e-6);
    }
    #[test]
    fn errors() {
        let n = Names::default();
        assert!(parse("2 +", &n, &[]).is_err());
        assert!(parse("y + 1", &n, &["x"]).unwrap_err().contains("unknown name `y`"));
        assert!(parse("sin(1", &n, &[]).is_err());
    }
}
