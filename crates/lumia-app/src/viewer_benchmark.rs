use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use lumia_core::{
    decode_large_image_preview, load_decoded_image_from_path_with_policy, DecodeCancellation,
    DecodePolicy, FolderNavigation, ImageDocument, ImageSort, LargeImagePolicy, SortDirection,
};
use serde::Serialize;

const DISPLAY_PREVIEW_EDGE: u32 = 2048;
const CONTINUOUS_SAMPLE_LIMIT: usize = 40;
const LONG_BROWSE_PASSES: usize = 2;

#[derive(Debug, Serialize)]
struct BenchmarkReport {
    schema_version: u8,
    measurement_scope: &'static str,
    directory: String,
    image_count: usize,
    sampled_for_navigation: usize,
    process_startup_ms: f64,
    folder_scan_ms: f64,
    first_image_ms: f64,
    continuous_navigation_avg_ms: f64,
    long_browse_avg_ms: f64,
    long_browse_images: usize,
    largest_image: Option<LargestImageMetrics>,
    peak_rss_bytes: Option<u64>,
}

#[derive(Debug, Serialize)]
struct LargestImageMetrics {
    path: String,
    width: u32,
    height: u32,
    preview_ms: f64,
    preview_bytes: usize,
}

pub(crate) fn run(directory: &Path, process_started: Instant) -> anyhow::Result<()> {
    if !directory.is_dir() {
        anyhow::bail!("benchmark directory does not exist or is not a directory");
    }
    let startup = process_started.elapsed();
    let scan_started = Instant::now();
    let catalog =
        FolderNavigation::scan_directory(directory, ImageSort::Name, SortDirection::Ascending)?;
    let scan = scan_started.elapsed();
    let candidates = catalog
        .paths()
        .iter()
        .filter(|path| is_headless_candidate(path))
        .cloned()
        .collect::<Vec<_>>();
    if candidates.is_empty() {
        anyhow::bail!("benchmark directory contains no common static images");
    }

    let cancellation = DecodeCancellation::default();
    let first_started = Instant::now();
    let first = decode_display_image(&candidates[0], &cancellation)?;
    let first_elapsed = first_started.elapsed();
    let mut largest = LargestImage {
        path: candidates[0].clone(),
        width: first.width,
        height: first.height,
    };
    drop(first);

    let navigation_paths = continuous_sample(&candidates);
    let navigation_started = Instant::now();
    let mut decoded = 0usize;
    for path in &navigation_paths {
        let decoded_image = decode_display_image(path, &cancellation)?;
        update_largest(&mut largest, path, &decoded_image);
        decoded += 1;
        drop(decoded_image);
    }
    let navigation_elapsed = average(navigation_started.elapsed(), decoded);

    let long_started = Instant::now();
    let mut long_images = 0usize;
    for _ in 0..LONG_BROWSE_PASSES {
        for path in &candidates {
            let decoded_image = decode_display_image(path, &cancellation)?;
            update_largest(&mut largest, path, &decoded_image);
            long_images += 1;
            drop(decoded_image);
        }
    }
    let long_elapsed = average(long_started.elapsed(), long_images);

    let cache_root = benchmark_cache_dir();
    let cache = cache_root.join("largest-preview");
    let large_started = Instant::now();
    let large_preview = decode_large_image_preview(
        &largest.path,
        DISPLAY_PREVIEW_EDGE,
        DISPLAY_PREVIEW_EDGE,
        &cache,
        &cancellation,
    )?;
    let large_elapsed = large_started.elapsed();
    let preview_bytes = large_preview.pixels_bgra8.len();
    drop(large_preview);
    let _ = std::fs::remove_dir_all(cache_root);

    let report = BenchmarkReport {
        schema_version: 1,
        measurement_scope: "headless scan/decode pipeline; GPU presentation is excluded",
        directory: directory.display().to_string(),
        image_count: candidates.len(),
        sampled_for_navigation: navigation_paths.len(),
        process_startup_ms: millis(startup),
        folder_scan_ms: millis(scan),
        first_image_ms: millis(first_elapsed),
        continuous_navigation_avg_ms: millis(navigation_elapsed),
        long_browse_avg_ms: millis(long_elapsed),
        long_browse_images: long_images,
        largest_image: Some(LargestImageMetrics {
            path: largest.path.display().to_string(),
            width: largest.width,
            height: largest.height,
            preview_ms: millis(large_elapsed),
            preview_bytes,
        }),
        peak_rss_bytes: peak_resident_memory_bytes(),
    };
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

struct LargestImage {
    path: PathBuf,
    width: u32,
    height: u32,
}

struct DecodedDisplayImage {
    width: u32,
    height: u32,
}

fn decode_display_image(
    path: &Path,
    cancellation: &DecodeCancellation,
) -> anyhow::Result<DecodedDisplayImage> {
    let probe = ImageDocument::probe_layout_from_path(path)?;
    if probe.animation.is_some() {
        anyhow::bail!("animated files are excluded from the static-image benchmark");
    }
    let metadata = probe
        .document
        .metadata
        .ok_or_else(|| anyhow::anyhow!("image metadata is unavailable"))?;
    if LargeImagePolicy::default().requires_tiling(metadata.width, metadata.height) {
        decode_large_image_preview(
            path,
            DISPLAY_PREVIEW_EDGE,
            DISPLAY_PREVIEW_EDGE,
            &benchmark_cache_dir(),
            cancellation,
        )?;
    } else {
        load_decoded_image_from_path_with_policy(path, DecodePolicy::default(), cancellation)?;
    }
    Ok(DecodedDisplayImage {
        width: metadata.width,
        height: metadata.height,
    })
}

fn update_largest<P: AsRef<Path>>(
    largest: &mut LargestImage,
    path: P,
    image: &DecodedDisplayImage,
) {
    if image.width.saturating_mul(image.height) > largest.width.saturating_mul(largest.height) {
        *largest = LargestImage {
            path: path.as_ref().to_path_buf(),
            width: image.width,
            height: image.height,
        };
    }
}

fn is_headless_candidate(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            matches!(
                extension.to_ascii_lowercase().as_str(),
                "jpg" | "jpeg" | "png" | "webp" | "bmp" | "tif" | "tiff" | "tga" | "ico"
            )
        })
}

fn continuous_sample(paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut sample = paths
        .iter()
        .skip(1)
        .take(CONTINUOUS_SAMPLE_LIMIT.saturating_sub(1))
        .cloned()
        .collect::<Vec<_>>();
    sample.insert(0, paths[0].clone());
    sample
}

fn average(elapsed: Duration, samples: usize) -> Duration {
    elapsed / u32::try_from(samples.max(1)).unwrap_or(u32::MAX)
}

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}

fn benchmark_cache_dir() -> PathBuf {
    std::env::temp_dir()
        .join("lumia")
        .join("benchmark-cache")
        .join(std::process::id().to_string())
}

#[cfg(target_os = "windows")]
fn peak_resident_memory_bytes() -> Option<u64> {
    use windows_sys::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    counters.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    let succeeded =
        unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) };
    (succeeded != 0).then_some(counters.PeakWorkingSetSize as u64)
}

#[cfg(target_os = "linux")]
fn peak_resident_memory_bytes() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let kib = status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))?
        .split_whitespace()
        .next()?
        .parse::<u64>()
        .ok()?;
    Some(kib.saturating_mul(1024))
}

#[cfg(target_os = "macos")]
fn peak_resident_memory_bytes() -> Option<u64> {
    let mut usage = std::mem::MaybeUninit::<libc::rusage>::zeroed();
    let result = unsafe { libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()) };
    (result == 0).then(|| unsafe { usage.assume_init() }.ru_maxrss as u64)
}

#[cfg(all(unix, not(any(target_os = "linux", target_os = "macos"))))]
fn peak_resident_memory_bytes() -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn benchmark_candidates_are_static_common_raster_formats() {
        assert!(is_headless_candidate(Path::new("photo.JPG")));
        assert!(is_headless_candidate(Path::new("scan.png")));
        assert!(!is_headless_candidate(Path::new("animation.gif")));
        assert!(!is_headless_candidate(Path::new("raw.nef")));
    }

    #[test]
    fn continuous_sample_reuses_the_cold_first_image() {
        let paths = (0..50)
            .map(|index| PathBuf::from(format!("{index}.jpg")))
            .collect::<Vec<_>>();
        let sample = continuous_sample(&paths);

        assert_eq!(sample.len(), CONTINUOUS_SAMPLE_LIMIT);
        assert_eq!(sample.first(), paths.first());
        assert_eq!(sample.last(), Some(&PathBuf::from("39.jpg")));
    }
}
