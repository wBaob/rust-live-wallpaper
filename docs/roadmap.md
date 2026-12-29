# Development roadmap

This project is an early Windows prototype. Complete the steps in order of
dependency; a checked-in implementation is not considered validated until its
acceptance checks have passed. Record the environment and limits of each check.

1. **Stabilize playback.** Verify starting, stopping, restoring, and recovering
   video and GIF wallpapers, including invalid paths and Explorer restarts.
   Exercise desktop ordering and cleanup on both supported CI runner images.
2. **Make everyday controls reliable.** Check file selection, library editing,
   playback controls, preview, tray, settings, keyboard navigation, and error
   messages. Test persistence and recovery from damaged or incompatible settings.
3. **Validate displays and power behavior.** Test independent monitors, changes
   to the display layout, scaling, mixed DPI, fullscreen applications, battery,
   lock and unlock. Physical multi-monitor hardware remains an open requirement.
4. **Measure and improve performance.** Define repeatable scenes and measure CPU,
   GPU, memory, startup time and pause behavior against a recorded baseline.
   Compare the same media and settings, record hardware and drivers, and check
   quality and stability before accepting an optimization. Hosted virtual machines
   cannot establish physical GPU, battery or user-perceived performance.
5. **Develop HTML wallpapers.** Validate the WebView2 host and its library,
   lifecycle, display selection, fullscreen and power controls across supported
   configurations. Make dependencies and trust boundaries explicit;
   investigate isolation and permissions before accepting untrusted content.
   Measure pause latency and memory for large pages, and address the current
   snapshot size limit and recovery across display or Explorer changes beyond the
   two tested virtual runner configurations.
6. **Prepare distribution.** Choose and document runtime dependencies and their
   licenses, produce a repeatable installer or archive, and verify clean install,
   upgrade, removal, startup and recovery on supported Windows versions.
7. **Expand after the core is reliable.** Define requirements and build an editor,
   additional wallpaper formats, sharing or discovery only after the earlier
   acceptance checks pass. Compatibility with Wallpaper Engine content is not
   established and needs a separate feasibility assessment.

The HTML host's control-window integration, preview, pause, and restore passed
synthetic animation checks on two isolated runners. Video playback
and controls have passed selected isolated-runner checks,
but real hardware, physical input, audio output, multiple monitors, and production
performance are not yet fully verified. See the README and performance notes for
the exact observations and their limits.
