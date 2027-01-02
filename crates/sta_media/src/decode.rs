//! Byte input and PCM conversion shared by the packet-based decoders.
use super::{MediaError, ReadSeek, Result};
use oxideav_core::{self as core, SampleFormat};
use std::io::{Read, Seek, SeekFrom};
use std::sync::{Arc, Mutex};

/// One file, many independent read positions: each demuxer gets its own
/// [`SharedReader`] so they can interleave reads without disturbing each
/// other.
pub(crate) struct SharedReader {
    inner: Arc<Mutex<Shared>>,
    pos: u64,
}

/// The one underlying reader and where it currently is, so reads that
/// continue where the previous one stopped need no seek (keeps a buffered
/// reader's buffer).
struct Shared {
    reader: Box<dyn ReadSeek>,
    pos: Option<u64>,
}

impl Read for SharedReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let mut g = self
            .inner
            .lock()
            .map_err(|_| std::io::Error::other("reader poisoned"))?;
        if g.pos != Some(self.pos) {
            g.pos = None;
            g.reader.seek(SeekFrom::Start(self.pos))?;
        }
        let n = g.reader.read(buf)?;
        self.pos += n as u64;
        g.pos = Some(self.pos);
        Ok(n)
    }
}

impl Seek for SharedReader {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let new = match to {
            SeekFrom::Start(p) => Some(p),
            SeekFrom::Current(d) => self.pos.checked_add_signed(d),
            SeekFrom::End(d) => {
                let mut g = self
                    .inner
                    .lock()
                    .map_err(|_| std::io::Error::other("reader poisoned"))?;
                g.pos = None;
                let end = g.reader.seek(SeekFrom::End(0))?;
                end.checked_add_signed(d)
            }
        };
        match new {
            Some(p) => {
                self.pos = p;
                Ok(p)
            }
            None => Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "seek before start",
            )),
        }
    }
}

pub(crate) fn corrupt(e: core::Error) -> MediaError {
    match e {
        core::Error::Io(e) => MediaError::Io(e),
        core::Error::Unsupported(m) | core::Error::CodecNotFound(m) => MediaError::Unsupported(m),
        other => MediaError::Corrupt(other.to_string()),
    }
}

impl SharedReader {
    pub(crate) fn new(reader: Box<dyn ReadSeek>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(Shared { reader, pos: None })),
            pos: 0,
        }
    }

    // The MKV demuxer drains all packets of a laced block before reading its next block.
    #[cfg(feature = "matroska")]
    pub(crate) fn last_position(&self) -> Result<u64> {
        self.inner
            .lock()
            .map_err(|_| std::io::Error::other("reader poisoned").into())
            .map(|shared| shared.pos.unwrap_or(0))
    }

    pub(crate) fn rewinded(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            pos: 0,
        }
    }
}

pub(crate) fn to_interleaved_f32(
    a: &core::AudioFrame,
    fmt: Option<SampleFormat>,
    ch: usize,
    n: usize,
) -> Result<Vec<f32>> {
    let fmt = fmt.unwrap_or(SampleFormat::S16);
    let bad = || MediaError::Corrupt("decoded audio buffer is too short".into());
    let mut out = vec![0f32; n * ch];
    match fmt {
        SampleFormat::S16 => {
            let d = a.data.first().ok_or_else(bad)?;
            if d.len() < n * ch * 2 {
                return Err(bad());
            }
            for (o, b) in out.iter_mut().zip(d.chunks_exact(2)) {
                *o = i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0;
            }
        }
        SampleFormat::F32 => {
            let d = a.data.first().ok_or_else(bad)?;
            if d.len() < n * ch * 4 {
                return Err(bad());
            }
            for (o, b) in out.iter_mut().zip(d.chunks_exact(4)) {
                *o = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
            }
        }
        SampleFormat::F32P | SampleFormat::S16P => {
            if a.data.len() < ch {
                return Err(bad());
            }
            let w = if fmt == SampleFormat::F32P { 4 } else { 2 };
            for (c, plane) in a.data.iter().take(ch).enumerate() {
                if plane.len() < n * w {
                    return Err(bad());
                }
                for (i, b) in plane.chunks_exact(w).take(n).enumerate() {
                    out[i * ch + c] = if w == 4 {
                        f32::from_le_bytes([b[0], b[1], b[2], b[3]])
                    } else {
                        i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0
                    };
                }
            }
        }
        other => {
            return Err(MediaError::Unsupported(format!(
                "output sample format {other:?}"
            )));
        }
    }
    Ok(out)
}
