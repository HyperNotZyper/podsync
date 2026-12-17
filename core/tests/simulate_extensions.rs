//! `PODSYNC_SIMULATE_MISSING_EXTENSIONS` changes what detection reports and nothing else. It is
//! read once per process, so this test lives in a binary of its own.

mod common;

use common::*;
use podsync_core::cache::ScanCache;
use podsync_core::checks::{installed_extensions, run_checks, CheckStatus};
use podsync_core::extensions::{simulation, status, SIMULATE_ENV};
use podsync_core::library::scan_ipod;

#[test]
fn the_environment_variable_hides_extensions_from_detection_only() {
    std::env::set_var(SIMULATE_ENV, "flac, bogus");
    let dir = tempfile::tempdir().unwrap();
    let root = fake_ipod(dir.path());
    cd_flac(
        &root.join("Music/F/1.flac"),
        Tags {
            title: "1",
            artist: "F",
            album: Some("F"),
            track: 1,
            ..Default::default()
        },
    );
    let before = snapshot(&root);

    let sim = simulation();
    assert_eq!(sim.missing, vec!["flac"]);
    assert_eq!(sim.unknown, vec!["bogus"]);
    assert!(sim.warning().unwrap().contains("Valid ids"));

    assert!(!installed_extensions(&root).contains("flac"));
    let st = status(&root, sim, false, &|_| (0, 0));
    let flac = st.rows.iter().find(|r| r.id == "flac").unwrap();
    assert!(!flac.installed && flac.simulated);

    let lib = scan_ipod(&root, &mut ScanCache::default(), &mut |_| {});
    let check = run_checks(&root, &lib, None)
        .into_iter()
        .find(|c| c.id == "extensions")
        .unwrap();
    assert_eq!(check.status, CheckStatus::Warning);
    assert!(
        check.summary.contains("FLAC (1 song on this iPod)"),
        "{}",
        check.summary
    );

    assert_eq!(snapshot(&root), before, "the iPod is untouched");
    assert!(root.join("Reprise/Extensions/flac.rvx").exists());
}
