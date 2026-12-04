# HEVC playback fixture

Generate the silent two-second synthetic clip from the repository root.

```sh
/opt/homebrew/bin/ffmpeg -f lavfi -i testsrc2=size=320x180:rate=30 -t 2 -c:v libx265 -x265-params pools=none:frame-threads=1 -crf 32 -pix_fmt yuv420p -tag:v hvc1 -movflags +faststart -an crates/oxiview-media-macos/fixtures/m10-hevc-fixture.mp4
```
