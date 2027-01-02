//! Streaming VP9 and Opus/Vorbis movies from a mounted WebM or Matroska file.
use super::decode::{SharedReader, corrupt, to_interleaved_f32};
use super::*;
use av::{Decoder, Demuxer, Frame, MediaType, PixelFormat, RuntimeContext, SampleFormat};
use oxideav_core as av;
use oxideav_mkv::demux::MkvDemuxer;

pub(crate) struct Source {
    input: SharedReader,
    demux: MkvDemuxer,
    info: StreamInfo,
    video: Option<(u32, oxideav_vp9::Vp9Decoder)>,
    audio: Option<Audio>,
    pending: VecDeque<MediaEvent>,
    frame: u64,
    eof: bool,
    video_floor: Option<Duration>,
    audio_floor: u64,
}

struct Audio {
    stream: av::StreamInfo,
    decoder: Box<dyn Decoder>,
    first: Option<u64>,
    // DiscardPadding is per BlockGroup; a laced group may yield multiple packets.
    group: Option<(u64, i64, Vec<f32>)>,
}

fn timestamp(ticks: i64, base: av::TimeBase) -> Duration {
    if ticks <= 0 || base.num() <= 0 || base.den() <= 0 {
        return Duration::ZERO;
    }
    Duration::from_secs_f64(base.seconds_of(ticks).min(u32::MAX as f64))
}

fn unsupported(message: &str) -> MediaError {
    MediaError::Unsupported(message.to_owned())
}

impl Source {
    pub(crate) fn open(reader: Box<dyn ReadSeek>) -> Result<Self> {
        let mut movie = Self::from_input(SharedReader::new(reader))?;
        let first = movie
            .next_event()?
            .ok_or_else(|| MediaError::Corrupt("empty Matroska movie".into()))?;
        movie.pending.push_front(first);
        Ok(movie)
    }

    fn from_input(input: SharedReader) -> Result<Self> {
        let mut ctx = RuntimeContext::new();
        oxideav_vp9::register(&mut ctx);
        oxideav_opus::register(&mut ctx);
        oxideav_vorbis::register(&mut ctx);
        let demux = oxideav_mkv::demux::open_typed(Box::new(input.rewinded()), &ctx.codecs)
            .map_err(corrupt)?;
        let mut info = StreamInfo {
            container: Container::Matroska,
            video: None,
            audio: Vec::new(),
            duration: demux
                .duration_micros()
                .and_then(|us| u64::try_from(us).ok())
                .map(Duration::from_micros),
        };
        let mut video = None;
        let mut audio = None;
        for stream in demux.streams() {
            let p = &stream.params;
            let codec = p.codec_id.to_string();
            match p.media_type {
                MediaType::Video if video.is_none() => {
                    if codec != "vp9" {
                        return Err(unsupported("Matroska video must be VP9"));
                    }
                    let ns = demux
                        .track_timing(stream.index)
                        .and_then(|t| t.default_duration())
                        .unwrap_or(0);
                    let frame_rate = p
                        .frame_rate
                        .and_then(|r| {
                            Some(Rational::new(
                                r.num.try_into().ok()?,
                                r.den.try_into().ok()?,
                            ))
                        })
                        .unwrap_or(Rational::new(1_000_000_000, ns.try_into().unwrap_or(0)));
                    info.video = Some(VideoInfo {
                        width: p.width.unwrap_or(0),
                        height: p.height.unwrap_or(0),
                        frame_rate,
                        frame_count: None,
                        codec,
                        has_alpha: false,
                    });
                    video = Some((stream.index, oxideav_vp9::Vp9Decoder::new()));
                }
                MediaType::Audio if audio.is_none() => {
                    if codec != "opus" && codec != "vorbis" {
                        return Err(unsupported("Matroska audio must be Opus or Vorbis"));
                    }
                    let mut stream = stream.clone();
                    if codec == "opus" {
                        stream.params.sample_rate = Some(48_000);
                    }
                    let rate = stream.params.sample_rate.unwrap_or(0);
                    let channels = stream.params.resolved_channels().unwrap_or(0);
                    if rate == 0 || !(1..=2).contains(&channels) {
                        return Err(unsupported("invalid Matroska audio layout"));
                    }
                    let decoder = ctx.codecs.first_decoder(&stream.params).map_err(corrupt)?;
                    info.audio.push(AudioInfo {
                        sample_rate: rate,
                        channels,
                        codec,
                        total_frames: None,
                    });
                    audio = Some(Audio {
                        stream,
                        decoder,
                        first: None,
                        group: None,
                    });
                }
                _ => {}
            }
        }
        if audio.is_none() && video.is_none() {
            return Err(unsupported("Matroska has no playable tracks"));
        }
        Ok(Self {
            input,
            demux,
            info,
            video,
            audio,
            pending: VecDeque::new(),
            frame: 0,
            eof: false,
            video_floor: None,
            audio_floor: 0,
        })
    }

    fn emit_audio(&mut self) -> Result<()> {
        let Some(audio) = self.audio.as_mut() else {
            return Ok(());
        };
        let Some((_, padding, mut samples)) = audio.group.take() else {
            return Ok(());
        };
        let info = &self.info.audio[0];
        let channels = usize::from(info.channels);
        let rate = u64::from(info.sample_rate);
        let trim =
            (u128::from(padding.unsigned_abs()) * u128::from(rate) + 500_000_000) / 1_000_000_000;
        let frames = samples.len() / channels;
        if trim > frames as u128 {
            return Err(MediaError::Corrupt("invalid Matroska block padding".into()));
        }
        let trim = trim as usize * channels;
        if padding < 0 {
            samples.drain(..trim);
        } else {
            samples.truncate(samples.len() - trim);
        }
        let first = audio.first.unwrap_or(0);
        let frames = (samples.len() / channels) as u64;
        audio.first = Some(first + frames);
        let skip = self.audio_floor.saturating_sub(first).min(frames);
        if skip < frames {
            samples.drain(..skip as usize * channels);
            let first_frame = first + skip;
            self.pending.push_back(MediaEvent::Audio(AudioChunk {
                track: 0,
                first_frame,
                pts: Duration::from_secs_f64(first_frame as f64 / rate as f64),
                sample_rate: info.sample_rate,
                channels: info.channels,
                samples,
            }));
        }
        Ok(())
    }

    fn packet(&mut self, p: av::Packet) -> Result<()> {
        let position = self.input.last_position()?;
        if self
            .audio
            .as_ref()
            .and_then(|a| a.group.as_ref())
            .is_some_and(|g| g.0 != position)
        {
            self.emit_audio()?;
        }
        if let Some((_, decoder)) = self.video.as_mut().filter(|(id, _)| *id == p.stream_index) {
            decoder.send_packet(&p).map_err(corrupt)?;
            loop {
                match decoder.receive_frame() {
                    Ok(Frame::Video(v)) => {
                        let info = self.info.video.as_ref().unwrap();
                        let pts = timestamp(v.pts.or(p.pts).unwrap_or(0), p.time_base);
                        let duration = p
                            .duration
                            .filter(|d| *d > 0)
                            .map(|d| timestamp(d, p.time_base))
                            .unwrap_or_else(|| info.frame_rate.periods_to_duration(1));
                        let picture = picture(v, decoder.pixel_format(), info)?;
                        let frame = VideoFrame {
                            index: self.frame,
                            pts,
                            duration,
                            keyframe: p.flags.keyframe,
                            picture,
                        };
                        self.frame += 1;
                        if self.video_floor.is_none_or(|floor| pts >= floor) {
                            self.pending.push_back(MediaEvent::Video(frame));
                        }
                    }
                    Err(av::Error::NeedMore | av::Error::Eof) => break,
                    Err(e) => return Err(corrupt(e)),
                    Ok(_) => {
                        return Err(MediaError::Corrupt("VP9 produced a non-video frame".into()));
                    }
                }
            }
        } else if let Some(a) = self
            .audio
            .as_mut()
            .filter(|a| a.stream.index == p.stream_index)
        {
            let info = &self.info.audio[0];
            a.first.get_or_insert_with(|| {
                (timestamp(p.pts.unwrap_or(0), p.time_base).as_secs_f64()
                    * f64::from(info.sample_rate))
                .round() as u64
            });
            a.decoder.send_packet(&p).map_err(corrupt)?;
            let padding = self
                .demux
                .block_group_meta()
                .and_then(|b| b.discard_padding())
                .unwrap_or(0);
            let samples = &mut a
                .group
                .get_or_insert_with(|| (position, padding, Vec::new()))
                .2;
            loop {
                match a.decoder.receive_frame() {
                    Ok(Frame::Audio(f)) => {
                        let format = if info.codec == "vorbis" {
                            SampleFormat::F32P
                        } else {
                            SampleFormat::S16
                        };
                        samples.extend(to_interleaved_f32(
                            &f,
                            Some(format),
                            usize::from(info.channels),
                            f.samples as usize,
                        )?);
                    }
                    Err(av::Error::NeedMore | av::Error::Eof) => break,
                    Err(e) => return Err(corrupt(e)),
                    Ok(_) => return Err(MediaError::Corrupt("non-audio decoder output".into())),
                }
            }
            if padding == 0 {
                self.emit_audio()?;
            }
        }
        Ok(())
    }
}

fn picture(v: av::VideoFrame, format: Option<PixelFormat>, info: &VideoInfo) -> Result<Picture> {
    let (sx, sy) = match format {
        Some(PixelFormat::Yuv420P) => (2, 2),
        Some(PixelFormat::Yuv422P) => (2, 1),
        Some(PixelFormat::Yuv444P) => (1, 1),
        _ => {
            return Err(unsupported(
                "only 8-bit VP9 4:2:0, 4:2:2 and 4:4:4 are supported",
            ));
        }
    };
    let signal = v.color_signal().unwrap_or_default();
    let color = ColorSpec {
        matrix: match signal.matrix.0 {
            1 => Matrix::Bt709,
            2 if info.height > 576 || info.width >= 1280 => Matrix::Bt709,
            _ => Matrix::Bt601,
        },
        full_range: signal.range == av::ColorRange::Full,
    };
    // Vp9Decoder returns tightly packed planes at the decoded size, including resolution changes.
    let mut planes = v.planes.into_iter();
    let mut take = || {
        planes
            .next()
            .ok_or_else(|| MediaError::Corrupt("missing VP9 plane".into()))
    };
    let y = take()?;
    let w = y.stride;
    if w == 0 || y.data.is_empty() || !y.data.len().is_multiple_of(w) {
        return Err(MediaError::Corrupt("invalid VP9 luma plane".into()));
    }
    let h = y.data.len() / w;
    let y = Plane::packed(w as u32, h as u32, 1, y.data);
    let chroma = |p: av::VideoPlane| -> Result<Plane> {
        if p.stride != w.div_ceil(sx) || p.data.len() != p.stride.saturating_mul(h.div_ceil(sy)) {
            return Err(MediaError::Corrupt("invalid VP9 chroma plane".into()));
        }
        Ok(Plane::packed(
            p.stride as u32,
            h.div_ceil(sy) as u32,
            1,
            p.data,
        ))
    };
    let u = chroma(take()?)?;
    let v = chroma(take()?)?;
    if (sx, sy) == (2, 2) {
        Ok(Picture::Yuv420 {
            y,
            u,
            v,
            a: None,
            color,
        })
    } else {
        let rgba = planar_to_rgba(&y, &u, &v, None, color, (sx, sy));
        Ok(Picture::Rgba(Plane::packed(y.width, y.height, 4, rgba)))
    }
}

impl MediaSource for Source {
    fn info(&self) -> &StreamInfo {
        &self.info
    }
    fn next_event(&mut self) -> Result<Option<MediaEvent>> {
        while self.pending.is_empty() && !self.eof {
            match self.demux.next_packet() {
                Ok(p) => self.packet(p)?,
                Err(av::Error::Eof) => {
                    self.emit_audio()?;
                    self.eof = true;
                }
                Err(e) => return Err(corrupt(e)),
            }
        }
        Ok(self.pending.pop_front())
    }
    fn seek(&mut self, to: Duration) -> Result<Duration> {
        // Starting from the beginning also supports files without cues; decode preroll
        // through the normal path so codec history and absolute sample indices survive.
        let mut fresh = Self::from_input(self.input.rewinded())?;
        let mut at = to;
        if fresh.video.is_some() {
            let mut landing = None;
            while let Some(event) = fresh.next_event()? {
                if let MediaEvent::Video(v) = event {
                    if v.pts > to {
                        at = landing.unwrap_or(v.pts);
                        break;
                    }
                    at = v.pts;
                    landing = Some(at);
                    if at == to {
                        break;
                    }
                }
            }
            fresh = Self::from_input(self.input.rewinded())?;
            fresh.video_floor = Some(at);
        } else if let Some(end) = fresh.info.duration {
            at = at.min(end);
        }
        if let Some(a) = fresh.info.audio.first() {
            fresh.audio_floor = (at.as_secs_f64() * f64::from(a.sample_rate)).floor() as u64;
        }
        *self = fresh;
        Ok(at)
    }
}
