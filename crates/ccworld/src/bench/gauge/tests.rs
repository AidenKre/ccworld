//! Tests for the process gauge, over made-up readings and a made-up `/proc` tree.

use std::fs;

use super::*;
use crate::testutil::TempDir;

#[test]
fn cpu_share_is_the_time_used_over_the_time_passed_rounded_up() {
    // 600 ms of CPU in 60 s is 1% of a core.
    assert_eq!(share_x100(1_000_000, 1_600_000, 0, 60_000_000), 100);
    assert_eq!(share_x100(0, 600_001, 0, 60_000_000), 101);
    // What the bench's own writer took is left out.
    assert_eq!(share_x100(0, 900_000, 300_000, 60_000_000), 100);
    assert_eq!(share_x100(5, 0, 0, 1_000), 0);
    assert_eq!(share_x100(0, 0, 0, 0), 0);
}

#[test]
fn the_tools_total_is_read_in_bytes() {
    let out = "zsh [1]: 64-bit    Footprint: 2638256 B\n\nAuxiliary data:\n    \
               phys_footprint: 2638256 B\n    phys_footprint_peak: 9999999 B\n";
    assert_eq!(parse_tool(out), Some(2_638_256));
    assert_eq!(parse_tool("phys_footprint: 2 KB\n"), None);
    assert_eq!(parse_tool("nothing here"), None);
}

#[test]
fn on_linux_the_footprint_is_anonymous_memory_resident_or_swapped() {
    let status = "VmRSS:\t 900 kB\nRssAnon:\t 100 kB\nRssFile:\t 800 kB\nVmSwap:\t 20 kB\n";
    assert_eq!(parse_status(status), Some(120 * 1024));
    assert_eq!(parse_status("RssAnon: 100 kB\n"), None);
}

#[test]
fn the_median_of_an_even_number_is_between_the_middle_two() {
    let got = held(&mut [40, 10, 30, 20]).unwrap();
    assert_eq!(
        (got.mean, got.median, got.p99, got.samples),
        (25, 25, 40, 4)
    );
    assert_eq!(held(&mut [7, 100, 9]).unwrap().median, 9);
    assert_eq!(held(&mut []), None);
}

#[test]
fn the_source_is_proc_where_there_is_one_and_the_tool_elsewhere() {
    let tool = Some(PathBuf::from("/x/footprint"));
    assert_eq!(
        Footprint::system(true, tool.clone()),
        Some(Footprint::Status(PathBuf::from("/proc/self/status")))
    );
    assert_eq!(
        Footprint::system(false, tool),
        Some(Footprint::Tool(PathBuf::from("/x/footprint")))
    );
    assert_eq!(Footprint::system(false, None), None);
}

/// Writes the `/proc` files of a process that used `ticks` of CPU and holds `kb`.
fn write_proc(root: &Path, ticks: u64, kb: u64) {
    fs::create_dir_all(root.join("self")).unwrap();
    let stat = format!("1 (x) R 0 0 0 0 0 0 0 0 0 0 {ticks} 0 0 0\n");
    fs::write(root.join("self/stat"), stat).unwrap();
    let status = format!("VmRSS: {kb} kB\nRssAnon: {kb} kB\nVmSwap: 0 kB\n");
    fs::write(root.join("self/status"), status).unwrap();
}

#[test]
fn a_gauge_tells_cpu_resident_memory_and_footprint_of_a_run() {
    let dir = TempDir::new("gauge");
    let root = dir.path();
    write_proc(root, 10, 1_000);
    let footprint = Footprint::Status(root.join("self/status"));
    let mut gauge = Gauge::start(Some(Reader::proc(root)), Some(footprint));
    write_proc(root, 20, 3_000);
    gauge.sample(1);
    write_proc(root, 60, 2_000);
    // Half a second of CPU in ten, of which 100 ms were not the process's.
    let used = gauge.finish(10_000_000, 100_000);
    assert_eq!(used.cpu_x100, Some(400));
    assert_eq!(used.rss_end, Some(2_000 * 1024));
    assert_eq!(used.rss_max, Some(3_000 * 1024));
    let held = used.footprint.unwrap();
    assert_eq!((held.samples, held.mean), (2, 2_500 * 1024));
}

#[test]
fn with_no_source_a_gauge_says_nothing() {
    let mut gauge = Gauge::start(None, None);
    gauge.sample(1);
    assert_eq!(gauge.finish(1_000, 0), Used::default());
}
