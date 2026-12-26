# Test video

`alternating-silent.mp4` is a synthetic, one-second H.264 video with no audio.
It alternates between two solid colors every half-second so the desktop test
can check visible playback, repeated looping, and pause behavior.

It was generated with FFmpeg:

```powershell
ffmpeg -f lavfi -i 'color=c=0xf010c0:s=64x64:r=10:d=0.5' `
  -f lavfi -i 'color=c=0x10e050:s=64x64:r=10:d=0.5' `
  -filter_complex '[0:v][1:v]concat=n=2:v=1:a=0,format=yuv420p[v]' `
  -map '[v]' -an -c:v libx264 -preset veryslow -crf 12 -g 10 -bf 0 `
  -movflags +faststart alternating-silent.mp4
```

`alternating-1080p-silent.mp4` uses the same colors, timing, and codec at
1920 × 1080. It was generated with the command above using `s=1920x1080` for
both inputs, `-preset medium -crf 18`, and the new output name. Its solid-color
frames have far less visual detail and encoding complexity than typical video.
