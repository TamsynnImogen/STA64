#![cfg(feature = "matroska")]

use sta_media::{Container, MediaEvent, Movie};
use std::time::Duration;

const OPUS: &[u8] = include_bytes!("fixtures/vp9_opus.webm");
const VORBIS: &[u8] = include_bytes!("fixtures/vp9_vorbis.webm");
const MKV: &[u8] = include_bytes!("fixtures/vp9_opus.mkv");

#[test]
fn plays_replacement_movies_and_seeks_after_end() {
    for (bytes, rate, expected_frames) in [
        (OPUS, 48_000, 16_800),
        (MKV, 48_000, 16_800),
        (VORBIS, 22_050, 7_718),
    ] {
        let mut movie = Movie::open_bytes(bytes.to_vec()).unwrap();
        assert_eq!(movie.info().container, Container::Matroska);
        assert_eq!(movie.info().audio[0].sample_rate, rate);
        let mut pictures = Vec::new();
        let mut sound = Vec::new();
        let mut last_audio = None;
        while let Some(event) = movie.next_event().unwrap() {
            match event {
                MediaEvent::Video(frame) => {
                    assert_eq!((frame.width(), frame.height()), (32, 32));
                    let rgba = frame.to_rgba();
                    assert!(rgba[2] > 235 && rgba[0] < 18 && rgba[1] < 18);
                    pictures.push(frame.pts);
                }
                MediaEvent::Audio(chunk) => {
                    if let Some(end) = last_audio {
                        assert_eq!(chunk.first_frame, end);
                    }
                    last_audio = Some(chunk.first_frame + chunk.frames() as u64);
                    sound.extend(chunk.samples);
                }
            }
        }
        assert_eq!(pictures.len(), 9);
        assert!(
            pictures
                .windows(2)
                .all(|p| p[1] - p[0] == Duration::from_millis(40))
        );
        assert!(
            sound.len().abs_diff(expected_frames) <= 1,
            "rate {rate}, got {}",
            sound.len()
        );
        assert!(sound.iter().any(|s| s.abs() > 0.01));
        let at = movie.seek(Duration::from_millis(100)).unwrap();
        assert_eq!(at, pictures[2]);
        let mut resumed_video = None;
        let mut resumed_audio = None;
        while resumed_video.is_none() || resumed_audio.is_none() {
            match movie.next_event().unwrap().expect("both tracks resume") {
                MediaEvent::Video(v) => {
                    resumed_video.get_or_insert(v.pts);
                }
                MediaEvent::Audio(a) => {
                    resumed_audio.get_or_insert(a);
                }
            }
        }
        assert_eq!(resumed_video.unwrap(), at);
        let chunk = resumed_audio.unwrap();
        assert!(at.abs_diff(chunk.pts) <= Duration::from_secs_f64(1.0 / f64::from(rate)));
        let first = last_audio.unwrap() as usize - sound.len();
        let offset = chunk.first_frame as usize - first;
        assert_eq!(chunk.samples, sound[offset..offset + chunk.frames()]);
    }
}

#[test]
fn laced_opus_trims_the_block_once() {
    let bytes = include_bytes!("fixtures/laced_opus.webm");
    let mut movie = Movie::open_bytes(bytes.to_vec()).unwrap();
    let mut frames = 0;
    while let Some(MediaEvent::Audio(chunk)) = movie.next_event().unwrap() {
        frames += chunk.frames();
    }
    // Three 20 ms packets at 48 kHz minus 10 ms DiscardPadding on the group.
    assert_eq!(frames, 3 * 960 - 480);
}
