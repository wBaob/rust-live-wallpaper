# Playback performance observations

## HTML page on virtual runners

In [this CI run](https://github.com/wBaob/rust-live-wallpaper/actions/runs/52377703377),
a synthetic 1024 × 768 HTML page alternated two solid colors every 500 ms.
The samples included the Rust host and the WebView2 processes found through its
isolated profile and process tree. The same eight process identities were present
at the beginning and end of each interval. CPU is relative to one logical core;
working-set totals can count shared memory more than once.

| Runner | Animated CPU | Paused CPU | Animated working set | Paused working set |
| --- | ---: | ---: | ---: | ---: |
| Windows Server 2022 | 0.64% over 9.77 s | 0.00% over 3.32 s | 265.02 MiB | 277.93 MiB |
| Windows latest | 1.96% over 9.57 s | 0.00% over 3.31 s | 287.39 MiB | 299.89 MiB |

The pause includes an in-memory snapshot and the browser remains open. These
short observations do not measure GPU use, frame pacing, battery consumption,
other pages, or physical hardware; 0.00% is rounded, not proof of zero work.
Both jobs later failed their Explorer-recovery checks, after these samples were
collected. They are not evidence that the complete workflow passed.

## Video playback

These measurements are a diagnostic snapshot, not a hardware benchmark or a
performance guarantee. They were collected on two disposable GitHub-hosted
Windows virtual machines using the same synthetic, silent, one-second H.264
video (`tests/fixtures/alternating-silent.mp4`) and a pinned mpv development
build. The clip is 64 × 64 pixels at 10 frames per second and loops frequently.
Desktop playback covered a 1024 × 768 virtual screen. The runners' GPU
acceleration, graphics drivers, and background activity were not controlled.
The development binary used for these historical measurements is no longer
listed in mpv's rolling release. Current CI uses the separately pinned v0.42.0
release, so new results are not direct repetitions of these measurements.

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

In a [separate diagnostic run](https://github.com/wBaob/rust-live-wallpaper/actions/runs/51923279079),
mpv played the same 64 × 64 clip in an ordinary 1024 × 768 window, without
the wallpaper host. Each sample lasted about five seconds:

| Runner | Default | Bilinear scaling only | Fast profile |
| --- | ---: | ---: | ---: |
| Windows Server 2022 | 135.69% | 23.19% | 22.51% |
| Windows latest | 109.02% | 24.00% | 13.91% |

Changing colors were observed in each sample. These results suggest that
scaling contributed to the cost on these runners for this very small source;
they do not establish the impact for normal-resolution videos, physical GPUs,
or other mpv builds. Bilinear scaling can change image quality, which was not
assessed in this test.

A [follow-up run](https://github.com/wBaob/rust-live-wallpaper/actions/runs/51923961190)
used a second silent H.264 clip with the same alternating solid colors and
timing at 1920 × 1080. It rendered to an ordinary 1024 × 768 window and sampled
mpv CPU for about five seconds per option:

| Runner | Default | Bilinear scaling only | Fast profile |
| --- | ---: | ---: | ---: |
| Windows Server 2022 | 384.06% | 211.06% | 18.68% |
| Windows latest | 364.92% | 233.06% | 22.03% |

The Server 2022 capture observed alternating colors for each option. The
Windows latest capture did not identify the expected colors for the 1080p
clip, so those CPU figures do not establish visible playback. The clips contain
solid-color frames and are much simpler to decode than typical video; frame
pacing and image quality were not assessed. These measurements alone do not
justify changing the default for physical hardware.

In a [repeat run](https://github.com/wBaob/rust-live-wallpaper/actions/runs/51925726594),
the test temporarily hid the runner terminal during window calibration and
observed alternating colors for both clips on both runners. For the 1080p
clip, the approximate five-second CPU samples were:

| Runner | Default | Bilinear scaling only | Fast profile |
| --- | ---: | ---: | ---: |
| Windows Server 2022 | 388.71% | 233.75% | 24.43% |
| Windows latest | 374.84% | 178.33% | 19.34% |

The capture establishes changing colors, not the achieved frame rate. The
same limitations concerning synthetic content, virtual graphics, image
quality, and uncontrolled load apply.

The isolated CI desktop check also contains an exploratory frame-rate filter
probe. It compares mpv's estimated filter-output frame rate and observed loop
count with and without a frame-selection filter, using short silent 10 fps and
2 fps fixtures and null video output. The probe reports inconclusive failures
rather than enabling a filter in the application. mpv's estimate can be inaccurate when
frames are dropped or timestamps are imprecise. This probe does not measure
GPU rendering, power, image quality, or real-world performance.

On both Windows Server 2022 and Windows latest in [this CI run](https://github.com/wBaob/rust-live-wallpaper/actions/runs/52136685837),
the unfiltered probe reported a median estimated output rate of 10 fps and six
observed loop transitions. With the experimental 5 fps selection filter, each
reported 3.75 fps and no observed loop transitions over the same seven-second
window. This suggests playback may stall at the loop boundary; the probe does
not establish the cause. The filter is not used by the application. More
testing is needed before adding any frame-rate limit. The probe now tries a
different expression that permits frames when timestamps move backwards; the
historical measurements above apply only to the original expression.

In a [follow-up run](https://github.com/wBaob/rust-live-wallpaper/actions/runs/52138087628),
both runners reported a 5 fps median with the revised filter on the 10 fps
clip, compared with 10 fps unfiltered. The probe observed eight position wraps
with the filter and six without it during seven seconds. This difference needs
further investigation before the filter can be considered for use. On the
2 fps GIF, both versions reported 2 fps; neither recorded a position wrap, so
this check does not establish GIF looping. These estimated rates do not verify
actual displayed frames or the impact on CPU, GPU, power, or image quality.

A [repeat run](https://github.com/wBaob/rust-live-wallpaper/actions/runs/52139287631)
also measured the time between observed position wraps. On both runners, the
median was about 0.95 seconds unfiltered and 0.81 seconds with the filter.
Position was sampled roughly every 137 milliseconds, so these timings are
coarse. The shorter filtered interval is consistent with faster looping, and
the expression is not suitable for application use without further work.
