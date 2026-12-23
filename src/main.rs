use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use whyframe::{check, draw, scene, script, video};

const HELP: &str = "whyframe: math explainer videos from a short text script

  whyframe make   FILE.why [same options]  check, fix label clashes, render. Stops on layout faults
  whyframe render FILE.why [-o OUT.mp4] [--size 1080] [--fps 30] [--pace 1.2] [--voice CMD]
  whyframe check  FILE.why            timing and warnings, no video (add --outline for every caption)
  whyframe sheet  FILE.why [-o OUT.png] [--steps 3..9] [--cols 4]   one picture per caption
  whyframe frame  FILE.why SECONDS [-o OUT.png]
  whyframe guide                      the script language on one page

render also writes OUT.srt. --pace 1.2 slows reading time by 20%.
--voice CMD speaks the captions: CMD gets a file with lines `out.wav<TAB>text` and writes 16-bit wavs.";

struct Cli { pos: Vec<String>, opt: std::collections::HashMap<String, String> }

fn cli() -> Result<Cli, String> {
    let mut c = Cli { pos: vec![], opt: Default::default() };
    let mut a = std::env::args().skip(1);
    while let Some(x) = a.next() {
        if x == "--outline" || x == "--help" || x == "-h" { c.opt.insert(x.trim_start_matches('-').into(), String::new()); }
        else if x.starts_with('-') && x.len() > 1 {
            let k = if x == "-o" { "out" } else { x.trim_start_matches('-') };
            if !["out", "size", "fps", "pace", "voice", "steps", "cols", "crf"].contains(&k) { return Err(format!("unknown option {x}\n\n{HELP}")) }
            let v = a.next().ok_or(format!("{x} needs a value"))?;
            c.opt.insert(k.into(), v);
        } else { c.pos.push(x) }
    }
    Ok(c)
}

impl Cli {
    fn num<T: std::str::FromStr>(&self, k: &str, d: T) -> Result<T, String> {
        self.opt.get(k).map_or(Ok(d), |v| v.parse().map_err(|_| format!("--{k} {v}: not a number")))
    }
}

/// Speak every caption with the given command; returns the clips in order.
fn speak(cmd: &str, sc: &script::Script, dir: &Path) -> Result<Vec<(Vec<i16>, u32)>, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut list = String::new();
    let mut files = vec![];
    for it in &sc.items {
        let script::Item::Beat { text, spoken, .. } = it else { continue };
        if text.is_empty() { continue }
        let say = spoken.clone().unwrap_or_else(|| script::plain(text));
        // the name depends on the words, so unchanged captions are not spoken again
        let h = say.bytes().chain(cmd.bytes()).fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
        let f = dir.join(format!("{h:016x}.wav"));
        if !f.exists() { list += &format!("{}\t{say}\n", f.display()) }
        files.push(f);
    }
    if !list.is_empty() {
        let l = dir.join("list.tsv");
        std::fs::write(&l, list).map_err(|e| e.to_string())?;
        let mut w = cmd.split_whitespace();
        let st = Command::new(w.next().ok_or("--voice needs a command")?).args(w).arg(&l).status().map_err(|e| format!("voice command: {e}"))?;
        if !st.success() { return Err("the voice command failed".into()) }
    }
    files.iter().map(|f| video::wav(f)).collect()
}

fn run() -> Result<(), String> {
    let c = cli()?;
    let cmd = c.pos.first().map(|s| s.as_str()).unwrap_or("");
    if cmd.is_empty() || c.opt.contains_key("help") || c.opt.contains_key("h") { println!("{HELP}"); return Ok(()) }
    if cmd == "guide" { println!("{}", include_str!("../docs/language.md")); return Ok(()) }
    if !["make", "render", "check", "sheet", "frame"].contains(&cmd) { return Err(format!("unknown command {cmd}\n\n{HELP}")) }
    let file = PathBuf::from(c.pos.get(1).ok_or("which script? Give a .why file")?);
    let src = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let show = |e: script::Err| format!("{}:{}: {}\n  {}", file.display(), e.line, e.msg, src.lines().nth(e.line.saturating_sub(1)).unwrap_or("").trim());
    let mut sc = script::parse(src.trim_start_matches('\u{feff}')).map_err(show)?;
    sc.pace *= c.num("pace", 1.0)?;
    let clock = std::time::Instant::now();
    let clips = match c.opt.get("voice") {
        // report script mistakes before spending time on the voice
        Some(v) => { scene::build(&sc, None).map_err(show)?; Some(speak(v, &sc, &file.with_extension("voice"))?) }
        None => None,
    };
    let lens: Option<Vec<f64>> = clips.as_ref().map(|v| v.iter().map(|c| c.0.len() as f64 / c.1 as f64).collect());
    let mut s = scene::build(&sc, lens.as_deref()).map_err(show)?;
    check::settle(&mut s);
    let out = |ext: &str| c.opt.get("out").map(PathBuf::from).unwrap_or(file.with_extension(ext));
    match cmd {
        "check" => {
            if c.opt.contains_key("outline") { print!("{}", check::outline(&s)) }
            let w = check::check(&sc, &s);
            for (l, m) in &w { println!("L{l}: {m}") }
            println!("{} captions, {}:{:02}, {} warning(s)", s.caps.len(), s.end as u32 / 60, s.end as u32 % 60, w.len());
        }
        "sheet" => {
            let (a, b) = match c.opt.get("steps") {
                Some(r) => r.split_once("..").and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))).ok_or("--steps 3..9")?,
                None => (1, usize::MAX),
            };
            let n = video::sheet(&s, &out("png"), a, b, c.num("cols", 4)?)?;
            println!("{} ({n} steps, left to right)", out("png").display());
        }
        "frame" => {
            let t: f64 = c.pos.get(2).and_then(|t| t.parse().ok()).ok_or("frame FILE.why SECONDS")?;
            let h: u32 = c.num("size", 1080)?;
            let mut pm = tiny_skia::Pixmap::new(h * 16 / 9, h).ok_or("bad --size")?;
            draw::frame(&s, t, &mut pm);
            pm.save_png(out("png")).map_err(|e| e.to_string())?;
            println!("{}", out("png").display());
        }
        _ => {
            if cmd == "make" {
                for (l, m) in check::check(&sc, &s) { println!("L{l}: {m}") }
                let n = check::layout(&s).len();
                if n > 0 { return Err(format!("{n} layout fault(s) above; nothing rendered. Fix them, or use `render` to ignore them")) }
            }
            let o = video::Opts { height: c.num("size", 1080)?, fps: c.num("fps", 30)?, crf: c.num("crf", 18)? };
            if !(120..=4320).contains(&o.height) || !(1..=120).contains(&o.fps) { return Err("--size is 120 to 4320, --fps is 1 to 120".into()) }
            let mp4 = out("mp4");
            let audio = match &clips {
                Some(v) => { let p = file.with_extension("voice").join("track.wav"); video::mix(&s, v, &p)?; Some(p) }
                None => None,
            };
            let (n, drawn) = video::render(&s, &mp4, audio.as_deref(), &o)?;
            std::fs::write(mp4.with_extension("srt"), video::srt(&s)).map_err(|e| e.to_string())?;
            println!("{} {}:{:02}, {n} frames ({drawn} drawn) in {:.1} s", mp4.display(), s.end as u32 / 60, s.end as u32 % 60, clock.elapsed().as_secs_f64());
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() { Ok(()) => ExitCode::SUCCESS, Err(e) => { eprintln!("error: {e}"); ExitCode::FAILURE } }
}
