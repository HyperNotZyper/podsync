//! Cover Check on a fake iPod: statuses, transitions after a fix, the report text.

mod common;

use common::*;
use jpeg_encoder::{ColorType, Encoder, SamplingFactor};
use podsync_core::cache::ScanCache;
use podsync_core::cover::Profile;
use podsync_core::covercheck::{report, scan_covers, CoverScan, CoverStatus};
use podsync_core::coverfix::{apply_cover_fixes, plan_cover_fixes, CoverRequest};
use podsync_core::coverstate::CoverState;
use podsync_core::folderlog;
use podsync_core::library::{scan_ipod, Library};
use std::path::Path;
use std::sync::atomic::AtomicBool;

fn jpeg(w: u16, h: u16, sampling: SamplingFactor) -> Vec<u8> {
    let pixels: Vec<u8> = (0..w as usize * h as usize * 3)
        .map(|i| ((i * 7) % 251) as u8)
        .collect();
    let mut out = Vec::new();
    let mut enc = Encoder::new(&mut out, 85);
    enc.set_sampling_factor(sampling);
    enc.encode(&pixels, w, h, ColorType::Rgb).unwrap();
    out
}

fn album(root: &Path, name: &str, cover: Option<Vec<u8>>) {
    let dir = root.join("Music").join(name);
    cd_flac(
        &dir.join("01 One.flac"),
        Tags {
            title: "One",
            artist: "Artist",
            album: Some(name),
            album_artist: Some("Artist"),
            track: 1,
            ..Default::default()
        },
    );
    if let Some(bytes) = cover {
        std::fs::write(dir.join("cover.jpg"), bytes).unwrap();
    }
}

fn scan(root: &Path) -> Library {
    scan_ipod(root, &mut ScanCache::default(), &mut |_| {})
}

fn check(root: &Path, state: &CoverState) -> CoverScan {
    let lib = scan(root);
    let log = folderlog::read(root);
    scan_covers(
        &lib,
        state,
        &log,
        &|f| f.to_string(),
        &AtomicBool::new(false),
        &mut |_, _| {},
    )
}

fn status(scan: &CoverScan, name: &str) -> CoverStatus {
    scan.rows.iter().find(|r| r.album == name).unwrap().status
}

fn fixture(root: &Path) {
    album(root, "Good", Some(jpeg(320, 320, SamplingFactor::R_4_2_0)));
    album(root, "Wide", Some(jpeg(320, 320, SamplingFactor::R_4_4_4)));
    album(root, "None", None);
    album(root, "Broken", Some(b"not a jpeg".to_vec()));
}

#[test]
fn statuses_follow_the_files() {
    let dir = tempfile::tempdir().unwrap();
    let ipod = fake_ipod(dir.path());
    fixture(&ipod);
    let scan = check(&ipod, &CoverState::default());
    assert_eq!(status(&scan, "Good"), CoverStatus::Ok);
    assert_eq!(status(&scan, "Wide"), CoverStatus::NeedsFix);
    assert_eq!(status(&scan, "None"), CoverStatus::NoCover);
    assert_eq!(status(&scan, "Broken"), CoverStatus::Unreadable);
    assert_eq!(
        scan.summary,
        "4 covers: 1 OK, 1 needs fixing, 1 without a cover file, 1 unreadable"
    );
    let wide = scan.rows.iter().find(|r| r.album == "Wide").unwrap();
    assert_eq!(wide.facts.as_ref().unwrap().sampling, "1x1,1x1,1x1");
    assert_eq!(wide.reasons, ["4:4:4 chroma"]);
}

#[test]
fn a_cover_in_the_log_is_rejected_even_when_it_meets_the_requirements() {
    let dir = tempfile::tempdir().unwrap();
    let ipod = fake_ipod(dir.path());
    fixture(&ipod);
    std::fs::create_dir_all(ipod.join("Reprise")).unwrap();
    std::fs::write(
        ipod.join("Reprise/FolderSync.log"),
        "artwork unsupported or invalid image | /Music/Good/cover.jpg\nto_parse=4\nresult=0 wrote=1 verified=1\n",
    )
    .unwrap();
    let scan = check(&ipod, &CoverState::default());
    assert_eq!(status(&scan, "Good"), CoverStatus::Rejected);
    assert!(scan.summary.contains("1 rejected by the iPod"));
}

#[test]
fn needs_fix_then_waiting_then_not_rejected_and_a_rejection_leads_to_profile_b() {
    let dir = tempfile::tempdir().unwrap();
    let ipod = fake_ipod(dir.path());
    album(&ipod, "Wide", Some(jpeg(320, 320, SamplingFactor::R_4_4_4)));
    let mut state = CoverState::default();
    assert_eq!(status(&check(&ipod, &state), "Wide"), CoverStatus::NeedsFix);

    // Fix with profile A.
    let lib = scan(&ipod);
    let id = lib.albums[0].id.clone();
    let plan = plan_cover_fixes(
        &lib,
        None,
        &[CoverRequest {
            album_id: id,
            profile: Profile::A,
            rewrite: false,
            force: false,
        }],
    );
    let report_ = apply_cover_fixes(
        &plan,
        &dir.path().join("backups"),
        None,
        &AtomicBool::new(false),
        &mut |_| {},
        &mut |_, _, _| {},
    );
    for (folder, profile) in &report_.written {
        state.wrote(folder, *profile);
    }
    assert_eq!(
        status(&check(&ipod, &state), "Wide"),
        CoverStatus::Waiting,
        "waits for the iPod"
    );

    // The user ran the import; the log does not list the cover.
    std::fs::create_dir_all(ipod.join("Reprise")).unwrap();
    std::fs::write(
        ipod.join("Reprise/FolderSync.log"),
        "to_parse=1\nresult=0 wrote=1 verified=1\n",
    )
    .unwrap();
    state.checked();
    let scan_ok = check(&ipod, &state);
    assert_eq!(status(&scan_ok, "Wide"), CoverStatus::NotRejected);
    assert_eq!(
        CoverStatus::NotRejected.label(),
        "Not rejected in the last Folder Sync run"
    );

    // The next run rejects it: Rejected, and the next profile is B.
    std::fs::write(
        ipod.join("Reprise/FolderSync.log"),
        "artwork unsupported or invalid image | /Music/Wide/cover.jpg\nto_parse=1\nresult=0\n",
    )
    .unwrap();
    assert_eq!(status(&check(&ipod, &state), "Wide"), CoverStatus::Rejected);
    assert_eq!(state.next_profile("Wide", true), Profile::B);
}

#[test]
fn marked_as_wrong_is_kept_in_the_state_file_only() {
    let dir = tempfile::tempdir().unwrap();
    let ipod = fake_ipod(dir.path());
    album(&ipod, "Good", Some(jpeg(320, 320, SamplingFactor::R_4_2_0)));
    let before = snapshot(&ipod);
    let file = dir.path().join("covers.json");
    let mut state = CoverState::default();
    state.mark_wrong("Good", true);
    state.save(&file).unwrap();
    let state = CoverState::load(&file);
    assert_eq!(
        status(&check(&ipod, &state), "Good"),
        CoverStatus::MarkedWrong
    );
    assert_eq!(
        snapshot(&ipod),
        before,
        "scanning and marking leave the iPod alone"
    );
}

#[test]
fn the_report_has_ipod_relative_paths_and_the_facts_only() {
    let dir = tempfile::tempdir().unwrap();
    let ipod = fake_ipod(dir.path());
    fixture(&ipod);
    std::fs::create_dir_all(ipod.join("Reprise")).unwrap();
    std::fs::write(
        ipod.join("Reprise/FolderSync.log"),
        "artwork unsupported or invalid image | /Music/Wide/cover.jpg\nto_parse=4\nresult=0\n",
    )
    .unwrap();
    let scan = check(&ipod, &CoverState::default());
    let text = report(&scan, &folderlog::read(&ipod));
    assert!(text.contains("[Wide] Rejected by iPod"), "{text}");
    assert!(
        text.contains("/Music/Wide/cover.jpg (JPEG 320\u{d7}320, baseline, sampling 1x1,1x1,1x1"),
        "{text}"
    );
    assert!(
        text.contains("log: artwork unsupported or invalid image | /Music/Wide/cover.jpg"),
        "{text}"
    );
    let root = dir.path().to_string_lossy().to_string();
    assert!(!text.contains(&root), "no absolute paths: {text}");
    assert!(!text.contains("/home/"), "{text}");
}

#[test]
fn a_cancelled_scan_returns_what_it_has() {
    let dir = tempfile::tempdir().unwrap();
    let ipod = fake_ipod(dir.path());
    fixture(&ipod);
    let lib = scan(&ipod);
    let cancel = AtomicBool::new(false);
    let scan = scan_covers(
        &lib,
        &CoverState::default(),
        &folderlog::read(&ipod),
        &|f| f.to_string(),
        &cancel,
        &mut |done, _| {
            if done == 1 {
                cancel.store(true, std::sync::atomic::Ordering::Relaxed)
            }
        },
    );
    assert!(scan.cancelled);
    assert_eq!(scan.rows.len(), 2);
}
