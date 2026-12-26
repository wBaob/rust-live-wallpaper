# Playback performance observations

These measurements are a diagnostic snapshot, not a hardware benchmark or a
performance guarantee. They were collected on two disposable GitHub-hosted
Windows virtual machines using the same synthetic, silent, one-second H.264
video (`tests/fixtures/alternating-silent.mp4`) and a pinned mpv development
build. The clip is 64 × 64 pixels at 10 frames per second and loops frequently.
Desktop playback covered a 1024 × 768 virtual screen. The runners' GPU
acceleration, graphics drivers, and background activity were not controlled.

In [this CI run](https://github.com/wBaob/rust-live-wallpaper/actions/runs/51830165436),
the application sampled mpv process CPU over approximately seven seconds for
each profile. CPU percentages are relative to one logical core, so a
multithreaded process can exceed 100%:

| Runner | Default rendering | Fast rendering | Paused, default |
| --- | ---: | ---: | ---: |
| Windows Server 2022 | 121.50% | 18.76% | 0.00% |
| Windows latest | 128.59% | 22.12% | 0.00% |

The paused measurements lasted approximately 2.7 seconds. Default and fast
profiles ran sequentially, not simultaneously; uncontrolled load can affect
the comparison. A separate headless test with software decoding and no video
output measured 2.49% and 0.94% of a core respectively over five seconds.
That test excludes desktop rendering and the wallpaper host. GPU load, power,
frame pacing, dropped frames, and image quality were not measured. On the
Windows latest runner, visual calibration did not enable the strict desktop
pixel assertions in this particular run, although changing colors were observed.

The fast profile is optional and can reduce rendering quality. The
[mpv configuration for the tested build](https://github.com/mpv-player/mpv/blob/af4a2cd74959d5f734f3d772dae7362c661cf740/etc/builtin.conf)
shows that the profile changes several rendering settings; other mpv versions
may differ. Do not infer physical-PC performance from these virtual machines.
Test representative videos, monitors, and graphics hardware before making a
default-profile decision.
