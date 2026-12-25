//! Real stock shots in a headless frame (#1041): the `firing` bench scene (a ship firing at a cube,
//! side on) on the mounted install's own content, under the Stock render profile, as frames at a few
//! ticks under the bench clock.
//!
//! What a frame can show that the unit tests cannot: the texture rectangle, the axes and the frame
//! order of a real shot sprite. The cheap checks, none of which needs stock numbers in the repository:
//! - the shots add light: some frame has pixels brighter than the scene without them (the per-pixel
//!   minimum over all frames, the scene being still);
//! - the beam is a band along the line of fire, about as wide as the weapon's `Radius` says, lit all
//!   along it (neither half dark) and across it (symmetric about its axis);
//! - a sprite shot's lit area is compact, about as big as `2 x Radius`, and moves towards the target;
//! - frames repeat run to run (the bench clock).
//!
//! Needs a real GPU and an install, so it is opt-in: it prints `SKIP` and passes unless
//! `STA64_GPU_TESTS=1` and `STA64_TEST_INSTALL` (and optionally `STA64_TEST_MOD`) are set; `sta64`
//! exits 77 without a hardware adapter and the test skips. Frames stay in a temporary directory
//! (kept with `STA64_KEEP_FRAMES=1`, printed), never in the repository.

use std::path::{Path, PathBuf};
use std::process::Command;

const TICKS: [u32; 16] = [2, 8, 14, 20, 26, 32, 38, 44, 50, 56, 62, 68, 74, 80, 90, 100];
const W: usize = 640;
const H: usize = 360;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sta64-stock-shots-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Grey-scale-free RGB frames at [`TICKS`], or `None` to skip.
fn frames(name: &str, install: &str, active_mod: Option<&str>, profile: &str) -> Option<(PathBuf, Vec<Vec<[u8; 3]>>)> {
    let out = tmp(name);
    let ticks = TICKS.map(|t| t.to_string()).join(",");
    let mut c = Command::new(env!("CARGO_BIN_EXE_sta64"));
    c.args(["--headless", "--clock", "bench", "--install-content", "--frames", &ticks, "--frame-size", &format!("{W}x{H}"), "--frame-dir"])
        .arg(&out)
        .arg("--scene")
        .arg(root().join("bench/scenes/firing.ini"))
        .arg("--install-root")
        .arg(install)
        .env("STA64_RENDER_PROFILE", profile);
    if let Some(m) = active_mod {
        c.args(["--mod", m]);
    }
    let run = c.output().unwrap();
    match run.status.code() {
        Some(0) => {}
        Some(77) => {
            eprintln!("SKIP: no GPU adapter for headless frames");
            return None;
        }
        c => panic!("headless frame run failed ({c:?}): {}{}", String::from_utf8_lossy(&run.stdout), String::from_utf8_lossy(&run.stderr)),
    }
    let log = format!("{}{}", String::from_utf8_lossy(&run.stdout), String::from_utf8_lossy(&run.stderr));
    assert!(!log.contains("ERROR"), "shader or pipeline error:\n{log}");
    let frames = TICKS
        .iter()
        .map(|t| {
            let png = std::fs::read(out.join(format!("tick-{t:06}.png"))).expect("a frame");
            rgb(&png)
        })
        .collect();
    Some((out, frames))
}

fn rgb(png: &[u8]) -> Vec<[u8; 3]> {
    let mut r = png::Decoder::new(std::io::Cursor::new(png)).read_info().unwrap();
    let mut buf = vec![0; r.output_buffer_size().unwrap()];
    let info = r.next_frame(&mut buf).unwrap();
    assert_eq!((info.width as usize, info.height as usize), (W, H));
    let n = info.color_type.samples();
    buf.chunks_exact(n).map(|p| [p[0], p[1], p[2]]).collect()
}

/// What a frame shows beyond the still scene: per pixel, its sum of channels minus the lowest the pixel
/// has over all frames (shots come and go, the scene stands).
fn excess(frames: &[Vec<[u8; 3]>]) -> Vec<Vec<i32>> {
    let sum = |p: &[u8; 3]| i32::from(p[0]) + i32::from(p[1]) + i32::from(p[2]);
    let base: Vec<i32> = (0..W * H).map(|i| frames.iter().map(|f| sum(&f[i])).min().unwrap()).collect();
    frames.iter().map(|f| (0..W * H).map(|i| sum(&f[i]) - base[i]).collect()).collect()
}

/// One straight axis for the whole sequence. The hardpoint and the target need
/// not have the same height. Two narrow bands inside the original test span
/// estimate the slope without following individual pixels or a moving sprite.
fn beam_rise(frames: &[Vec<i32>]) -> i32 {
    let band = |frame: &[i32], x: usize| {
        (H / 2 - 24..=H / 2 + 24)
            .map(|y| {
                let mut pixels = [0; 17];
                pixels.copy_from_slice(&frame[y * W + x - 8..=y * W + x + 8]);
                pixels.sort_unstable();
                (pixels[8], y as i32)
            })
            .max()
            .unwrap()
    };
    let (light, rise) = frames.iter().map(|frame| {
        let (a, left) = band(frame, 250);
        let (b, right) = band(frame, 340);
        (a.min(b), right - left)
    }).max_by_key(|&(light, _)| light).unwrap();
    assert!(light > 0 && rise.abs() <= 10, "no consistent shallow firing axis");
    rise
}

/// Express the light samples as offsets from the fitted line. Each value
/// comes from exactly one pixel. No averaging across rows or filling gaps.
fn along_axis(frame: &[i32], rise: i32) -> Vec<i32> {
    let mut result = vec![0; W * H];
    for x in 0..W {
        let shift = ((x as i32 - 250) * rise + 45).div_euclid(90);
        for y in 0..H {
            let source = y as i32 + shift;
            if (0..H as i32).contains(&source) {
                result[y * W + x] = frame[source as usize * W + x];
            }
        }
    }
    result
}

#[test]
fn one_axis_preserves_gaps_and_does_not_follow_a_bright_sprite() {
    for rise in [-5, 0, 5] {
        let mut frame = vec![0; W * H];
        for x in 215..350 {
            let y = H as i32 / 2 + ((x as i32 - 250) as f32 * rise as f32 / 90.0).round() as i32;
            if x != 288 {
                frame[y as usize * W + x] = 236;
            }
        }
        let mut sprite = vec![0; W * H];
        sprite[(H / 2 + 8) * W + 250] = 600;
        let frames = [frame, sprite];
        let measured = beam_rise(&frames);
        assert_eq!(measured, rise);
        let samples = along_axis(&frames[0], measured);
        let centre = &samples[H / 2 * W..][215..350];
        assert!(centre.iter().filter(|&&v| v == 236).count() >= 125);
        assert_eq!(centre[288 - 215], 0);
        assert_eq!(samples.iter().sum::<i32>(), 134 * 236);
    }
}

/// The columns between the shooter and the target's shield, where only shots are lit. A shield hit starts right
/// of them and is brighter than any shot.
const FLIGHT: std::ops::Range<usize> = 215..355;
/// How far above and below the line of fire a sprite shot is looked for: it flies to the hit location the shot
/// rolled, not along the beam.
const FLIGHT_ROWS: usize = 40;
/// A pixel's excess (sum of channels) from which it counts as lit.
const LIT: i32 = 40;

/// A lit area: its pixel count and the first and last column and row.
#[derive(Clone, Copy, Debug)]
struct Blob {
    px: usize,
    x: (usize, usize),
    y: (usize, usize),
}

impl Blob {
    fn width(&self) -> usize {
        self.x.1 - self.x.0 + 1
    }

    fn height(&self) -> usize {
        self.y.1 - self.y.0 + 1
    }
}

/// The connected lit areas between the ship and the shield, clear of the beam at row `y0`. One that reaches the
/// edge of the searched area is cut off there, so its size says nothing and it is left out; so is a speck.
fn blobs(frame: &[i32], y0: usize) -> Vec<Blob> {
    let (top, bottom) = (y0.saturating_sub(FLIGHT_ROWS), (y0 + FLIGHT_ROWS).min(H - 1));
    let lit = |x: usize, y: usize| y.abs_diff(y0) >= 3 && frame[y * W + x] > LIT;
    let mut seen = vec![false; W * H];
    let mut found = Vec::new();
    for start in (top..=bottom).flat_map(|y| FLIGHT.map(move |x| (x, y))) {
        if seen[start.1 * W + start.0] || !lit(start.0, start.1) {
            continue;
        }
        seen[start.1 * W + start.0] = true;
        let mut blob = Blob { px: 0, x: (start.0, start.0), y: (start.1, start.1) };
        let mut open = vec![start];
        while let Some((x, y)) = open.pop() {
            blob.px += 1;
            blob.x = (blob.x.0.min(x), blob.x.1.max(x));
            blob.y = (blob.y.0.min(y), blob.y.1.max(y));
            for (nx, ny) in (y - 1..=y + 1).flat_map(|ny| (x - 1..=x + 1).map(move |nx| (nx, ny))) {
                if FLIGHT.contains(&nx) && (top..=bottom).contains(&ny) && !seen[ny * W + nx] && lit(nx, ny) {
                    seen[ny * W + nx] = true;
                    open.push((nx, ny));
                }
            }
        }
        let cut = blob.x.0 == FLIGHT.start || blob.x.1 == FLIGHT.end - 1 || blob.y.0 == top || blob.y.1 == bottom;
        if !cut && blob.px >= 8 {
            found.push(blob);
        }
    }
    found
}

/// The sprite shot over the whole sequence (`frames` at [`TICKS`], straightened): in the frames that show one it is
/// about `expect` pixels across, and from one of them to the next it moves towards the target, to the right, by at
/// least half its width. Says what is wrong otherwise. Most frames show none, as the shot has not left the ship or has arrived.
fn check_sprite_shot(frames: &[Vec<i32>], y0: usize, expect: f32) -> Result<(), String> {
    let found: Vec<Option<Blob>> = frames.iter().map(|f| blobs(f, y0).into_iter().max_by_key(|b| b.px)).collect();
    let fits = |size: usize| (0.25 * expect..=1.8 * expect).contains(&(size as f32));
    for (blob, tick) in found.iter().zip(TICKS) {
        let Some(blob) = blob else { continue };
        eprintln!("tick {tick}: sprite {blob:?}; 2 x Radius = {expect:.1} px");
        if !fits(blob.width()) || !fits(blob.height()) {
            return Err(format!("tick {tick}: the sprite is {} x {} px, 2 x Radius is {expect:.1}", blob.width(), blob.height()));
        }
    }
    if found.iter().all(Option::is_none) {
        return Err("no whole shot sprite is lit between the ship and the target".into());
    }
    let pairs: Vec<(Blob, Blob)> = found.windows(2).filter_map(|w| Some((w[0]?, w[1]?))).collect();
    if pairs.is_empty() || pairs.iter().any(|(a, b)| b.x.0 < a.x.0 + a.width() / 2) {
        let places: Vec<_> = TICKS.iter().zip(&found).filter_map(|(tick, b)| b.map(|b| (tick, b.x))).collect();
        return Err(format!("the sprite does not move towards the target (tick, columns): {places:?}"));
    }
    Ok(())
}

#[test]
fn a_sprite_shot_is_found_off_the_beam_and_must_have_its_size_and_move_to_the_target() {
    const Y0: usize = H / 2;
    let dark = || vec![0; W * H];
    let square = |frame: &mut [i32], x: usize, y: usize, size: usize| {
        for row in y..y + size {
            frame[row * W + x..][..size].fill(200);
        }
    };
    // A beam and a shield hit in every frame, and a sprite of `size` at the given places of three frames.
    let scene = |size: usize, places: [Option<(usize, usize)>; 3]| -> Vec<Vec<i32>> {
        let mut frames = vec![dark(); TICKS.len()];
        for (i, place) in places.into_iter().enumerate() {
            let frame = &mut frames[8 + i];
            frame[Y0 * W + 215..][..150].fill(300);
            for y in Y0 - 30..Y0 + 30 {
                frame[y * W + FLIGHT.end + 5..][..20].fill(255);
            }
            if let Some((x, y)) = place {
                square(frame, x, y, size);
            }
        }
        frames
    };
    let check = |size, places| check_sprite_shot(&scene(size, places), Y0, 10.0);
    // Below the beam and drifting away from it; one frame of three is enough to be without a sprite.
    assert_eq!(check(8, [Some((280, Y0 + 12)), Some((316, Y0 + 20)), None]), Ok(()));
    assert_eq!(check(8, [None, Some((280, Y0 - 20)), Some((316, Y0 - 28))]), Ok(()));
    // Not drawn at all: neither the beam nor the edge of the shield hit is taken for it.
    assert!(check(8, [None; 3]).unwrap_err().contains("no whole shot sprite"));
    // Too large, or a speck.
    assert!(check(24, [Some((250, Y0 + 5)), Some((290, Y0 + 10)), None]).unwrap_err().contains("24 x 24 px"));
    assert!(check(2, [Some((280, Y0 + 12)), Some((316, Y0 + 20)), None]).is_err());
    // Standing still, flying back, stopping on the way, or seen only once.
    for places in [[Some((280, Y0 + 12)), Some((280, Y0 + 12)), None], [Some((316, Y0 + 20)), Some((280, Y0 + 12)), None], [Some((280, Y0 + 12)), Some((316, Y0 + 20)), Some((316, Y0 + 20))], [Some((280, Y0 + 12)), None, None]] {
        assert!(check(8, places).unwrap_err().contains("does not move"));
    }
}

/// The weapons of the scene's shooter and their `Radius`: `(class, radius)` of every hardpoint's shot
/// that has a stock drawing.
fn shooter_shots(install: &str, active_mod: Option<&str>) -> Vec<(String, f32)> {
    let vfs = sta_vfs::Vfs::mount_install(Path::new(install), active_mod).unwrap();
    let (index, _) = sta_content::OdfIndex::build(&vfs);
    let (db, _) = sta_content::ContentDb::load(&vfs, &index).unwrap();
    let unit = db.units().find(|u| u.odf.eq_ignore_ascii_case("fgalaxy")).expect("the scene's shooter is in the install");
    unit.hardpoints
        .iter()
        .filter_map(|h| db.weapon(h.weapon.key))
        .filter(|w| matches!(w.class.0.as_str(), "phaser" | "photontorpedo"))
        .filter_map(|w| Some((w.class.0.clone(), w.look.radius?)))
        .collect()
}

#[test]
fn real_stock_shots_are_lit_bands_and_sprites_of_the_data_size() {
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1 to run the GPU frame tests");
        return;
    }
    let Ok(install) = std::env::var("STA64_TEST_INSTALL") else {
        eprintln!("SKIP: STA64_TEST_INSTALL names no install");
        return;
    };
    let active_mod = std::env::var("STA64_TEST_MOD").ok().filter(|m| !m.is_empty());
    let Some((dir, stock)) = frames("stock", &install, active_mod.as_deref(), "stock") else { return };
    let again = frames("again", &install, active_mod.as_deref(), "stock").unwrap().1;
    assert!(stock == again, "frames differ between runs under the bench clock");

    let raw = excess(&stock);
    let rise = beam_rise(&raw);
    let ex: Vec<_> = raw.iter().map(|frame| along_axis(frame, rise)).collect();
    let shots = shooter_shots(&install, active_mod.as_deref());
    let radius = |class: &str| shots.iter().find(|s| s.0 == class).map(|s| s.1);
    // Pixels a world unit covers at the scene camera's distance (the bench camera's default 45 degree view, the
    // orbit's distance 700 from the middle of the line of fire).
    let scale = H as f32 / (2.0 * 700.0 * (22.5f32).to_radians().tan());

    // The line of fire: the one row the beam lies along, from the median over the columns between the ship and
    // the target's shield (a shot sprite crossing a few of them does not move a median).
    let cols = 215..350;
    let row_profile = |e: &[i32]| -> Vec<i32> {
        (0..H)
            .map(|y| {
                let mut v: Vec<i32> = cols.clone().map(|x| e[y * W + x]).collect();
                v.sort_unstable();
                v[v.len() / 2]
            })
            .collect()
    };
    let beam_frame = ex
        .iter()
        .enumerate()
        .map(|(f, e)| (f, row_profile(e)))
        .max_by_key(|(_, p)| p.iter().copied().max().unwrap())
        .unwrap();
    let (f, profile) = beam_frame;
    let peak = *profile.iter().max().unwrap();
    let y0 = profile.iter().position(|v| *v == peak).unwrap();
    eprintln!("beam frame: tick {}, line of fire at row {y0}, peak excess {peak}", TICKS[f]);
    assert!((14..H - 14).contains(&y0), "beam outside the measurement area");
    assert!(peak > 150, "no beam is drawn along the line of fire (peak excess {peak})");

    // 1. Its width about the weapon's `Radius`: the rows around the line lit above a fifth of the peak.
    if let Some(r) = radius("phaser") {
        // The core is a pixel or two; the faint edges of the texture count at a twentieth of it.
        let lit = |y: usize| profile[y] * 20 >= peak;
        let (mut up, mut down) = (0, 0);
        while up < y0 && lit(y0 - up - 1) {
            up += 1;
        }
        while y0 + down + 1 < H && lit(y0 + down + 1) {
            down += 1;
        }
        let width = (up + down + 1) as f32;
        let expect = r * scale;
        eprintln!("beam width {width} px ({up} above, {down} below), Radius {r} x {scale:.2} px/unit = {expect:.1} px");
        assert!(width >= (0.4 * expect).max(1.0) && width <= 3.0 * expect + 1.0, "the ribbon is {width} px wide, the data's Radius says about {expect:.1}");
        // Both sides of the line are lit, not one half of the texture.
        let side = |range: std::ops::Range<usize>| range.map(|y| profile[y]).sum::<i32>();
        let (above, below) = (side(y0 - 3..y0), side(y0 + 1..y0 + 4));
        eprintln!("light above the line {above}, below {below}");
        assert!(above * 6 >= below && below * 6 >= above, "the ribbon is dark on one side ({above} against {below})");
    }

    // 2. Lit all along: between its first and last lit column no gap (neither half dark). Only up to the shield: a hit
    // there is lit at the same rows and would count as beam.
    let e = &ex[f];
    let lit_cols: Vec<usize> = (200..FLIGHT.end)
        .filter(|x| (y0 - 1..=y0 + 1).map(|y| e[y * W + x]).sum::<i32>() > 3 * LIT)
        .collect();
    let (first, last) = (*lit_cols.first().expect("lit columns"), *lit_cols.last().unwrap());
    let span = last - first + 1;
    eprintln!("lit columns {first}..={last}: {} of {span}", lit_cols.len());
    assert!(span > 100, "the beam is only {span} px long");
    assert!(lit_cols.len() * 4 >= span * 3, "the ribbon has dark stretches: {} of {span} columns lit", lit_cols.len());

    // 3. A sprite shot (the torpedo): a compact lit blob about 2 x Radius across, on its way to the target.
    if let Some(r) = radius("photontorpedo")
        && let Err(wrong) = check_sprite_shot(&ex, y0, 2.0 * r * scale)
    {
        panic!("{wrong}");
    }
    if std::env::var("STA64_KEEP_FRAMES").as_deref() != Ok("1") {
        let _ = std::fs::remove_dir_all(&dir);
    }
}
