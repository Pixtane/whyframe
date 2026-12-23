---
name: "whyframe-video"
description: "Make a video that explains a topic, mainly math, with moving geometry. Use for any explanation video, animation or .why script."
---

# Explanation videos with whyframe

You write a short text script (`.why`); the program draws, times, checks and renders it. Your effort goes into **finding the picture that makes the idea obvious**, not into code.

## 1. Plan the lesson before writing (short, in your head)

Do not ask the user anything first. Decide:

1. **One question** the video answers, phrased as "why" or "how". A second idea is a second video. About 2 minutes, 9 to 13 captions.
2. **The picture.** Which shape, when it moves, *is* the idea? If the formula could be deleted and the video still made sense, you have it. If the video would be formulas with decoration, keep looking (table below).
3. **The smallest concrete case**: real numbers, one function, n = 2 or 3. General letters come last.
4. **The kind of knowledge**, which sets the shape of the video:

| kind | shape |
|---|---|
| principle, theorem ("why does it work") | question → concrete case → the moving picture → the viewer predicts → reveal → name it with a formula → where it breaks → new case for the viewer |
| procedure ("how to solve") | full example with each step's purpose → same type, last step left to the viewer → twin problem, viewer alone |
| concept, definition ("what counts as") | example and look-alike non-example side by side → the one feature that separates them → definition, each clause pointed at on the picture → new cases to sort |
| proof | key idea in one sentence as a picture → 3 or 4 moves → each move shown, then written |

## 2. Rules for every video

- **Geometry carries the claim.** At least 60% of captions draw or move a shape. Formulas only label what is already visible, in the same colour as the shape.
- **Concrete → picture → symbol.** No general formula, definition or Greek letter before the viewer has seen the thing it names.
- **One new thing per caption.** One short sentence or two (under 125 characters), plain words. Objects that come back from the previous section enter together with `+` and `0.6s`.
- **Change one thing at a time.** Prefer sliding a number with `set` over showing a new picture. Slide slowly (3 to 4 s), sometimes back and forth.
- **Ask before the reveal.** One `?` before the key reveal (6 s): a prediction the picture then answers. The last section is the viewer's turn: a new case of the same idea, 15 s, then the answer.
- **Link two views** when the idea is an equality: two plots side by side driven by one variable, with the same live number on both.
- **Show where it fails** if that sharpens the idea: one example, two captions.
- **Close with a task for tomorrow**: what to draw or explain from memory on a blank page.
- A follow-up video opens with a recall question about the previous one.
- **Every number on screen is computed** by the program with `{=expr}`, never typed from memory. State only standard facts you are sure of.

### Finding the picture

| idea | picture |
|---|---|
| derivative | zoom in until the curve is a line; growing square with thin strips; tangent that rolls with a live slope |
| integral, accumulation | area that fills as a point moves, a second plot drawing its size |
| limit, ε–δ, continuity | horizontal band; slide δ until the curve stays inside; a jump that no δ can fix |
| sequence, series | dots entering a band; strips that fill a shape; bars whose ratio decides |
| Taylor, approximation | curve hugging another; error corridor that closes |
| L'Hôpital, small o | zoom at the common zero: two lines, ratio of heights |
| mean value theorem | slide a parallel chord until it touches |
| matrix, determinant, eigenvector | `mesh` that warps; area of the unit square; arrow that keeps its direction |
| complex numbers | rotation of the plane with `mesh`; angle and length |
| sine, cosine, identities | point on a circle with `brace`; areas |
| identity in algebra | squares and rectangles cut and moved |
| induction, recursion | a shape plus one layer; `each` in steps |
| probability, Bayes | unit square split into areas |
| combinatorics | paths on a grid, pairs in a triangle |
| graphs, algorithms | `node`/`edge` coloured step by step, `cells` or `code` beside it |

## 3. Work: the video is ready within a minute of the request

The user waits with a stopwatch. Exactly two steps after reading this skill: **one Bash call, then send the file.** So no questions, plan, task list, progress messages, web search, memory or other skills, looking around in folders, Python checks, contact sheets or test renders. Think only as long as it takes to find the picture, then write. If the topic is ambiguous, take the most likely reading and say so in the final message.

**Step 1.** One call in the cloud shell (`Bash`), script included, timeout 180 s:

```bash
cd /tmp && cat > NAME.why <<'WHY'
...the script...
WHY
W=$HOME/.whyframe; [ -x $W ] || { curl -sfL https://raw.githubusercontent.com/Pixtane/whyframe/dist/whyframe-linux-x64.gz | gunzip > $W && chmod +x $W; }
command -v ffmpeg >/dev/null || { pip install -q --break-system-packages imageio-ffmpeg; export WHYFRAME_FFMPEG=$(python3 -c "import imageio_ffmpeg as f; print(f.get_ffmpeg_exe())"); }
mkdir -p /mnt/user-data/outputs && $W make NAME.why -o /mnt/user-data/outputs/NAME.mp4
```

`make` checks the script, moves clashing labels, fits geometry to the stage and renders (about 8 s for 2 minutes of video). It prints advice such as "split the caption": leave that for next time. If it stops with an error or a layout fault, correct that line with `sed` and run `make` again. **Never build from source** (it takes many minutes). If the download fails, say so and stop.

**Step 2.** Send the mp4 (render). Message: one line on the idea, one question to try before watching. If the topic needs more, offer the next part in one sentence.

**Size:** 9 to 13 captions, about 2 minutes, at most 45 lines of script. A big topic: make the part that carries the "why" now, offer the rest as part 2.

**Only when they ask for a longer or polished video** (minutes are fine then): up to 25 captions, check claims in Python, run `$W sheet NAME.why -o sheet.png` and look at it once before `make`.

If they say it was too fast: `--pace 1.3`. If they did not follow a step, do not add words to it: replace its picture, or go one step more concrete.

**Voice only if they ask** (English): `pip install kokoro-onnx`, then `--voice "python3 voice.py"` with https://raw.githubusercontent.com/Pixtane/whyframe/main/tools/voice.py (it downloads a 120 MB model, so it takes longer: say so). Captions with formulas then need a `~ spoken version` line. Subtitles always stay on.

## 4. The script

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

### Objects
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

### Changes
`set h=0.1 n=20 3s` animates numbers, and everything that uses them moves · `zoom P x=0..1 y=0..1 2s` · `morph e $new$` (equal symbols travel) · `mark e $part$ red` (all places; `#2` second only) · `mark A 2..4 green`, `mark T r2`, `mark T c3`, `mark code 3` · `unmark e` · `color p red` · `put A 3 "7"` · `hide a b` · `show a` (after `hidden` or `hide`) · `dim a` · `undim a` · `focus a b` · `unfocus` · `pulse a` · `clear` · `wait 1`

### Expressions
`2x`, `x^2`, `k!`, `|x|`, sin cos tan exp ln log sqrt abs min max floor round mod, `sum(k,0,n,...)`, `prod(...)`, `int(t,0,x,...)`, `d(f(x),x)` derivative, `d(f(t),t,a)` derivative at a, `if(x<1,a,b)`, pi, e. A fractional n in `sum` blends the last term in, so `set n=5` grows terms smoothly. Live numbers in any text: `{=expr:.3}`, `{=expr:e1}` for powers of ten.

### Formulas (Typst math, no backslashes)
`x^(n+1)/(n+1)!`, `sum_(k=0)^oo`, `integral_0^1 f(x) dif x`, `lim_(x->0)`, `sqrt(x)`, `abs(x)`, `vec(1,2)`, `mat(1,2;3,4)`, `f'(x)`, `<= >= != -> approx dot times in RR`, `epsilon delta pi`, `cases(a "if" x>0, b "else")`. Letters side by side need a space: `2 a b`. Words in quotes: `"area"`. Comma as decimal mark: `0","5`. Use `abs(x)^2`, not `|x|^2`.

### Example

```
title Why the slope of x² is 2x
let h = 0.8
# A square that grows
> Take a *square* with side $x$. Its area is $x^2$.
  plot P x=-0.4..4 y=-0.4..3.4 bare
  poly s (0,0) (2,0) (2,2) (0,2) blue $x^2$
  brace b (0,0) (0,2) $x$ blue
> Let the side grow by a little $h$. What do we *gain*?
  poly r (2,0) (2+h,0) (2+h,2) (2,2) orange $x h$
  + poly t (0,2) (2,2) (2,2+h) (0,2+h) orange $x h$
  poly c (2,2) (2+h,2) (2+h,2+h) (2,2+h) red
  brace g (2+h,0) (2,0) $h$ orange
? Two strips and one corner. Which part stops mattering when $h$ shrinks? | 5
> The *corner* vanishes first. Two strips of length $x$ remain, so the slope is $2x$.
  set h=0.12 3s
  tex e $((x+h)^2 - x^2)/h = 2x + h$ @right size=0.8
  mark e $2x$ orange
```

### Things that go wrong

- Two plots on stage: write the plot's name in every action on it.
- A label on a curve or near an axis: move it with `dir=` or `at=`. Inside a filled shape: `note` without `dir`.
- Do not fill an area in the colour of a curve that crosses it.
- A formula that arrives only at the end leaves its side empty until then: put it `@top`.
- `hide` what the next caption does not need. Two plots plus two formulas is the limit.
- `set` must use a variable made with `let`; put `let` lines right under the section header.
- Vertical scale: when values grow or shrink a lot, `zoom` the plot with them.