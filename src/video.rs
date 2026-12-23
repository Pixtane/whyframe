//! Frames to a finished mp4: rendered on all cores, piped to ffmpeg in order.
use crate::draw;
use crate::scene::Scene;
use crate::script::plain;
use rayon::prelude::*;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use tiny_skia::Pixmap;

pub struct Opts { pub height: u32, pub fps: u32, pub crf: u32 }

/// RGBA to planar 4:2:0 (BT.709, video range). Most of a frame is plain background,
/// so blocks of 8x2 pixels in the corner's colour are copied, not computed.
fn yuv(pm: &Pixmap, mut out: Vec<u8>) -> Vec<u8> {
    let (w, h) = (pm.width() as usize, pm.height() as usize);
    let d = pm.data();
    let luma = |p: &[u8]| ((47 * p[0] as u32 + 157 * p[1] as u32 + 16 * p[2] as u32 + 4224) >> 8) as u8;
    let cb = |r: i32, g: i32, b: i32| ((-26 * r - 86 * g + 112 * b + 32896) >> 8).clamp(16, 240) as u8;
    let cr = |r: i32, g: i32, b: i32| ((112 * r - 102 * g - 10 * b + 32896) >> 8).clamp(16, 240) as u8;
    let mut plain = [0u8; 32];
    plain.chunks_exact_mut(4).for_each(|c| c.copy_from_slice(&d[..4]));
    let (r, g, b) = (d[0] as i32, d[1] as i32, d[2] as i32);
    out.resize(w * h * 3 / 2, 0);
    let (y, uv) = out.split_at_mut(w * h);
    let (u, v) = uv.split_at_mut(w * h / 4);
    y.fill(luma(&d[..4]));
    u.fill(cb(r, g, b));
    v.fill(cr(r, g, b));
    for row in 0..h / 2 {
        let (top, low) = d[row * 2 * w * 4..(row + 1) * 2 * w * 4].split_at(w * 4);
        let (yt, yl) = y[row * 2 * w..(row + 1) * 2 * w].split_at_mut(w);
        let (ur, vr) = (&mut u[row * w / 2..(row + 1) * w / 2], &mut v[row * w / 2..(row + 1) * w / 2]);
        for x in (0..w).step_by(8) {
            let e = (x + 8).min(w);
            let (a, b) = (&top[x * 4..e * 4], &low[x * 4..e * 4]);
            if a == &plain[..a.len()] && b == &plain[..b.len()] { continue }
            for (o, p) in yt[x..e].iter_mut().zip(a.chunks_exact(4)) { *o = luma(p) }
            for (o, p) in yl[x..e].iter_mut().zip(b.chunks_exact(4)) { *o = luma(p) }
            for c in 0..(e - x) / 2 {
                let i = c * 8;
                let s = |k: usize| (a[i + k] as i32 + a[i + 4 + k] as i32 + b[i + k] as i32 + b[i + 4 + k] as i32) >> 2;
                ur[x / 2 + c] = cb(s(0), s(1), s(2));
                vr[x / 2 + c] = cr(s(0), s(1), s(2));
            }
        }
    }
    out
}

/// Runs of frames that look the same: (time, repeats).
fn runs(s: &Scene, fps: u32) -> Vec<(f64, u32)> {
    let n = (s.end * fps as f64).ceil() as u64;
    let mut out: Vec<(f64, u32)> = vec![];
    let mut last_gap = usize::MAX;
    for i in 0..n {
        let t = i as f64 / fps as f64;
        // index of the first busy span that ends at or after t
        let k = s.busy.partition_point(|b| b.1 < t);
        let still = s.busy.get(k).is_none_or(|b| b.0 > t);
        // the countdown ring steps five times a second
        let ring = s.caps.iter().any(|c| c.ask.is_some_and(|(a, d)| t > a + 0.5 && t < a + d - 0.5));
        if ring && i % (fps as u64).div_ceil(5) != 0 { out.last_mut().unwrap().1 += 1; last_gap = usize::MAX; continue }
        if still && last_gap == k { out.last_mut().unwrap().1 += 1 } else { out.push((t, 1)) }
        last_gap = if still { k } else { usize::MAX };
    }
    out
}

pub fn ffmpeg() -> String { std::env::var("WHYFRAME_FFMPEG").unwrap_or("ffmpeg".into()) }

/// `-fps_mode` arrived in ffmpeg 5.1; before that it was `-vsync`.
fn old_ffmpeg() -> bool {
    let out = Command::new(ffmpeg()).arg("-version").output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let v = out.split_whitespace().nth(2).unwrap_or("");
    let mut n = v.split(['.', '-']).map(|x| x.parse::<u32>());
    match (n.next(), n.next()) { (Some(Ok(a)), Some(Ok(b))) => (a, b) < (5, 1), _ => false }
}

/// An EBML element with an 8-byte size.
fn el(id: &[u8], body: &[u8]) -> Vec<u8> {
    let mut v = id.to_vec();
    v.extend(((1u64 << 56) | body.len() as u64).to_be_bytes());
    v.extend(body);
    v
}
fn num(id: &[u8], n: u64) -> Vec<u8> { el(id, &n.to_be_bytes()) }

/// Matroska header for one raw I420 track, timestamps in milliseconds.
fn mkv_head(w: u32, h: u32, fps: u64) -> Vec<u8> {
    let video = [num(&[0xB0], w as u64), num(&[0xBA], h as u64), el(&[0x2E, 0xB5, 0x24], b"I420")].concat();
    let track = [
        num(&[0xD7], 1), num(&[0x73, 0xC5], 1), num(&[0x83], 1), num(&[0x9C], 0), el(&[0x86], b"V_UNCOMPRESSED"),
        num(&[0x23, 0xE3, 0x83], 1_000_000_000 / fps), el(&[0xE0], &video),
    ].concat();
    let mut v = el(&[0x1A, 0x45, 0xDF, 0xA3], &[el(&[0x42, 0x82], b"matroska"), num(&[0x42, 0x87], 4), num(&[0x42, 0x85], 2)].concat());
    v.extend([0x18, 0x53, 0x80, 0x67, 0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]); // segment of unknown size
    v.extend(el(&[0x15, 0x49, 0xA9, 0x66], &num(&[0x2A, 0xD7, 0xB1], 1_000_000)));
    v.extend(el(&[0x16, 0x54, 0xAE, 0x6B], &el(&[0xAE], &track)));
    v
}
/// Header of a cluster that holds one frame; `len` bytes of picture follow it.
fn mkv_block(ms: u64, len: usize) -> Vec<u8> {
    let size = |n: u64| ((1u64 << 56) | n).to_be_bytes();
    let time = num(&[0xE7], ms);
    let mut v = vec![0x1F, 0x43, 0xB6, 0x75];
    v.extend(size((time.len() + 1 + 8 + 4 + len) as u64));
    v.extend(time);
    v.push(0xA3);
    v.extend(size(4 + len as u64));
    v.extend([0x81, 0, 0, 0x80]); // track 1, offset 0, keyframe
    v
}

/// Render to `out`. Returns (frames shown, frames actually drawn).
pub fn render(s: &Scene, out: &Path, audio: Option<&Path>, o: &Opts) -> Result<(u64, usize), String> {
    let h = o.height / 2 * 2;
    let w = (h * 16 / 9).div_ceil(2) * 2;
    let runs = runs(s, o.fps);
    let mut cmd = Command::new(ffmpeg());
    // Frames go over as raw video in Matroska, which carries a time for each one:
    // a still picture is sent twice a second instead of 30 times.
    cmd.args(["-y", "-loglevel", "error", "-f", "matroska", "-i", "-"]);
    if let Some(a) = audio { cmd.arg("-i").arg(a).args(["-c:a", "aac", "-b:a", "128k"]); }
    cmd.args(if old_ffmpeg() { ["-vsync", "vfr"] } else { ["-fps_mode", "vfr"] });
    cmd.args(["-c:v", "libx264", "-preset", "veryfast", "-crf", &o.crf.to_string(), "-pix_fmt", "yuv420p", "-g", &(o.fps * 4).to_string()]);
    cmd.args(["-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-color_range", "tv", "-movflags", "+faststart"]).arg(out);
    let mut ff = cmd.stdin(Stdio::piped()).spawn().map_err(|e| format!("cannot start ffmpeg ({e}). Install it (Windows: winget install ffmpeg) or set WHYFRAME_FFMPEG"))?;
    let mut pipe = ff.stdin.take().unwrap();
    let (tx, rx) = std::sync::mpsc::sync_channel::<(Vec<u8>, u32)>(48);
    // picture buffers go round: writer to painters and back
    let pool = std::sync::Arc::new(std::sync::Mutex::new(Vec::<Vec<u8>>::new()));
    let back = pool.clone();
    let (fps, step) = (o.fps as u64, (o.fps / 2).max(1));
    let writer = std::thread::spawn(move || {
        if pipe.write_all(&mkv_head(w, h, fps)).is_err() { return false }
        let mut at = 0u64;
        for (buf, n) in rx {
            // the last frame of a run is always sent, so motion starts from the right moment
            for k in (0..n).filter(|k| k % step == 0 || k + 1 == n) {
                let ms = (at + k as u64) * 1000 / fps;
                if pipe.write_all(&mkv_block(ms, buf.len())).is_err() || pipe.write_all(&buf).is_err() { return false }
            }
            at += n as u64;
            back.lock().unwrap().push(buf);
        }
        true
    });
    let chunk = rayon::current_num_threads() * 6;
    for part in runs.chunks(chunk) {
        let bufs: Vec<_> = part.par_iter().map_init(|| Pixmap::new(w, h).unwrap(), |pm, (t, n)| {
            draw::frame(s, *t, pm);
            let spare = pool.lock().unwrap().pop().unwrap_or_default();
            (yuv(pm, spare), *n)
        }).collect();
        for b in bufs { if tx.send(b).is_err() { break } }
    }
    drop(tx);
    let ok = writer.join().unwrap_or(false);
    let st = ff.wait().map_err(|e| e.to_string())?;
    if !ok || !st.success() { return Err("ffmpeg stopped with an error (see above)".into()) }
    Ok((runs.iter().map(|r| r.1 as u64).sum(), runs.len()))
}

/// Subtitles as SubRip text.
pub fn srt(s: &Scene) -> String {
    let f = |t: f64| { let m = (t * 1000.0).round() as u64; format!("{:02}:{:02}:{:02},{:03}", m / 3_600_000, m / 60_000 % 60, m / 1000 % 60, m % 1000) };
    s.caps.iter().enumerate().map(|(i, c)| format!("{}\n{} --> {}\n{}\n\n", i + 1, f(c.t0), f(c.t1), plain(&c.text))).collect()
}

/// Read a PCM16 wav: (samples, rate), mixed down to mono.
pub fn wav(p: &Path) -> Result<(Vec<i16>, u32), String> {
    let b = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let bad = || format!("{}: expected a 16-bit PCM wav", p.display());
    if b.len() < 44 || &b[..4] != b"RIFF" { return Err(bad()) }
    let (mut i, mut ch, mut rate, mut bits) = (12, 1usize, 0, 0);
    while i + 8 <= b.len() {
        let n = u32::from_le_bytes(b[i + 4..i + 8].try_into().unwrap()) as usize;
        let d = &b[i + 8..(i + 8 + n).min(b.len())];
        if &b[i..i + 4] == b"fmt " && d.len() >= 16 {
            ch = u16::from_le_bytes([d[2], d[3]]).max(1) as usize;
            rate = u32::from_le_bytes(d[4..8].try_into().unwrap());
            bits = u16::from_le_bytes([d[14], d[15]]);
        } else if &b[i..i + 4] == b"data" {
            if bits != 16 || rate == 0 { return Err(bad()) }
            return Ok((d.chunks_exact(2 * ch).map(|c| i16::from_le_bytes([c[0], c[1]])).collect(), rate));
        }
        i += 8 + n + n % 2;
    }
    Err(bad())
}

/// Lay the spoken captions on one track at their start times.
pub fn mix(s: &Scene, clips: &[(Vec<i16>, u32)], out: &Path) -> Result<(), String> {
    let rate = clips.first().map_or(24000, |c| c.1);
    if clips.iter().any(|c| c.1 != rate) { return Err("all voice clips must share one sample rate".into()) }
    let mut tr = vec![0i16; (s.end * rate as f64) as usize];
    for (c, cap) in clips.iter().zip(&s.caps) {
        let at = ((cap.t0 + 0.15) * rate as f64) as usize;
        for (i, v) in c.0.iter().enumerate() { if let Some(x) = tr.get_mut(at + i) { *x = x.saturating_add(*v) } }
    }
    let n = tr.len() as u32 * 2;
    let mut b = Vec::with_capacity(44 + n as usize);
    b.extend(b"RIFF");
    b.extend((36 + n).to_le_bytes());
    b.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    b.extend(rate.to_le_bytes());
    b.extend((rate * 2).to_le_bytes());
    b.extend(b"\x02\0\x10\0data");
    b.extend(n.to_le_bytes());
    for v in tr { b.extend(v.to_le_bytes()) }
    std::fs::write(out, b).map_err(|e| e.to_string())
}

/// One picture per caption, tiled: the whole video at a glance.
pub fn sheet(s: &Scene, out: &Path, from: usize, to: usize, cols: u32) -> Result<usize, String> {
    let caps: Vec<_> = s.caps.iter().enumerate().filter(|(i, _)| i + 1 >= from && i < &to).collect();
    if caps.is_empty() { return Err("no captions in that range".into()) }
    let h = 360u32;
    let tiles: Vec<Pixmap> = caps.par_iter().map(|(_, c)| {
        let mut pm = Pixmap::new(h * 16 / 9, h).unwrap();
        // just before the caption leaves, when the most is on screen
        let t = c.ask.map_or(c.t1 - 0.3, |a| a.0 + a.1 * 0.3);
        draw::frame(s, t, &mut pm);
        pm
    }).collect();
    let cols = cols.min(tiles.len() as u32);
    let (tw, g) = (h * 16 / 9, 6);
    let mut pm = Pixmap::new(cols * (tw + g) - g, (tiles.len() as u32).div_ceil(cols) * (h + g) - g).ok_or("sheet too large")?;
    pm.fill(tiny_skia::Color::from_rgba8(110, 110, 120, 255));
    for (i, t) in tiles.iter().enumerate() {
        let (x, y) = ((i as u32 % cols) * (tw + g), (i as u32 / cols) * (h + g));
        pm.draw_pixmap(x as i32, y as i32, t.as_ref(), &Default::default(), Default::default(), None);
    }
    pm.save_png(out).map_err(|e| e.to_string())?;
    Ok(tiles.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn still_frames_are_drawn_once() {
        let sc = crate::script::parse("> One caption to read.\n  tex e $x$").unwrap();
        let s = crate::scene::build(&sc, None).unwrap();
        let r = runs(&s, 30);
        let total: u32 = r.iter().map(|r| r.1).sum();
        assert_eq!(total as u64, (s.end * 30.0).ceil() as u64);
        assert!(r.len() < total as usize);
        // any frame inside a run looks exactly like its first frame
        let (mut a, mut b) = (Pixmap::new(320, 180).unwrap(), Pixmap::new(320, 180).unwrap());
        for (t, n) in r.iter().filter(|r| r.1 > 1) {
            draw::frame(&s, *t, &mut a);
            draw::frame(&s, t + (*n - 1) as f64 / 30.0, &mut b);
            assert!(a.data() == b.data(), "frames differ at {t}");
        }
    }
    #[test]
    fn colours_survive_conversion() {
        let mut pm = Pixmap::new(2, 2).unwrap();
        pm.fill(tiny_skia::Color::WHITE);
        assert_eq!(yuv(&pm, vec![]), [235, 235, 235, 235, 128, 128]);
        pm.fill(tiny_skia::Color::BLACK);
        assert_eq!(yuv(&pm, vec![]), [16, 16, 16, 16, 128, 128]);
    }
}
