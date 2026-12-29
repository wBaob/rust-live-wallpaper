# Development roadmap

The current application is an experimental Windows prototype, not a finished
replacement for Wallpaper Engine. The stages below describe intended work; they
are not claims that all listed features exist. Later stages may begin earlier,
but a stage is complete only when its acceptance checks have passed. Record the
build, environment, results, and any inconclusive checks.

## 1. Reliable playback

- Stabilize video, GIF, and still-image playback, including looping, scaling,
  audio volume, start, stop, replacement, and restoration of saved assignments.
- Preserve the current wallpaper and saved assignment when a replacement cannot
  start. Clean up child processes and temporary resources after failures.
- Recover after Explorer restarts within a bounded retry policy and report
  actionable errors if recovery is exhausted.
- Exercise invalid files, missing dependencies, process exits, repeated starts,
  and interrupted operations.

**Acceptance:** automated tests and isolated Windows runs cover each failure and
recovery path, observe rendered frames where appropriate, and verify cleanup.
Confirm normal operation on supported physical Windows installations as well.

## 2. Everyday controls

- Make file selection, library import and ordering, preview, playback controls,
  volume, rotation, and per-display assignments predictable and understandable.
- Verify keyboard navigation, scrolling, focus, status messages, tray actions,
  startup, and restoration after closing or restarting the application.
- Preserve settings when they cannot be read or written, explain failures, and
  test upgrades, unsupported versions, and damaged settings without data loss.
- Test rapid actions and cancellation while a player or import is starting.

**Acceptance:** representative mouse and keyboard workflows succeed, errors are
visible and actionable, and persistence tests cover success and failure.
Automated UI messages do not replace interactive usability testing.

## 3. Displays, power, and session changes

- Support whole-desktop and independent per-monitor assignments, including
  display connection, removal, arrangement, resolution, and scale changes.
- Verify mixed DPI, negative coordinates, fullscreen and maximized windows,
  lock and unlock, sleep and resume, battery and AC transitions, and Explorer
  restarts during playback or replacement.
- Define how unavailable displays are reported and how saved assignments are
  recovered when they return, without silently replacing another display.

**Acceptance:** isolated tests cover reproducible cases; physical multi-monitor,
mixed-DPI, power, session, and real-application behavior is checked separately.
Document unsupported configurations and any manual recovery steps.

## 4. HTML wallpapers and trust

- Stabilize local HTML playback, preview, lifecycle, display selection, pause,
  replacement, restoration, profile ownership, and resource cleanup.
- Measure large-page pause latency and memory. Address the current snapshot
  limits and verify state retention across display changes and interruptions.
- Handle snapshot failures without unexpectedly ending an already running
  wallpaper. Report an unsuccessful pause to the control window, avoid repeated
  capture attempts, and distinguish this from failure before initial readiness.
- Make runtime requirements, browser data storage, network access, and page
  permissions clear. Investigate isolation before accepting untrusted pages.
- Test failed navigation, blocked actions, missing assets, process failures,
  profile conflicts, and recovery without corrupting another assignment.

**Acceptance:** functional and resource tests cover representative pages and
failure modes; documented trust guarantees are supported by targeted tests.
Synthetic pages do not prove that arbitrary third-party pages are safe.

## 5. Performance and resource use

- Define repeatable video, image, and HTML scenes and capture CPU, GPU, memory,
  startup latency, frame pacing, dropped frames, and pause behavior.
- Profile the application and its child processes, then improve the largest
  verified costs without silently changing quality or playback behavior.
- Repeat the same scenes and settings on representative physical hardware,
  recording display configuration, drivers, power state, and measurement method.
- Compare against a recorded baseline and other products only when inputs,
  settings, hardware, and metric definitions are comparable.

**Acceptance:** publish reproducible measurements and quality checks before and
after changes, including uncertainty and missing metrics. Virtual runners do not
establish physical GPU, battery, or perceived desktop performance.

## 6. Distribution and operations

- Decide which runtimes are bundled or installed separately; document licenses,
  versions, updates, and how missing dependencies are reported.
- Produce repeatable Windows artifacts and verify clean install, first launch,
  upgrade, downgrade handling, removal, and restoration after restart.
- Establish release checks, versioning, change notes, and a support process for
  crash reports that does not collect private data without user consent.

**Acceptance:** a clean machine can complete documented installation and removal,
release artifacts match the tested build, and dependency notices are complete.
Signing and update mechanisms need their own design and verification before
being represented as available.

## 7. Creation and ecosystem

- Define a versioned local wallpaper project format with clear asset ownership,
  validation, and migration rules. Build an editor for composing and previewing
  scenes, then add layers, animation, effects, and user-adjustable properties.
- Add packaging, import, export, and library discovery with clear behavior for
  missing assets, version mismatches, and untrusted content.
- Assess additional rendering formats, optional sharing, and interoperability
  independently. Compatibility with Wallpaper Engine content is not established
  and requires a separate feasibility and rights assessment.

**Acceptance:** a user can create, save, reopen, edit, preview, package, and run
a representative scene; invalid projects fail safely without losing work.
Any sharing or interoperability feature needs its own tests and documented limits.

## Current evidence

Selected video, GIF, and HTML workflows have passed synthetic checks on isolated
Windows runners. Real hardware, physical input, audio output, multiple monitors,
and production performance are not fully verified. See the README and performance
notes for the exact observations and their limits. Do not derive a completion
percentage from the number of stages or a successful CI badge.
