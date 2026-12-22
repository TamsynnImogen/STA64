# PR #2466: Use Armada I add-on WAV files for effects, voices and music

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| WAV search | Armada I | A WAV supplied in the add-on folder could be missed or replaced by the standard sound | Check the top level of the mounted add-on folder. Use that WAV before other WAVs in its layer | Measured for menu sounds, in-game effects, voice and music in the original game |
| Selection and diagnostics | Armada I | Button checks, event playback and the file report could miss these sounds | Use the same profile search for button checks, requests, events and the file report | A button must keep its cue when that cue comes from an add-on |
| WAV decoding | All | The WAV reader rejected MPEG Layer III audio in a WAV file | Decode the compressed audio chunk with the existing MP3 decoder | Measured in original Armada I setup. Eight mounted add-on WAVs use this encoding |
