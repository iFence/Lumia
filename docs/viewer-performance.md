# Viewer performance baseline

Lumia records repeatable timings for the headless image pipeline with:

```powershell
cargo build --release -p lumia-app
node scripts/benchmark-viewer.mjs `
  --directory "$HOME\Pictures\Lumia-Samples" `
  --runs 3 `
  --include-gui-startup `
  --output target/viewer-benchmark.json
```

The script starts a fresh process for every run and reports both each sample
and median values. Use the same executable, machine, power mode, image folder,
and build profile when comparing commits or releases.

## Measured paths

- `process_startup_ms`: Rust `main` entry until the headless benchmark starts.
- `folder_scan_ms`: sorted supported-image catalog scan.
- `first_image_ms`: probe plus first displayed-size decode in a fresh process.
- `continuous_navigation_avg_ms`: probe plus decode across up to 40 adjacent
  static images.
- `long_browse_avg_ms`: two full passes through the sample folder, exercising
  allocator reuse and repeated navigation.
- `peak_rss_bytes`: operating-system peak resident memory after the full run.
- `largest_image.preview_*`: a fresh bounded 2048-pixel preview decode for the
  largest image in the sample folder.

The default headless run deliberately excludes GPUI, compositor presentation,
and GPU texture upload so it can run without a display server or CI desktop
session. Pass `--include-gui-startup` on a machine with a desktop to measure a
fresh application launch through the first decoded image layout. That mode
briefly opens Lumia for each run and exits automatically; the Node wrapper's
`wall_time_ms` additionally includes operating-system process startup and
shutdown overhead.

The sample folder should contain ordinary JPEG, PNG, and WebP files plus at
least one image large enough to enter the progressive path. A small folder is
useful for smoke testing, but long-browse comparisons need at least 100 images.
