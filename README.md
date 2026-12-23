# whyframe

Math explainer videos from a short text script. One program, no Python, no LaTeX.

![The drop on the left always equals the area on the right](docs/media/half.gif)

```
title Why the slope of x² is 2x
let h = 0.8
> Take a *square* with side $x$. Its area is $x^2$.
  plot P x=-0.4..4 y=-0.4..3.4 bare
  poly s (0,0) (2,0) (2,2) (0,2) blue $x^2$
> Let the side grow by a little $h$. What do we *gain*?
  poly r (2,0) (2+h,0) (2+h,2) (2,2) orange $x h$
  poly t (0,2) (2,2) (2,2+h) (0,2+h) orange $x h$
> Two strips of length $x$ remain, so the slope is $2x$.
  set h=0.12 3s
```

```
whyframe make square.why      # square.mp4 + square.srt
```

`>` is a caption. The lines under it are what the picture does. `set h=0.12` moves the number, and every shape, label and formula that uses `h` moves with it. The whole language fits on [one page](docs/language.md).

## Why another one

[Manim](https://github.com/ManimCommunity/manim) can draw almost anything. whyframe does less, and is built for one job: a person, or an AI assistant, turning one idea into a short video that someone can follow.

- **Short scripts.** There are no coordinates to work out for text. Objects get a place for their whole life, so nothing jumps or overlaps.
- **Fast.** A frame depends only on its time, so all cores draw at once. Still pictures are drawn and sent once.
- **Paced for the viewer.** The caption comes first, and the picture moves after the time it takes to read it. `? question | 8` stops the video and lets the viewer think.
- **It checks the teaching, too.** `whyframe check` finds overlaps and things off the stage. It also warns about too many new things at once, formulas before pictures, and steps where nothing happens on screen.

### Speed

The same two scenes, 1080p at 30 fps, on the same 2-core machine, manim with an empty cache:

| scene | Manim Community 0.22.1 | whyframe |
|---|---|---|
| [curve that grows terms](docs/bench/bench.why) | 9.6 s for 20 s of video | 3.0 s for 23 s of video |
| [matrix that moves a grid](docs/bench/bench2.why) | 20.5 s for 31 s of video | 5.2 s for 31 s of video |

A full 4:52 lesson at 1080p takes about 28 s on a laptop.

## Install

Linux: `curl -sfL https://raw.githubusercontent.com/Pixtane/whyframe/dist/whyframe-linux-x64.gz | gunzip > whyframe && chmod +x whyframe`. Elsewhere, run `cargo install --git https://github.com/Pixtane/whyframe`. You also need [ffmpeg](https://ffmpeg.org) (Windows: `winget install ffmpeg`).

## Commands

```
whyframe make   FILE.why                 check, move clashing labels, render (options as below)
whyframe render FILE.why [-o OUT.mp4] [--size 1080] [--fps 30] [--pace 1.2] [--voice CMD]
whyframe check  FILE.why [--outline]     warnings and timing, no video
whyframe sheet  FILE.why [--steps 3..9]  one picture per caption, to review the whole video at a glance
whyframe frame  FILE.why SECONDS         one frame as a png
whyframe guide                           the language on one page
```

**Voice (optional, English):** `pip install kokoro-onnx`, then `--voice "python3 tools/voice.py"`. It runs offline after downloading the model once. Any other program works as well: it gets a file with lines `out.wav<TAB>text`. With a voice, words and picture run together.

**With Claude or another assistant:** [skill/SKILL.md](skill/SKILL.md) teaches it how to plan a lesson and write the script.

![The error is trapped in a corridor that closes as terms are added](docs/media/corridor.gif)

Examples: [Taylor series, part 1](examples/taylor-1.uk.why) and [part 2](examples/taylor-2.uk.why) (in Ukrainian), [the square](examples/square.en.why), [every feature](examples/tour.why).

## Limits

Only 2D. No images, and no interactive window. Formulas use [Typst](https://typst.app) syntax, not LaTeX.

## Licence

MIT. The bundled fonts are under the SIL Open Font License. Typesetting is done by [Typst](https://github.com/typst/typst), drawing by [tiny-skia](https://github.com/linebender/tiny-skia).
