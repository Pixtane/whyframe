# The .why script on one page

A script is captions, and under each caption what the picture does. The viewer reads first, then the picture moves. Actions run one after another; `+` in front runs an action together with the previous one. In this first block the right column is explanation, not syntax.

```
title Why the slope of x² is 2x     (optional: lang uk|en, theme ink|paper, font serif|sans, pace 1.2)
fn f(x) = x^2                       functions; fn T(x,m) = sum(k,0,m, x^k/k!)
let h = 0.8                         a number you can animate with `set`
# Section name                      clears the stage. `## Name` keeps it
> Caption with *key word* and $x^2$. One idea, up to 125 characters
~ Spoken version (only for --voice, when the caption has formulas)
  plot P x=-3..3 y=-1..9            what the picture does (indent is optional)
  curve c f(x) $x^2$
? A question for the viewer | 8     shows a countdown of 8 s; actions under it run before the countdown
```

**Order of words:** `verb name [plot] what... color @place 2s key=value "text" $math$`. Every object has a name (`_` if you never need it). The plot name may be left out: the newest plot is used. With two plots, always write it. Expressions in points, `x=`, `set` take no spaces outside brackets.

**Colours:** blue orange green red purple yellow teal gray ink. **Places:** @left @right @center @top @bottom (default: plot left, formulas right, alone = center). Objects get a fixed slot; one that appears after another is hidden reuses its slot. `split 0.6` sets the left share.

## Objects
| | |
|---|---|
| `plot P x=a..b y=c..d "x" "y"` | axes. `ticks=1`, `ticks=pi`, `ticks=none`, `grid`, `equal` (same scale), `bare` (no axes, for geometry: the range fits itself to the shapes) |
| `curve c P expr` | y of x. `x=0..w`, `dash thin thick`, label with `at=1.5 dir=ne` |
| `param c P (cos(t),sin(t)) t=0..2pi` | parametric curve |
| `area a P f(x) g(x) x=0..w` | region between two curves (g = 0 if left out) |
| `rects r P f(x) n x=0..2` | n rectangles, `at=0` left, `at=1` right, `at=0.5` middle |
| `dot p P (a,f(a)) $A$` | `open` for a hollow dot |
| `seg s P (0,0) (1,h) "3"` | also `arrow`, `path` (many points) |
| `poly q P (0,0) (1,0) (1,1) $S$` | filled shape, label in its middle |
| `circle c P (0,0) 1` | `fill` |
| `angle a P (vertex) (p) (q) $theta$` | |
| `brace b P (p) (q) $x$` | bracket on the left side when going from p to q |
| `note n P (1,2) $y=x$ dir=ne` | text on the plot |
| `mesh g P (x+s*y,y) step=1` | grid of the plane under a map: animate s to show the motion |
| `field v P (-y,x)` | vector field |
| `node a P (1,2) "A"`, `edge a b -> "5"` | graphs. The edge is called `a-b` |
| `tex e $...$ @right size=0.8`, `text t "..."` | formula, words |
| `tag t e $part$ "meaning" [above]`, `box b e $part$` | explain or frame a part of a formula |
| `cells A 3 1 4 index` | boxes (array); a grid with `\| 1 2 3` rows below. `from=0` numbers from 0 |
| `table T rows=2` | rows below as `\| a \| $b$ \| {=f(2):.3}`; later `rows T 4` |
| `code c` | lines below as `\| x = 1` |
| `each k=1..5 seg s (k,0) (k,f(k))` | a family; `s` means all of them, `s[2]` one |

## Changes
`set h=0.1 n=20 3s` animates numbers, and everything that uses them moves · `zoom P x=0..1 y=0..1 2s` · `morph e $new$` (equal symbols travel) · `mark e $part$ red` (all places; `#2` second only) · `mark A 2..4 green`, `mark T r2`, `mark T c3`, `mark code 3` · `unmark e` · `color p red` · `put A 3 "7"` · `hide a b` · `show a` (after `hidden` or `hide`) · `dim a` · `undim a` · `focus a b` · `unfocus` · `pulse a` · `clear` · `wait 1`

## Expressions
`2x`, `x^2`, `k!`, `|x|`, sin cos tan exp ln log sqrt abs min max floor round mod, `sum(k,0,n,...)`, `prod(...)`, `int(t,0,x,...)`, `d(f(x),x)` derivative, `d(f(t),t,a)` derivative at a, `if(x<1,a,b)`, pi, e. A fractional n in `sum` blends the last term in, so `set n=5` grows terms smoothly. Live numbers in any text: `{=expr:.3}`, `{=expr:e1}` for powers of ten.

## Formulas (Typst math, no backslashes)
`x^(n+1)/(n+1)!`, `sum_(k=0)^oo`, `integral_0^1 f(x) dif x`, `lim_(x->0)`, `sqrt(x)`, `abs(x)`, `vec(1,2)`, `mat(1,2;3,4)`, `f'(x)`, `<= >= != -> approx dot times in RR`, `epsilon delta pi`, `cases(a "if" x>0, b "else")`. Letters side by side need a space: `2 a b`. Words in quotes: `"area"`. Comma as decimal mark: `0","5`. Use `abs(x)^2`, not `|x|^2`.
