# sta_media test fixtures

Synthetic clips made with the local ffmpeg CLI (libx264, native AAC encoder,
libaom). No game data. Regenerate with:

```sh
# h264_aac_160x120.mp4: 3 s, 25 fps, 75 frames, key frame every 25 with
# B-frames, AAC-LC 44.1 kHz stereo (27 KB)
ffmpeg -f lavfi -i "testsrc=size=160x120:rate=25:duration=3" \
  -f lavfi -i "sine=frequency=440:sample_rate=44100:duration=3" \
  -c:v libx264 -profile:v main -preset fast -crf 30 -g 25 -bf 2 -pix_fmt yuv420p \
  -c:a aac -b:a 32k -ac 2 -shortest -movflags +faststart h264_aac_160x120.mp4

# h264_silent_96x64.mp4: 2 s, 30 fps, 60 frames, baseline, key frame every 15,
# no audio track (15 KB)
ffmpeg -f lavfi -i "testsrc2=size=96x64:rate=30:duration=2" \
  -c:v libx264 -profile:v baseline -preset fast -crf 30 -g 15 -pix_fmt yuv420p \
  -an h264_silent_96x64.mp4

# av1_64x64.mp4: 1 s AV1, only to check that an undecodable codec is reported
# as Unsupported (1.6 KB)
ffmpeg -f lavfi -i "testsrc=size=64x64:rate=10:duration=1" \
  -c:v libaom-av1 -cpu-used 8 -crf 40 -an av1_64x64.mp4
```

ffprobe / ffmpeg ground truth recorded in `tests/mp4.rs`: 75 frames and
132300 audio sample frames (`ffmpeg -f f32le`, 3.000 s exactly after the
encoder delay is removed) for the first clip. The decoded video of the first
clip is byte-identical to `ffmpeg -pix_fmt yuv420p` output and its audio
differs from ffmpeg's by at most 1.5e-5.

The three 32×32 VP9 clips contain nine solid-blue frames and a synthetic
440 Hz tone. Generate the WebM versions with `codec=libopus` and
`codec=libvorbis`, then remux the Opus file for the Matroska test.

```sh
ffmpeg -f lavfi -i color=c=blue:s=32x32:r=25 -f lavfi -i sine=frequency=440:sample_rate=22050 -t 0.35 -c:v libvpx-vp9 -threads 1 -pix_fmt yuv420p -c:a "$codec" "vp9_${codec#lib}.webm"
ffmpeg -i vp9_opus.webm -c copy vp9_opus.mkv
```

`laced_opus.webm` is a hand-built mono Opus track with zero pre-skip. Its one
fixed-laced BlockGroup contains three equal 20 ms silence packets (`f8 ff fe`)
and a signed DiscardPadding of 10,000,000 ns. Expected output is 2,400 samples.
