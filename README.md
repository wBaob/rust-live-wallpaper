# Rust Live Wallpaper

An early-stage Rust live wallpaper project for Windows. The repository contains early desktop and video experiments and a basic control window. It is not a finished wallpaper application.

The [development roadmap](docs/roadmap.md) lists the remaining work and validation needed for a usable release.

## Desktop diagnostic

Run `cargo run --release` on Windows to list Explorer desktop window classes and process IDs. It does not create, move, or attach windows. The output helps investigate compatibility; finding an icon view alone does not prove that animated wallpaper will work.

The diagnostic lists descendant windows flat, so indentation does not represent a full hierarchy. It does not print window titles or paths.

## Status

The experimental controls can start an external player and retain a basic list of local wallpaper files. An isolated GitHub-hosted Windows runner has shown alternating synthetic frames behind desktop icons when started from the control window, and the sampled area no longer contained those frames after Stop all. This covers one virtual environment, not physical hardware or all Windows configurations. Multi-monitor support and production performance remain unvalidated.

## Experimental local projects

A `.rlwp` file is a small JSON project that refers to one video, image, or
trusted HTML file in the same folder or a subfolder. For example:

```json
{"version": 1, "title": "Rain", "source": "assets/rain.mp4"}
```

Save this as `rain.rlwp` beside the `assets` folder, then select it in the
control window. To create a single-source project without editing JSON, select a
media file and choose **Create project**. The app creates a descriptor beside the
source in the background, selects it if the field has not changed, and refuses
to overwrite an existing file. The descriptor is written to a temporary file
before it is published; an abrupt process exit
or failed cleanup may leave a `.rlwp-*.tmp` file beside the source. Projects can
be previewed, added to the library, started, and restored like local media. The
simple project editor can load a selected `.rlwp`, change its title, relative
source path and asset list, and save a numbered copy without changing the original.
It can load a project with a missing or invalid source so that it can be
repaired; the source must be valid when saving the copy. Loading and saving run
in the background; the editor remains unavailable until the operation finishes.
**Preview edits** checks the unsaved source in the background and opens a muted
preview without saving the project or replacing the running wallpaper. Close an
existing preview first. While the source is being checked, **Cancel preview**
discards that request without stopping the wallpaper. The editor waits for the
current filesystem operation to return. Stop all also cancels a pending request.
The preview uses the
current display and scaling controls; HTML must be trusted and uses separate
preview browser data. The asset list controls export and is not used to discover
or validate resources during preview.
The project file is saved as the assignment; moving it requires updating that
saved path. Version 1 requires exactly the `version`, `title`, and `source`
fields. Version 2 also requires an `assets` array. Unknown or duplicate fields
are rejected. New projects start as version 1; edited copies and exports use
version 2, which older experimental builds may not understand. The source must exist, use a supported
extension, and resolve inside the project folder. Paths are checked when the
project is opened, but this is not a sandbox against concurrent filesystem
changes. HTML projects can run scripts and access the network; use trusted
content only. Projects currently contain one source; a graphical layer-based scene editor
is not implemented. This format is experimental and may change.

### Two-image layered scenes

To create a two-image scene in the control window, select an image in the
wallpaper field, scroll to **Layered scene**, set the overlay opacity, and
choose **Create layered scene...**. Select the overlay image and then a parent
folder. The app creates a numbered scene folder in the background and selects
its project if the wallpaper field has not changed. The existing wallpaper
keeps playing. Cancel either picker to leave the selection unchanged.

To change the opacity of a scene created by this tool, select its `.rlwp` file,
choose **Load layer settings**, change the value, and choose **Save opacity copy**.
The app creates another numbered folder beside the original and selects the
copy if the wallpaper field has not changed. The original and the current
wallpaper remain unchanged. Loading and copying run in the background. These
controls accept the unmodified generated descriptor and HTML, including
projects created by earlier builds. They reject changed HTML, renamed project
titles, changed source paths, and added assets rather than discard those edits.
To replace an image, select the generated project and choose **Replace base in
copy...** or **Replace overlay in copy...**, then select the new image. This
also creates a separate numbered scene and keeps the opacity saved in the
selected project, even if the opacity field has an unsaved value. Both original
scene images must be available when making the copy.
Choose **Swap layers in copy** to exchange their order in another scene. The
saved opacity applies to the new top layer; the original is kept.
To animate the top layer, select a **Fade pulse** speed under **Top animation**
and choose **Save animation copy**. The top layer fades between its saved
opacity and transparent in a two, four, or eight second cycle. Choosing **Still** removes
that effect in a new copy. Saving animation uses the project's saved opacity,
not an unsaved value in the opacity field. Loading layer settings restores both
the opacity and animation selection. Opacity changes, image replacements, and
layer swaps preserve the saved animation on the top layer.
Choose **Base image fit** and **Top image fit** independently: Fill crops edges,
Fit shows the whole image over the layer beneath it, and Stretch can distort it.
Choose **Save layer settings copy** to save the current opacity, animation, and
both fit choices together. The selected scene remains unchanged. Loading layer
settings restores these values. Swapping images keeps the fit choices on their
base and top positions, as with top-layer opacity and animation.
Earlier builds can open the generated HTML, but their layer controls may not
recognize newer animation speeds for editing.

The experimental `layered-scene.exe` command also creates a project with a
base image and an overlay. In PowerShell, run it from the extracted application
folder, replacing the example paths:

```powershell
.\layered-scene.exe "C:\Wallpapers\My scene" "C:\Pictures\base.jpg" "C:\Pictures\overlay.png" 50
```

The first argument names a **new** folder; its parent must already exist. The
last argument sets overlay opacity from 0 to 100. The command copies both
images into that folder and creates `project.rlwp` and `scene.html`. Select the
project in the control window to preview or start it, or import the folder into
the library. The source images are not changed. Both layers fill the display
with Fill scaling by default, which can crop their edges. Supported filename extensions
are PNG, JPEG, GIF, WebP and BMP, with a 256 MiB file limit per image. New and
replacement images must decode in the selected format, with dimensions at most
16,384 pixels in each direction. The decoder also applies a best-effort 256 MiB
allocation limit; some decoder allocations may exceed it. For animated images,
this checks the first frame only, so later frames can still fail. Existing scene
assets are not revalidated when a scene is copied. Animated images can
animate if supported by WebView2; their frame timing cannot be edited here.

The resulting project uses the existing version 2 format and lists both images
for export. It requires WebView2, like other HTML projects. Its generated HTML
contains no scripts or external resources, but treat later changes to that HTML
as trusted content. Opacity and the optional fade animation are stored in the
generated HTML. Other animation and layer properties are not yet editable.
Files are prepared in a temporary sibling
folder and published without replacing an existing destination. A failed
cleanup or interruption can leave a `.rlwp-scene-*.tmp` folder. Source-change
detection is best effort and cannot detect every concurrent modification.

To export a project, load it in the editor and list any additional files as
relative paths, one per line. **Add file...** selects one existing file inside
the project folder and adds its relative path to the list; it does not copy the
file or save the project. Duplicate paths are skipped. The path check runs in
the background; the editor waits for it to finish. Files reached through links
must resolve inside the folder.
Choose **Export project...** and select a parent
folder. The app creates a new numbered folder containing `project.rlwp`, the
source, and only the additional files listed. It never replaces an existing
export. The list is stored in version 2 edited copies and exported projects;
version 1 projects load with an empty list. Additional assets are checked for
existence during export. **Check files** opens the source and listed assets in
the background and reports unavailable paths without reading their contents.
The check can be canceled, but waits for the current filesystem operation; a
check that has already finished may still report its result. Successful opening
does not verify playback or detect unlisted dependencies. For HTML, explicitly
list every local stylesheet, script, font, image, or other dependency; the app does not discover dependencies or
include network resources. A missing dependency may prevent playback.

Export runs in the background and can be canceled. It accepts up to 512 files
including the source and up to 8 GiB of file data; `project.rlwp` is reserved
for the generated descriptor. Cancellation waits for the current filesystem
operation, and an export already published may still complete. Failed cleanup
or an abrupt exit can leave a `.rlwp-export-*.tmp` directory in the chosen
folder. Export checks each opened input file before copying and compares its
size and last-write time afterward; detected changes stop publication. This is
a best-effort check, not a guarantee that content remained unchanged. Other
programs can still change file contents or the destination while it runs.

To add an exported folder to the library, choose **Import project folder...**
and select the folder containing `project.rlwp`. The files remain in place and
only the project path is added; playback does not start. A missing source
prevents import, while missing additional files are reported as a warning.
The check runs in the background and can be canceled, although it must wait for
any current filesystem operation. Trust HTML projects before playing them.

## Temporary desktop experiment

`cargo run --release --bin desktop-experiment` creates a disabled 400 × 250 black test window beneath the desktop icon view for five seconds, then destroys it. It does not alter the saved wallpaper. This experimental command supports only the layout where the icon view is a direct child of Progman and reports an error on other layouts. It checks window ordering through Win32; visual appearance, icon input, Explorer recovery, DPI and multi-monitor behavior are not established by that check.

## Experimental local HTML host

An optional `web-experiment` binary provides a WebView2 preview and an
experimental desktop mode. The control window can also launch it for trusted
`.html` and `.htm` files when the binary and its loader are available. Build it with
`cargo build --locked --release --features web-experiment --bin web-experiment`.
It requires the Microsoft WebView2 Runtime and an architecture-matched
`WebView2Loader.dll` from the [WebView2 SDK](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution)
beside the executable or on its DLL search path. A normal Cargo build does not
include either dependency.
Some MinGW distributions link their own manifest as well and may warn about
duplicate manifests. One local GNU test found the required compatibility entry;
other GNU toolchains and their resource selection have not been verified.

Run `web-experiment <page.html> <profile-directory> [seconds|--stay] [--desktop|--monitor name]` to open an
ordinary window, add `--desktop` to attempt to show it behind desktop icons,
or use `--monitor` with a Windows display device name to select a monitor,
for 1–60 seconds (15 by default). Instead of a duration, `--stay` keeps the host
running until standard input receives `Q`, closes, or reports an error.
In this mode, `P` and `R` request pause and resume through the experimental
Chromium page lifecycle protocol. The protocol and its effect on different page
types are not guaranteed; a failed request stops the host with an error. The
host attempts to display an in-memory page snapshot while the browser is hidden
during a pause; this behavior is experimental. Snapshots are limited to 33,177,600
pixels and a 128 MiB encoded response. The pixel limit permits standard 8K UHD,
but sufficiently large encoded images may still exceed the response limit.
Isolated Windows runners created synthetic 8K snapshot bitmaps in hidden windows
and checked their dimensions, pixel orientation, and window cleanup. This does
not verify playback on a physical 8K desktop. If a running host cannot capture, decode,
or create a snapshot, it reports a warning and continues playback instead of
pausing. Resume and pause again to retry. If a capture times out, the host waits
for the outstanding WebView2 request before another capture; restart the
wallpaper if it does not recover. Page-lifecycle timeouts may still stop the host.
Warning delivery and recovery
have not yet been verified in an interactive desktop session. Desktop
mode is experimental: after a desktop host or Explorer window is lost, it retries
up to 20 times to reconnect. On isolated GitHub-hosted Windows Server 2022 and
Windows latest runners, the same host process resumed visible HTML animation after
Explorer restarted. Recovery across other configurations is not established. The host periodically
checks display geometry and attempts to resize when it changes. During a pause,
it attempts to scale the captured frame without reloading the page. On isolated
GitHub-hosted Windows Server 2022 and Windows latest runners, a synthetic page
retained its in-memory color marker and resumed animation after resizing from
1024 × 768 to 800 × 600 while running and returning to 1024 × 768 while manually
paused. This does not establish behavior for other pages, mixed DPI, physical
multi-monitor setups, or other display changes. Optional desktop flags
`--pause-when-fullscreen` and `--pause-on-battery` request automatic pausing;
`--pause-when-maximized` adds maximized windows when fullscreen monitoring is
enabled. Fullscreen monitoring also observes the session lock. These policies
for HTML playback are experimental and have not been validated on real games,
battery power, or physical hardware.
On both isolated Windows runner images, a nearly transparent fullscreen test
window caused the synthetic HTML page to pause and it resumed after the test
window closed. Battery and session-lock behavior were not exercised there.
The HTML host waits up to 40 seconds for WebView2 navigation readiness; the
control window waits up to 60 seconds from process launch. Existing assignments
are kept until the replacement reports readiness. On both isolated Windows runner
images, a local test page deliberately delayed navigation beyond 22 seconds;
the host remained pending and the assignment was saved after it became ready.
A timeout is reported as an error; it does not establish why the browser failed
to start. For a managed desktop start, the new HTML window stays hidden until
navigation completes. On both isolated runner images, the previous synthetic
wallpaper remained animated while a replacement loaded and after the test
terminated the new host; the saved assignment also remained unchanged. A
separate synthetic replacement while Pause all was active showed no repeated
color changes in 125 ms samples, retained a still frame, and resumed afterward.
These samples cannot exclude brief changes between observations or establish
seamless transitions for every page or display configuration.
After a gap of at least three seconds in its event loop, the HTML host gives
pending startup, pause, and snapshot operations a fresh timeout and restarts
any unfinished recovery stability observation. This heuristic can also trigger
under heavy scheduling delays, and repeated gaps can extend the timeouts. Actual sleep and
resume remain untested.
The specified profile folder
is created if needed and WebView2 may write browser data there. Relative assets
in the HTML file's folder are served through a virtual host. The preview requests
muted browser audio, blocks top-level navigation away from its virtual host,
and attempts to deny permissions, downloads, and new windows. These controls
have not been independently security-audited; a page can still make network
requests. Use only trusted HTML. Audio suppression and behavior on physical
hardware have not been verified.
For Windows verbatim drive and UNC paths, the host removes the verbatim prefix
before mapping the folder when the path can be represented safely in ordinary
Windows syntax. Verbatim-only names and other device paths are rejected; long
paths and unusual network configurations have not been fully tested.

For control-window use, keep `web-experiment.exe` and the loader beside
`wallpaper-control.exe`. The experimental archive includes both; it does not
include the WebView2 Runtime. HTML selection and folder import add local HTML files to the same
library as video; automatic rotation can execute those pages. HTML runs scripts
and can access the network, so add only pages you trust. HTML fills its viewport;
the video scaling, fast-rendering, and volume controls do not apply. Browser
audio is requested muted. The app stores a persistent WebView2 profile for each
page and display assignment under `%LOCALAPPDATA%\RustLiveWallpaper\WebProfiles`;
profiles can retain page storage and browser data after playback stops.
HTML previews use a separate persistent profile, so their page state can differ
from the running wallpaper. Existing wallpaper profiles are not moved or erased.
On both isolated Windows runner images, the control window opened an animated
HTML preview, started the page without an mpv path, paused and resumed it, rotated
between two synthetic pages, and restored an assignment after restarting the
app. The checks observed separate profiles for the two pages; other pages and
physical hardware remain unverified.

On isolated Windows and Windows Server 2022 runners, a synthetic HTML page with
local CSS and JavaScript visibly animated in both preview and desktop modes;
the sampled desktop pixel no longer showed the test colors after the host exited.
These checks cover one synthetic page and virtual display per runner, not physical
hardware, real audio, or all desktop configurations.
The desktop test also ran with `--stay` for over a minute and stopped with `Q`;
a separate preview exited after its input closed. These checks passed on both
runner images. Selecting the primary virtual monitor also displayed and removed
the animated fixture on both images; other monitor layouts were not tested.
For one synthetic page on each runner, the pause test observed a fixed snapshot
and animation resumed after `R`. Three more pause/resume cycles left the web
host's GDI object count unchanged on both runners. Other page types, longer runs,
physical displays, memory use, and performance while paused remain unverified.
For a parent process, `--notify-ready` replaces the normal startup message with
one `R` byte after the initial HTML navigation succeeds.

## Temporary video experiment

`cargo run --release --bin video-experiment -- <path-to-mpv.exe> <path-to-local-video>` runs a separate mpv process in a 400 × 250 desktop child window for eight seconds by default. It mutes audio by default, ignores mpv user configuration, does not inhibit the system screensaver, and stops the process when the experiment ends. Install or provide mpv separately; it is not bundled. This is an experiment, not a finished application. A live child window does not establish that frames are visible or hardware decoding is active.

The `--prepare-raised-desktop` flag asks Explorer to prepare an experimental desktop layer using an undocumented shell message. The command-line experiment leaves it off by default; the control window enables it when starting a wallpaper. The host checks that the relevant windows belong to the shell and fails if the expected layer is unavailable. Explorer may retain the layer after playback stops. Compatibility across Windows versions, shell configurations, and display setups is not established.

For diagnostics, set `WALLPAPER_MPV_LOG` to a writable path before starting the video experiment. mpv writes detailed logs there, including the media path and system information. Logging is off unless this variable is set.

The experiment assigns mpv to a Windows Job Object so Windows terminates it when the host process exits. Assignment occurs immediately after process creation; an unexpected host termination in that brief interval is not covered.

Use `--desktop` after the file arguments to size the window to the selected desktop host, `--seconds N` for a 1–86400 second run, or `--stay` to run until interrupted with Ctrl+C. Desktop sizing has not been validated for mixed-DPI or multiple monitors. If the host, desktop parent, or icon window disappears, the experiment stops mpv and retries up to 20 times at 500 ms intervals. The retry count resets when a session remains running for ten seconds after detecting an embedded child; this does not prove video was visible. On one isolated GitHub-hosted Windows runner, the control window's fast-rendering wallpaper resumed visible animation after Explorer restarted; behavior on other systems is not established.

The experimental host can also detect a shell-owned `WorkerW` background layer beneath the icon view. On an isolated GitHub-hosted Windows Server 2022 runner, the control window displayed alternating synthetic frames behind the icon view and resumed after an Explorer restart. This does not establish compatibility with Windows 10 or other environments. When desktop preparation is enabled, the host sends undocumented Explorer messages to request a suitable layer; Explorer behavior may vary across Windows versions. If recovery attempts are exhausted, a read-only shell inspection provides a best-effort diagnostic.

For a safe recovery check, `--simulate-loss-once` destroys only the experiment’s own host window after one second, then attempts to recreate it. This does not restart Explorer or validate all Explorer restart behavior.

## Experimental control window

**Forget saved for selected target** removes that target's saved assignment and
its saved auto-change preference. Playback and the media file remain untouched;
a later start can save the assignment again. The last selected path and library
are preserved. Finish or stop a pending start and stop auto-change for that target
before using it; saved assignments for other targets are preserved.
On isolated Windows runners, removing a saved HTML assignment kept the active
host and animation running, and a later start saved it again. The same checks
refused removal while a replacement was still starting. Physical interaction
and multi-monitor use remain unverified. Separate isolated video checks confirmed
that removal is blocked during auto-change and when a newer settings version is
unreadable, without stopping the running host or changing the settings file.

Build the binaries with `cargo build --release --bins` on Windows, then run `wallpaper-control.exe` from the same folder as `video-experiment.exe`. Choose a separately installed `mpv.exe` and a local media file, then use Start wallpaper, Stop selected, or Stop all. Starting a wallpaper for one monitor retains wallpapers on other monitors; starting one for the entire desktop replaces all individual assignments. Closing the control window hides it to the system tray when the tray is available; use the tray menu to reopen controls, stop all wallpapers, or exit. If the tray cannot be created, closing exits and stops playback. On one isolated GitHub-hosted Windows runner, closing hid the controls while animation continued, a simulated tray callback reopened them, and the icon was registered again after Explorer restarted. On an isolated Windows Server 2022 runner, the controls also hid and reopened via a simulated callback, but the shell did not provide the icon rectangle, so icon availability there is unconfirmed. Actual mouse interaction with the icon and tray menu remains unverified. A running process status does not confirm that frames are visible. File selection, playback, and cleanup remain experimental and the interface has not been fully tested. The last selected paths and one media assignment per monitor are stored locally in `%LOCALAPPDATA%\RustLiveWallpaper\settings.json`. Selecting a monitor restores its saved media path when available. By default, saved assignments do not automatically start playback. Use Restore saved to attempt all of them, or enable Restore on app launch; missing files or disconnected monitors do not prevent the other attempts. A reported process start does not confirm that video is visible. If existing settings cannot be read, the interface reports the issue and does not replace that file during the session.

The control window starts within the primary monitor's work area and can be resized. Scroll bars and the mouse wheel expose controls outside the visible area; keyboard navigation also attempts to reveal the focused control. Mixed-DPI behavior has not been validated.

Stopping requests termination of the selected processes and waits briefly for
the direct child; the Windows Job also requests cleanup of its process tree.
If Windows needs longer to finish termination, cleanup may continue after the
controls respond. The status reports the request, not confirmation of exit.
On isolated Windows and Windows Server 2022 runners, Stop all returned and the
test host and mpv processes exited; preview cleanup after abrupt app termination
also passed. Pending kernel I/O and physical hardware were not tested.

The status area stays at the bottom of the control window while the controls
scroll. Its text can be scrolled, selected, and copied.
New status messages replace the previous message; it is not an error history.
Messages can contain local file paths, so review them before sharing.
On isolated Windows and Windows Server 2022 runners, a long test message could
be selected and scrolled, and typing did not alter it. Clipboard copying and
physical keyboard interaction were not tested.

Before saving a newly started wallpaper, the app checks whether an existing
settings file is still readable by this version. If it has become invalid or
uses an unsupported version, playback can continue, but the app reports that
settings were not saved and stops further settings writes for that session.
This check does not coordinate concurrent changes by another process.
On isolated Windows and Windows Server 2022 runners, an unsupported settings
file introduced after startup remained unchanged when playback started and
after the application was reopened; the app reported the failed save and
blocked further preference changes.

**Preview** opens the selected file in a separate, muted mpv window without changing the wallpaper or saved settings. It uses the selected scaling mode and initially approximates the selected monitor's aspect ratio, or the bounding rectangle of the entire desktop. If display geometry is unavailable it falls back to 16:9 and reports this in the status. Resizing the preview, changing settings while it is open, mixed DPI, or unusual monitor layouts can make its framing differ from the wallpaper. Use **Close preview**, close that window, or choose **Stop all** to end it. On isolated Windows runners, a synthetic GIF visibly animated in the preview, the controls and window closed it, and its process ended after abrupt control-app termination. Physical hardware and other media have not been verified.

The control window's **Fast rendering (next start; may reduce quality)** option enables mpv's built-in `fast` profile for newly started or restored wallpapers. It defaults to off; existing players keep their current profile. The choice is saved when the checkbox changes, even before playback starts. If settings cannot be read or saved, the checkbox returns to its previous value. The command-line host accepts `--fast-rendering`. This profile can trade rendering quality for lower resource use, but its effect varies with the media, output size, and graphics hardware; it is not a guaranteed performance improvement.

[Playback performance observations](docs/performance.md) describes a short virtual-machine comparison and its limits.

**Audio volume** accepts a whole number from 0 to 100. Enter a value and choose **Apply to all** to save it and request a volume change for running and starting wallpapers; auto-change also uses the new value. Without pressing Apply, the entered value is used and saved when a new wallpaper starts successfully. The default is 0, which sets mpv's volume to zero; mpv may still open an audio device. Multiple wallpapers can play audio simultaneously. This controls mpv's volume, not the Windows system volume. The control reports that a request was queued, not that sound output was verified. The command-line host accepts `--volume N`. On isolated Windows runners, a headless test selected a synthetic audio track, initialized mpv's null audio output, and read back changes to its volume while playing. Sound through a real audio device has not been verified.

## Full-screen detection experiment

`cargo run --release --bin fullscreen-probe` reports whether the foreground window appears to cover its monitor. It prints `Some(true)` for a window covering its monitor, `Some(false)` for other foreground windows, or `None` when detection is inconclusive. This geometry heuristic can misclassify some games, overlays, mixed-DPI layouts, and multi-monitor arrangements. The experimental control window enables this heuristic to request pause while a full-screen window is foreground. The command-line host accepts `--pause-when-fullscreen`. On one isolated GitHub-hosted Windows runner, an active, nearly transparent full-screen test window stopped visible animation, which resumed when the window closed. Real games, hardware, and other display configurations have not yet been validated.

## Player control diagnostics

`cargo run --release --bin ipc-probe -- <path-to-mpv.exe>` runs mpv without a window and checks repeated pause/resume acknowledgements over a connected inherited pipe. The full-screen policy retains its previous state when detection is inconclusive. The pipe uses a random name, one instance, rejects remote clients, and has an explicit DACL for the current logon session. Processes in that session and privileged processes are not isolated by this DACL. The created DACL is checked in an automated test; access from another account or session has not been tested.

To verify pause and resume against actual media without showing a window, run `cargo run --release --bin playback-check -- <path-to-mpv.exe> <path-to-video> [path-to-audio-file]`. It checks manual-command transport across a child-process pipe and separately routes the same commands to mpv, checking media position and the automatic-pause override. When an audio file is supplied, it also checks audio-track selection, initialization of mpv's null audio output, and volume changes during playback. It uses the host's infinite still-image duration and waits up to five seconds for position to advance after resuming. Very slow animation or a short looping file can still exceed this diagnostic's assumptions. This headless check does not validate audible output, visible frames, desktop rendering, or full-screen detection.

With FFmpeg on `PATH` and the release binaries built, `./scripts/check-headless-media.ps1 -Mpv <path-to-mpv.exe> -Probe ./target/release/playback-check.exe` creates three temporary silent fixtures and checks a short loop, a regular video, and a slow GIF. It requires PowerShell and deletes its own fixtures after the check. The test samples reported playback positions; it does not inspect frames or exercise the desktop host.

## Monitor experiment

`cargo run --release --bin monitor-probe` lists monitor device names and bounds without changing display settings. To target one listed display, pass `--monitor <device-name>` to `video-experiment` instead of `--desktop`. The host rejects a monitor outside its parent window bounds. The command-line host targets one monitor per process. During simultaneous starts, the host accepts other sibling windows between it and the icon view, provided the icon view is above it. This ordering check alone does not prove the video is visible. The control window can start a separate process for each monitor, but this has not been validated with multiple displays or mixed-DPI layouts, and real monitor changes have not been tested. A full-screen foreground window requests a pause for players on covered monitors; a player spanning the entire desktop pauses when the foreground window covers the monitor on which Windows detects it.

## Session lock handling

When full-screen pause is enabled, the experimental host registers for Windows session lock and unlock notifications and requests pause while the session is locked. `cargo run --release --bin session-probe` checks registration and reports the initial lock state without locking the PC. If the initial state cannot be queried, the host follows the foreground-window rule until a notification arrives. The initial lock-state interpretation targets Windows 10 and 11; Windows 7 uses reversed flags and is not supported by this implementation. Actual lock/unlock behavior and unusual session configurations remain untested.

After a gap of at least three seconds in its event loop, the host gives outstanding mpv requests a fresh response timeout and restarts its display-recovery window. The control application similarly gives pending starts a fresh readiness timeout after a long gap. This is a timing heuristic: it also applies after heavy scheduling delays, and repeated interruptions can extend timeouts. The timeout logic has automated tests; actual sleep and resume have not been tested.

## Battery pause

The control window offers **Pause on battery (next start)**. The choice applies when a wallpaper is started or restored; already-running players keep their existing setting. The choice is saved when the checkbox changes, including before playback starts; a failed save restores the previous checkbox state. The command-line host also accepts `--pause-on-battery`. When enabled, it checks Windows power status every two seconds. A known battery state requests pause; when power status is unknown, the previous pause state is retained unless another rule requires a pause. Battery transitions and the control window have not yet been verified on physical hardware.

**Pause on maximized (next start)** additionally requests a pause when the foreground window is maximized on the wallpaper's monitor. For a wallpaper spanning the desktop, a maximized foreground window on any monitor requests a pause. This option defaults to off, takes effect on the next start or restore, and is saved when the checkbox changes. A failed save restores the previous checkbox state. The command-line host accepts `--pause-when-maximized` together with `--pause-when-fullscreen`. The detection uses the Windows maximized state, so it may miss apps that cover the work area without being maximized. On isolated GitHub-hosted Windows and Windows Server 2022 runners, a maximized test window deferred auto-change when the running wallpaper required that rule. Real applications and multi-monitor behavior remain unverified.

The host reports mpv playback failures when they arrive as an `end-file` error event; ordinary end-of-file events are not treated as errors. If a wallpaper host exits, the control window attempts to report its last error message; if the output is unavailable, it reports the exit status. A later successful player start retains the latest playback warning in the running status until another start, restore, or stop action. If several warnings from one player arrive before the control window checks them, only the latest is retained. Error output is held temporarily in memory, limited to the last 8 KiB, and is not written to a log by the control window. Messages may include file paths.

## Replacing a running wallpaper

The control window keeps existing sessions and saved assignments while a replacement starts. It switches after the host reports that mpv selected a video track and created an embedded child window, or stops waiting after 20 seconds. These signals do not prove that frames are visible. A failed start leaves the previous sessions and settings in place. Stop selected and Stop all cancel pending starts as well. On isolated GitHub-hosted Windows and Windows Server 2022 runners, a test using the Start button replaced one synthetic GIF with another. After a subsequent attempt to start an invalid file, the previous player and saved assignment remained and alternating frames were observed. This does not verify all media, desktop configurations, or physical hardware.

## Video scaling

Choose **Fit (whole video)** to preserve the entire image, **Fill (crop edges)** to fill the target while preserving aspect ratio, or **Stretch** to fill it without preserving aspect ratio. The choice applies on the next start and is saved per monitor with its media assignment. Older settings use Fit. The command-line host accepts `--fit fit`, `--fit fill`, or `--fit stretch`. An automated pixel check of a synthetic still image in a 400 × 250 desktop host observed the expected borders, cropping, and stretching on isolated GitHub-hosted Windows and Windows Server 2022 runners. This does not verify every video, resolution, monitor layout, or selection through the control window.

Still image files are kept open instead of being reloaded on a timer. A headless mpv check confirmed that a PNG stayed open for seven seconds with one load event. Desktop display and resource use for still images have not been measured.

## Display changes

The host checks desktop or selected-monitor placement every two seconds and attempts to resize its wallpaper window if the geometry changes. If the selected display or usable bounds remain unavailable for ten seconds, it exits with an error; the saved assignment remains and can be restored manually. The control window refreshes its monitor list after a Windows display-change notification and keeps an unavailable selected monitor in the list. Device names may be reassigned by Windows. Monitor connection changes, resizing, mixed DPI, and reconnection have not yet been tested on actual multiple displays.

`cargo run --release --bin monitor-probe -- --benchmark` measures 1,000 read-only monitor enumerations and prints the mean and maximum elapsed time. It does not measure desktop rendering, GPU load, or complete per-player overhead.

## Build an experimental archive

In PowerShell 7 on Windows with Rust, Cargo, the matching target toolchain, and the `rust-docs` component installed, run:

```powershell
./scripts/package.ps1 -Target x86_64-pc-windows-msvc -OutputPath ./dist/rust-live-wallpaper-experimental.zip
```

For a GNU toolchain, use `x86_64-pc-windows-gnu` with GCC available. The script
reads GCC's linker-driver specs to prevent an extra default manifest in the HTML
host; an unrecognized default-manifest rule stops the build for review. The script
checks that the packaged HTML host has one manifest with the required settings.

The script builds the control, video and HTML hosts, downloads a pinned WebView2
SDK archive, verifies its hash, and packages the x64 loader with its license and
notices. For an offline SDK,
pass `-WebViewSdkArchive <path>` containing the same pinned archive; Cargo still
needs the required dependencies available. The script verifies each ZIP entry,
refuses to overwrite an existing archive and checks executables for common local
build paths. Path remapping is best effort; inspect artifacts before sharing.
Repeated builds have not been shown to produce identical archives.
The archive does not include mpv or the WebView2 Runtime, and its binaries and
UI have not been validated on another computer. Toolchain and redistribution
licensing must be reviewed before publication.

Successful `[web-check]` CI jobs upload the tested archive as a GitHub Actions
artifact for 14 days. Downloading an artifact requires a GitHub account. These
archives are experimental and unsigned; they are not a stable release.

## Headless playback benchmark

`cargo run --release --bin playback-benchmark -- <path-to-mpv.exe> <path-to-video> [seconds-per-phase]` measures the mpv process while playing and paused. Each phase defaults to five seconds; the optional duration is 2–30 seconds. The benchmark disables audio, uses a null video output and software decoding, and reports CPU as a percentage of one core plus the maximum working set and private commit sampled every 200 ms. The reported memory maxima are sample maxima, not OS lifetime peaks.

This diagnostic excludes desktop rendering, GPU use, the wallpaper host, and the control window; it is not a measure of total application load. Results vary with the input, machine, system activity and playback state. A separate `playback-check` verifies that media position pauses and resumes.

## Manual pause

The control window and tray menu offer Pause all and Resume all. The setting applies to existing and pending players and to players started during the current application session. A manual resume still respects automatic pause rules for a full-screen window, session lock, or battery. The control reports when a request is queued and separately shows the last state reported by the playback hosts. These reports can lag, do not acknowledge a particular request, and do not prove that frames are visibly paused. The window and tray actions have not yet been tested interactively.

## One control window per session

The control application holds a session-local marker while running. A second launch in the same Windows session tries to reopen the existing control window instead of starting another set of players. The marker is released when its process exits. Startup errors are shown in a message box. This does not coordinate settings across separate Windows sessions. On isolated GitHub-hosted Windows and Windows Server 2022 runners, a second process reopened the existing window without starting another wallpaper player; actual user interaction and multiple sessions remain unverified.

## Restore on app launch

Enable **Restore on app launch** to attempt saved assignments when the control application opens. It is off by default and does not configure Windows startup. The choice is written immediately while preserving saved assignments; unreadable settings are left intact. Missing files or disconnected monitors do not prevent the other restoration attempts. On isolated GitHub-hosted Windows and Windows Server 2022 runners, enabling this option, restarting the application in the background, and restoring a synthetic animated image were verified through the control window. After disabling the option, a subsequent background launch started no player during a five-second observation on both runners. Real sign-in and physical hardware remain unverified.

## Start with Windows

**Start app with Windows (current user)** is off unless the current user enables it. It registers the current executable with `--background` in the current user's Windows Run key. Background launch keeps the control window hidden when the tray is available; if the tray cannot be created, the window is shown. To start saved wallpapers at sign-in, enable both this option and **Restore on app launch**. Windows can delay or disable a registered startup entry; the checkbox reflects the Run entry only.

The application does not intentionally replace or remove an entry with its name that points to a different command. If the application folder moves, the old startup entry can remain and the checkbox may become unavailable; manage the old entry in Windows before registering the new location. Concurrent changes by another program are not coordinated. Registry behaviour is tested under an isolated temporary key; real sign-in, the control window and tray behaviour are not yet verified.

Paths entered when starting a wallpaper are converted to absolute paths before they are saved, so new assignments do not depend on the working directory at the next launch. Assignments saved by older versions may still contain relative paths; select those files again to update them.

## Wallpaper library

Choose a local video or image and select **Add file** to keep its path in the library. Entries show the filename first and its folder afterward, so files with the same name can be distinguished. Select an entry to put its full path in the wallpaper field, then choose a display and start it. **Remove** removes the selected entry from the list; it does not delete the file or change saved monitor assignments. Entries can be kept when files are temporarily unavailable. The library holds up to 256 paths and is stored in the same local settings file as assignments. Existing version 1 through 4 settings can be read. After this build saves settings in version 5, older builds refuse to update that file; keep a backup before downgrading. The controls have not yet been tested interactively.

Select a library entry and use **Move up** or **Move down** to save its position.
Previous, Next, and sequential auto-change use that order. Reordering does not
restart the running wallpaper. Shuffled auto-change uses its own session order.
On isolated Windows and Windows Server 2022 runners, moving a test entry in both
directions saved the expected order and selection without restarting playback;
moving past the beginning left settings unchanged.

Library paths are compared with Windows ordinal case-insensitive string comparison,
including non-ASCII letters. This is a comparison of path text, not file identity:
different aliases may refer to the same file, and distinct names in a
case-sensitive folder may compare equal. Paths already saved by older builds are
preserved even if they now compare equal; remove unwanted duplicates manually.
On isolated Windows and Windows Server 2022 runners, the controls rejected a
second spelling of a Cyrillic filename and removed the test entry successfully.

You can also drop one file or folder onto the control window to put its path in the wallpaper field. Dropping a file does not start it or add it to the library; use **Start wallpaper** or **Add file** afterward. A dropped folder can be used with **Import folder**. Multiple simultaneous paths are rejected without changing the field. On isolated Windows runners, a simulated mouse drag from a test window selected a file with a Unicode name without starting playback. The drop-message handler was also checked with a folder and multiple paths. Dragging from Explorer has not yet been verified interactively.

**Import folder** opens a folder picker where you can select a folder or type its path; if the wallpaper field already contains a folder, it imports that folder directly. It scans direct files in a background thread, skips duplicates, and reports entries that do not fit in the library. It accepts MP4, MKV, WebM, MOV, AVI, M4V, PNG, JPEG, GIF, WebP, BMP, HTML and RLWP project extensions; matching an extension does not guarantee a file can be played. Select **Include subfolders when importing** to scan nested folders; the choice lasts for the current session. Links and Windows reparse points inside the selected folder are skipped. A scan with more than 4096 entries is rejected without changing the library. While a scan is running, choose **Cancel import** to discard its results. Cancellation waits for any current filesystem operation to return; a new scan cannot start until the worker exits.

The media file picker shows the same extensions by default; its **All files**
filter can be used for other formats supported by the selected mpv build.
On isolated Windows and Windows Server 2022 runners, the picker displayed test
WebP, BMP, and M4V filenames, excluded a TXT file, and returned the selected
WebP path to the controls. The test did not play these files.

**Previous** and **Next** move backward or forward from the file shown in the wallpaper field, wrap around the library, and skip missing files. They start an available different file on the selected target using the current settings. If the field does not name a library entry, Previous starts at the end and Next starts at the beginning. The running wallpaper remains until the replacement reports readiness. If an existing file cannot be played, the attempted file remains in the field so the next press can move past it; the previous running assignment is retained.
On isolated Windows and Windows Server 2022 runners, Previous skipped a missing
file, started the preceding test wallpaper, and saved its assignment. Button
positions did not overlap in those configurations; mixed-DPI layouts remain
unverified.

**Auto-change selected (seconds; this session)** cycles the library for one running selected target. Enter an interval from 5 to 86400 seconds and enable the checkbox; the default is 900 seconds. It requires another available library file and uses the target and player settings selected when enabled. Changing Fast rendering while auto-change is active applies the new profile to the next automatic replacement, without restarting the current wallpaper. Changes to the battery and maximized pause policies also apply to the next automatic replacement. Until replacement, auto-change defers if either the running player or the next player requires a pause. It does not affect other targets. Pausing playback, a full-screen window, session lock, an applicable battery pause, or an unknown visibility state defers the change; after a delay it waits a full interval. Manually starting, stopping, restoring, changing the selected target, or changing the display configuration turns auto-change off for the current session. It preserves the old player and its displayed selection if a replacement fails, then tries the following library entry without restarting the file already playing. Failed candidates are skipped while they remain in the library; disable and re-enable auto-change to retry them. If no other available candidate remains, auto-change stops. The wallpaper field follows successful changes only while it still names the previous wallpaper; edits made by the user are preserved.

To resume this auto-change after reopening the app, enable **Resume auto-change on app launch** while auto-change is running and also enable **Restore on app launch**. The target, interval and shuffle choice are saved. The app waits until the saved wallpaper reports readiness before resuming; missing files or monitors leave the preference saved and report a failure. Turning off auto-change for the current session does not clear the saved preference; uncheck **Resume auto-change on app launch** to remove it. If you enable auto-change for another target while this preference is checked, the new target and choices are saved. On isolated Windows runners, a saved desktop rotation resumed, advanced to another file, reported a missing file without losing the preference, and stayed disabled after the preference was cleared. Multiple monitors and real sign-in have not been checked.

Enable **Shuffle auto-change order (this session)** before enabling auto-change to use a randomized order instead of the library order. The order stays fixed while auto-change runs and is generated again when it is re-enabled. The checkbox is disabled during auto-change; its choice is restored at launch only when saved auto-change resumes. Missing files are skipped and a failed candidate is handled by the same rules as in the normal order.

On isolated Windows and Windows Server 2022 runners, auto-change continued
cycling two valid files after a third failed without retrying that file. A
separate two-file test stopped auto-change and retained the running wallpaper
when its only alternative failed. Physical hardware remains unverified.
