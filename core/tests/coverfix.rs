//! Fix covers and Rewrite cover: pictures from the music folder, Undo, checks after writing.

mod common;

use common::*;
use jpeg_encoder::{ColorType, Encoder, SamplingFactor};
use podsync_core::cache::ScanCache;
use podsync_core::cover::{cover_reasons, inspect_jpeg, shows_well, Profile};
use podsync_core::coverfix::{apply_cover_fixes, plan_cover_fixes, CoverRequest};
use podsync_core::library::{scan_ipod, scan_source, Library};
use podsync_core::tags;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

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

fn album(root: &Path, name: &str, artist: &str, cover: Option<Vec<u8>>) {
    let dir = root.join("Music").join(name);
    cd_flac(
        &dir.join("01 One.flac"),
        Tags {
            title: "One",
            artist,
            album: Some(name),
            album_artist: Some(artist),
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

fn req(lib: &Library, name: &str, profile: Profile) -> CoverRequest {
    let id = lib
        .albums
        .iter()
        .find(|a| a.title == name)
        .unwrap()
        .id
        .clone();
    CoverRequest {
        album_id: id,
        profile,
        rewrite: false,
        force: false,
    }
}

fn run(
    plan: &podsync_core::coverfix::CoverPlan,
    backups: &Path,
) -> podsync_core::coverfix::CoverReport {
    apply_cover_fixes(
        plan,
        backups,
        None,
        &AtomicBool::new(false),
        &mut |_| {},
        &mut |_, _, _| {},
    )
}

#[test]
fn a_bad_cover_is_made_again_from_the_music_folder_and_undo_puts_the_old_one_back() {
    let dir = tempfile::tempdir().unwrap();
    let ipod = fake_ipod(dir.path());
    let bad = jpeg(320, 320, SamplingFactor::R_4_4_4);
    album(&ipod, "Manners", "Artist", Some(bad.clone()));
    // The music folder has the original picture, not square.
    let music = dir.path().join("music");
    cd_flac(
        &music.join("Manners/01 One.flac"),
        Tags {
            title: "One",
            artist: "Artist",
            album: Some("Manners"),
            album_artist: Some("Artist"),
            track: 1,
            ..Default::default()
        },
    );
    std::fs::write(
        music.join("Manners/cover.jpg"),
        jpeg(600, 400, SamplingFactor::R_4_2_0),
    )
    .unwrap();
    let music_before = snapshot(&music);

    let on_ipod = scan(&ipod);
    let source = scan_source(&music, &mut ScanCache::default(), &mut |_| {});
    let plan = plan_cover_fixes(
        &on_ipod,
        Some(&source),
        &[req(&on_ipod, "Manners", Profile::A)],
    );
    assert_eq!(plan.items.len(), 1, "{:?}", plan.skipped);
    let item = &plan.items[0];
    assert_eq!(item.reasons, ["4:4:4 chroma"]);
    assert_eq!(item.source, "cover.jpg in your music folder");
    assert!(
        item.change.contains("600\u{d7}400")
            && item
                .change
                .contains("cropped around the centre to 400\u{d7}400"),
        "{}",
        item.change
    );
    assert_eq!(item.replaces.as_deref(), Some("cover.jpg"));
    assert_eq!(
        std::fs::read(ipod.join("Music/Manners/cover.jpg")).unwrap(),
        bad,
        "planning writes nothing"
    );

    let backups = dir.path().join("backups");
    let report = run(&plan, &backups);
    assert_eq!(
        (report.done, report.errors.len()),
        (1, 0),
        "{:?}",
        report.errors
    );
    let written = std::fs::read(ipod.join("Music/Manners/cover.jpg")).unwrap();
    assert!(shows_well(&written), "{:?}", cover_reasons(&written));
    let facts = inspect_jpeg(&written).unwrap();
    assert_eq!(
        (facts.width, facts.height, facts.sampling_text().as_str()),
        (320, 320, "2x2,1x1,1x1")
    );
    assert_eq!(
        snapshot(&music),
        music_before,
        "the original is never touched"
    );
    assert!(
        plan_cover_fixes(
            &scan(&ipod),
            Some(&source),
            &[req(&on_ipod, "Manners", Profile::A)]
        )
        .items
        .is_empty(),
        "nothing left to fix"
    );

    // Undo puts the old file back, byte for byte.
    let backup = report.backup.unwrap();
    assert!(backup.description.contains("Manners"));
    tags::undo(&backups, &backup.id).unwrap();
    assert_eq!(
        std::fs::read(ipod.join("Music/Manners/cover.jpg")).unwrap(),
        bad
    );
}

#[test]
fn without_a_picture_in_the_music_folder_the_cover_on_the_ipod_is_used() {
    let dir = tempfile::tempdir().unwrap();
    let ipod = fake_ipod(dir.path());
    album(
        &ipod,
        "Solo",
        "Artist",
        Some(jpeg(500, 500, SamplingFactor::R_4_4_4)),
    );
    album(&ipod, "Empty", "Artist", None);
    let on_ipod = scan(&ipod);
    let plan = plan_cover_fixes(
        &on_ipod,
        None,
        &[
            req(&on_ipod, "Solo", Profile::A),
            req(&on_ipod, "Empty", Profile::A),
        ],
    );
    assert_eq!(plan.items.len(), 1);
    assert_eq!(plan.items[0].source, "cover.jpg on the iPod");
    assert!(
        plan.skipped[0].contains("Empty") && plan.skipped[0].contains("no picture found"),
        "{:?}",
        plan.skipped
    );
    let report = run(&plan, &dir.path().join("b"));
    assert_eq!(report.done, 1);
    assert!(shows_well(
        &std::fs::read(ipod.join("Music/Solo/cover.jpg")).unwrap()
    ));
}

#[test]
fn a_cover_that_is_fine_is_not_touched_unless_forced_and_profile_b_differs() {
    let dir = tempfile::tempdir().unwrap();
    let ipod = fake_ipod(dir.path());
    let (good, _) =
        podsync_core::cover::make_cover(&png(400, 400, [9, 99, 199]), Profile::A).unwrap();
    album(&ipod, "Fine", "Artist", Some(good.clone()));
    let on_ipod = scan(&ipod);
    let plain = plan_cover_fixes(&on_ipod, None, &[req(&on_ipod, "Fine", Profile::A)]);
    assert!(
        plain.items.is_empty() && plain.skipped[0].contains("already meets"),
        "{:?}",
        plain.skipped
    );

    let mut forced = req(&on_ipod, "Fine", Profile::B);
    forced.force = true;
    let plan = plan_cover_fixes(&on_ipod, None, &[forced]);
    assert_eq!(plan.items.len(), 1);
    let report = run(&plan, &dir.path().join("b"));
    assert_eq!(report.written, vec![("Fine".to_string(), Profile::B)]);
    let now = std::fs::read(ipod.join("Music/Fine/cover.jpg")).unwrap();
    assert!(shows_well(&now));
    assert_ne!(now, good, "profile B uses optimized tables");
}

#[test]
fn rewrite_writes_the_same_file_with_a_new_modification_time() {
    let dir = tempfile::tempdir().unwrap();
    let ipod = fake_ipod(dir.path());
    let (good, _) = podsync_core::cover::make_cover(&png(320, 320, [1, 2, 3]), Profile::A).unwrap();
    album(&ipod, "Fine", "Artist", Some(good.clone()));
    let cover = ipod.join("Music/Fine/cover.jpg");
    let old_time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(946_684_800);
    std::fs::File::options()
        .write(true)
        .open(&cover)
        .unwrap()
        .set_modified(old_time)
        .unwrap();
    let on_ipod = scan(&ipod);
    let mut request = req(&on_ipod, "Fine", Profile::A);
    request.rewrite = true;
    let plan = plan_cover_fixes(&on_ipod, None, &[request.clone()]);
    assert_eq!(
        plan.items[0].change,
        "written again with a new modification time"
    );
    let report = run(&plan, &dir.path().join("b"));
    assert_eq!(report.done, 1);
    assert_eq!(std::fs::read(&cover).unwrap(), good, "the same bytes");
    let modified = std::fs::metadata(&cover).unwrap().modified().unwrap();
    assert!(
        modified > old_time + std::time::Duration::from_secs(86_400 * 365),
        "the modification time is new"
    );

    // A cover that breaks the requirements cannot be "rewritten": use Fix.
    album(
        &ipod,
        "Bad",
        "Artist",
        Some(jpeg(320, 320, SamplingFactor::R_4_4_4)),
    );
    let again = scan(&ipod);
    let mut bad = req(&again, "Bad", Profile::A);
    bad.rewrite = true;
    let plan = plan_cover_fixes(&again, None, &[bad]);
    assert!(
        plan.items.is_empty() && plan.skipped[0].contains("use Fix"),
        "{:?}",
        plan.skipped
    );
}

#[test]
fn a_png_cover_is_replaced_by_cover_jpg_and_undo_brings_it_back() {
    let dir = tempfile::tempdir().unwrap();
    let ipod = fake_ipod(dir.path());
    album(&ipod, "Pic", "Artist", None);
    let png_bytes = png(500, 500, [200, 10, 10]);
    std::fs::write(ipod.join("Music/Pic/cover.png"), &png_bytes).unwrap();
    let on_ipod = scan(&ipod);
    let plan = plan_cover_fixes(&on_ipod, None, &[req(&on_ipod, "Pic", Profile::A)]);
    assert_eq!(plan.items[0].replaces.as_deref(), Some("cover.png"));
    assert_eq!(plan.items[0].rel, "/Music/Pic/cover.jpg");
    let backups = dir.path().join("b");
    let report = run(&plan, &backups);
    assert_eq!(report.done, 1, "{:?}", report.errors);
    assert!(
        ipod.join("Music/Pic/cover.jpg").exists() && !ipod.join("Music/Pic/cover.png").exists()
    );
    tags::undo(&backups, &report.backup.unwrap().id).unwrap();
    assert_eq!(
        std::fs::read(ipod.join("Music/Pic/cover.png")).unwrap(),
        png_bytes
    );
    assert!(
        !ipod.join("Music/Pic/cover.jpg").exists(),
        "the new file is removed again"
    );
}

#[test]
fn cancelling_keeps_the_finished_covers_and_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    let ipod = fake_ipod(dir.path());
    for n in ["A", "B", "C"] {
        album(
            &ipod,
            n,
            "Artist",
            Some(jpeg(320, 320, SamplingFactor::R_4_4_4)),
        );
    }
    let on_ipod = scan(&ipod);
    let requests: Vec<_> = ["A", "B", "C"]
        .iter()
        .map(|n| req(&on_ipod, n, Profile::A))
        .collect();
    let plan = plan_cover_fixes(&on_ipod, None, &requests);
    assert_eq!(plan.items.len(), 3);
    let cancel = AtomicBool::new(false);
    let backups = dir.path().join("b");
    let report = apply_cover_fixes(
        &plan,
        &backups,
        None,
        &cancel,
        &mut |_| {},
        &mut |i, _, _| {
            if i == 1 {
                cancel.store(true, Ordering::Relaxed);
            }
        },
    );
    assert_eq!((report.done, report.cancelled), (1, true));
    let ok: Vec<PathBuf> = ["A", "B", "C"]
        .iter()
        .map(|n| ipod.join("Music").join(n).join("cover.jpg"))
        .collect();
    assert!(shows_well(&std::fs::read(&ok[0]).unwrap()));
    assert!(
        !shows_well(&std::fs::read(&ok[1]).unwrap())
            && !shows_well(&std::fs::read(&ok[2]).unwrap())
    );
    assert_eq!(report.backup.unwrap().files.len(), 1);
}
