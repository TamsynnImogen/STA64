//! Finding and opening the movie a name refers to (MED-03).
//!
//! A name is what the game's data gives: `Intro.bik` (`RTS_CFG.h`
//! `cfgINTRO_MOVIE_NAME`), a mission's `a2_fed01_meet_the_borg.bik`, an
//! Armada I `addon\single01.bik`. The original executables look in
//! `animations\` (`animations\%s` in `Armada2.exe`), and the movie set can
//! be replaced file by file through the mounted layers. Following A2FOVideo,
//! same-stem MP4, WebM and MKV replacements are tried before a Bink file. A `.wav` beside a movie
//! without sound is its soundtrack. A candidate that does not open
//! (`Unsupported`, corrupt) is skipped for the next one, so an AV1 `Intro.mp4`
//! falls back to `Intro.bik`.

use std::sync::Arc;

use sta_media::Movie;
use sta_vfs::Vfs;

/// Directories searched, in order, for a name without one of its own.
const DIRS: [&str; 3] = ["animations/", "", "movie/"];

/// An opened movie, with the audio of a same-stem `.wav` when it has no sound of its own.
pub struct Opened {
    pub movie: Movie,
    /// The VFS path it came from, for logs.
    pub path: String,
    pub sidecar: Option<(u32, Arc<[[f32; 2]]>)>,
}

/// The VFS paths to try for `name`, best first.
pub fn candidates(name: &str) -> Vec<String> {
    let norm = sta_vfs::normalize(name);
    let (dir, file) = match norm.rsplit_once('/') {
        Some((d, f)) => (Some(format!("{d}/")), f.to_owned()),
        None => (None, norm.clone()),
    };
    let (stem, ext) = match file.rsplit_once('.') {
        Some((s, e)) => (s.to_owned(), Some(e.to_owned())),
        None => (file.clone(), None),
    };
    let named = if ext.is_some() { file.clone() } else { format!("{stem}.bik") };
    let dirs: Vec<String> = match dir {
        Some(d) => vec![d],
        None => DIRS.iter().map(|d| (*d).to_owned()).collect(),
    };
    let mut files = Vec::new();
    match ext.as_deref() {
        None | Some("bik") => {
            files.extend(["mp4", "webm", "mkv"].map(|suffix| format!("{stem}.{suffix}")));
            files.push(named);
        }
        Some("webm" | "mkv") => files.push(named),
        _ => {
            files.push(format!("{stem}.mp4"));
            if files[0] != named {
                files.push(named);
            }
            files.push(format!("{stem}.bik"));
        }
    }
    let mut out = Vec::new();
    for directory in dirs {
        out.extend(files.iter().map(|file| format!("{directory}{file}")));
    }
    out
}

/// Open the best candidate for `name`. `Err` is a one-line reason for the log.
pub fn open(vfs: &Vfs, name: &str) -> Result<Opened, String> {
    let mut failures = Vec::new();
    for path in candidates(name) {
        if vfs.resolve(&path).is_none() {
            continue;
        }
        let bytes = match vfs.read(&path) {
            Some(Ok(b)) => b,
            Some(Err(e)) => {
                failures.push(format!("{path}: {e}"));
                continue;
            }
            None => continue,
        };
        match Movie::open_bytes(bytes) {
            Ok(movie) => {
                let sidecar = if movie.info().audio.is_empty() { sidecar(vfs, &path) } else { None };
                return Ok(Opened { movie, path, sidecar });
            }
            Err(e) => failures.push(format!("{path}: {e}")),
        }
    }
    if failures.is_empty() { Err(format!("{name}: no such movie")) } else { Err(failures.join("; ")) }
}

fn sidecar(vfs: &Vfs, movie_path: &str) -> Option<(u32, Arc<[[f32; 2]]>)> {
    let wav = format!("{}.wav", movie_path.rsplit_once('.').map_or(movie_path, |(s, _)| s));
    let bytes = vfs.read(&wav)?.ok()?;
    let a = sta_assets::audio::decode(&bytes).ok()?;
    Some((a.sample_rate, a.frames))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mounted_replacements_skip_unreadable_containers_and_decode_the_selected_layer() {
        use std::fs;
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("sta64_movie_layers_{}_{stamp}", std::process::id()));
        let base = root.join("Data/animations");
        let child = root.join("Data/Mods/Example");
        fs::create_dir_all(&base).unwrap();
        fs::create_dir_all(child.join("animations")).unwrap();
        fs::write(child.join("info.ini"), "[mod]\nName=Example\n").unwrap();
        fs::write(base.join("scene.mp4"), b"bad MP4").unwrap();
        fs::write(base.join("scene.webm"), b"bad WebM").unwrap();
        let clip = include_bytes!("../../../sta_media/tests/fixtures/vp9_opus.webm");
        fs::write(child.join("animations/scene.webm"), clip).unwrap();
        let vfs = Vfs::mount_install(&root, Some("Example")).unwrap();
        let mut chosen = open(&vfs, "scene.bik").unwrap();
        assert_eq!(chosen.path, "animations/scene.webm");
        assert_eq!(chosen.movie.next_video_frame().unwrap().unwrap().width(), 32);
        drop(vfs);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn same_stem_mp4_comes_first_and_dirs_follow_the_game() {
        let c = candidates("Intro.bik");
        assert_eq!(&c[..5], ["animations/intro.mp4", "animations/intro.webm", "animations/intro.mkv", "animations/intro.bik", "intro.mp4"]);
        assert!(c.contains(&"movie/intro.bik".to_owned()));
        let c = candidates("addon\\Single01.bik");
        assert_eq!(c, ["addon/single01.mp4", "addon/single01.webm", "addon/single01.mkv", "addon/single01.bik"]);
        assert_eq!(candidates("STIntro")[3], "animations/stintro.bik");
        assert_eq!(candidates("addon/intro.mkv"), ["addon/intro.mkv"]);
        assert_eq!(candidates("addon/intro.webm"), ["addon/intro.webm"]);
    }
}
