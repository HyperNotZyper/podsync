//! The Device checks and their fixes on a fake iPod.

mod common;

use common::*;
use lofty::picture::PictureType;
use podsync_core::artwork::{
    artwork_db_state, blank_artwork_db, rename_artwork_db, ArtworkDbState,
};
use podsync_core::cache::ScanCache;
use podsync_core::checks::{run_checks, CheckStatus};
use podsync_core::device::inspect;
use podsync_core::fixes::{
    apply_moves, plan_missing_covers, plan_sort_loose, remove_album, write_covers,
};
use podsync_core::library::{scan_ipod, Library};
use std::path::Path;

fn scan(root: &Path) -> Library {
    scan_ipod(root, &mut ScanCache::default(), &mut |_| {})
}

fn status(root: &Path, id: &str) -> CheckStatus {
    run_checks(root, &scan(root), None)
        .into_iter()
        .find(|c| c.id == id)
        .unwrap()
        .status
}

#[test]
fn healthy_ipod_passes_every_check() {
    let dir = tempfile::tempdir().unwrap();
    let root = fake_ipod(dir.path());
    let info = inspect(&root, None).unwrap();
    assert_eq!(info.name, "IPOD");
    assert!(info.capacity > 0 && info.free > 0);
    let checks = run_checks(&root, &scan(&root), None);
    assert_eq!(checks.len(), 9);
    assert!(
        checks.iter().all(|c| c.status == CheckStatus::Ok),
        "{checks:#?}"
    );
}

#[test]
fn missing_extensions_point_to_the_installer() {
    let dir = tempfile::tempdir().unwrap();
    let root = fake_ipod(dir.path());
    std::fs::remove_file(root.join("Reprise/Extensions/flac.rvx")).unwrap();
    // Without FLAC music the FLAC extension is not needed.
    let ext = run_checks(&root, &scan(&root), None).remove(0);
    assert_eq!(ext.status, CheckStatus::Ok, "{ext:#?}");
    cd_flac(
        &root.join("Music/One/a.flac"),
        Tags {
            title: "A",
            artist: "X",
            album: Some("One"),
            ..Default::default()
        },
    );
    let checks = run_checks(&root, &scan(&root), None);
    let ext = &checks[0];
    assert_eq!(ext.status, CheckStatus::Warning);
    assert_eq!(ext.summary, "Missing: FLAC (1 song on this iPod).");
    assert!(ext.detail.contains("RepriseOS Installer"));
    assert!(
        ext.items
            .iter()
            .any(|i| i.contains("FLAC: not found") && i.contains("0:00")),
        "{:?}",
        ext.items
    );
    assert!(ext.fix.is_none());
}

#[test]
fn sorts_loose_files_into_album_folders() {
    let dir = tempfile::tempdir().unwrap();
    let root = fake_ipod(dir.path());
    let music = root.join("Music");
    cd_flac(
        &music.join("a.flac"),
        Tags {
            title: "A",
            artist: "X",
            album: Some("One"),
            ..Default::default()
        },
    );
    cd_flac(
        &music.join("b.flac"),
        Tags {
            title: "B",
            artist: "X",
            album: Some("Two: Live"),
            ..Default::default()
        },
    );
    cd_flac(
        &music.join("c.flac"),
        Tags {
            title: "C",
            artist: "X",
            ..Default::default()
        },
    );
    assert_eq!(status(&root, "loose"), CheckStatus::Warning);
    let before = snapshot(&root);
    let moves = plan_sort_loose(&root, &scan(&root));
    assert_eq!(snapshot(&root), before, "the preview writes nothing");
    assert_eq!(moves.len(), 3);
    let (done, errors) = apply_moves(&moves);
    assert_eq!((done, errors.len()), (3, 0));
    assert!(music.join("One/a.flac").is_file());
    assert!(music.join("Two_ Live/b.flac").is_file());
    assert!(music.join("Unknown Album/c.flac").is_file());
    assert_eq!(status(&root, "loose"), CheckStatus::Ok);
}

#[test]
fn makes_missing_covers_from_embedded_art() {
    let dir = tempfile::tempdir().unwrap();
    let root = fake_ipod(dir.path());
    let folder = root.join("Music/Album");
    cd_flac(
        &folder.join("1.flac"),
        Tags {
            title: "1",
            artist: "A",
            album: Some("Album"),
            pictures: vec![(PictureType::CoverFront, progressive_jpeg(700, 700))],
            ..Default::default()
        },
    );
    assert_eq!(status(&root, "covers"), CheckStatus::Warning);
    let covers = plan_missing_covers(&scan(&root));
    assert_eq!(covers.len(), 1);
    assert_eq!(write_covers(&covers), (1, vec![]));
    let facts =
        podsync_core::cover::inspect_jpeg(&std::fs::read(folder.join("cover.jpg")).unwrap())
            .unwrap();
    assert!(facts.ipod_safe() && facts.is_420());
    assert_eq!(status(&root, "covers"), CheckStatus::Ok);
    // Running it again writes nothing new.
    assert!(plan_missing_covers(&scan(&root)).is_empty());
}

#[test]
fn a_progressive_cover_is_reported_with_reasons_and_fixed_with_undo() {
    let dir = tempfile::tempdir().unwrap();
    let root = fake_ipod(dir.path());
    let folder = root.join("Music/Album");
    cd_flac(
        &folder.join("1.flac"),
        Tags {
            title: "1",
            artist: "A",
            album: Some("Album"),
            ..Default::default()
        },
    );
    let original = progressive_jpeg(1200, 1200);
    std::fs::write(folder.join("folder.jpg"), &original).unwrap();
    assert_eq!(status(&root, "cover-format"), CheckStatus::Warning);
    let check = run_checks(&root, &scan(&root), None)
        .into_iter()
        .find(|c| c.id == "cover-format")
        .unwrap();
    assert!(
        check.items[0].contains("/Music/Album/folder.jpg: progressive, not 320"),
        "{:?}",
        check.items
    );
    assert_eq!(check.fix.unwrap().action, "open-cover-check");

    let lib = scan(&root);
    let request = podsync_core::coverfix::CoverRequest {
        album_id: lib.albums[0].id.clone(),
        profile: podsync_core::cover::Profile::A,
        rewrite: false,
        force: false,
    };
    let plan = podsync_core::coverfix::plan_cover_fixes(&lib, None, &[request]);
    let backups = dir.path().join("backups");
    let report = podsync_core::coverfix::apply_cover_fixes(
        &plan,
        &backups,
        None,
        &std::sync::atomic::AtomicBool::new(false),
        &mut |_| {},
        &mut |_, _, _| {},
    );
    assert_eq!(report.done, 1, "{:?}", report.errors);
    // Written in place under the old name, so it still wins in Folder Sync's order.
    assert!(podsync_core::cover::shows_well(
        &std::fs::read(folder.join("folder.jpg")).unwrap()
    ));
    assert_eq!(status(&root, "cover-format"), CheckStatus::Ok);
    podsync_core::tags::undo(&backups, &report.backup.unwrap().id).unwrap();
    assert_eq!(std::fs::read(folder.join("folder.jpg")).unwrap(), original);
}

#[test]
fn artwork_db_check_and_rename() {
    let dir = tempfile::tempdir().unwrap();
    let root = fake_ipod(dir.path());
    let art = root.join("iPod_Control/Artwork");
    std::fs::create_dir_all(&art).unwrap();
    std::fs::write(art.join("ArtworkDB"), blank_artwork_db()).unwrap();
    assert_eq!(artwork_db_state(&root), ArtworkDbState::Supported);
    assert_eq!(status(&root, "artworkdb"), CheckStatus::Ok);

    let mut foreign = blank_artwork_db();
    foreign[20] = 4;
    std::fs::write(art.join("ArtworkDB"), &foreign).unwrap();
    let checks = run_checks(&root, &scan(&root), None);
    let check = checks.iter().find(|c| c.id == "artworkdb").unwrap();
    assert_eq!(check.status, CheckStatus::Warning);
    assert!(check
        .fix
        .as_ref()
        .unwrap()
        .confirm
        .as_ref()
        .unwrap()
        .contains("iTunes"));
    rename_artwork_db(&root).unwrap();
    assert_eq!(std::fs::read(art.join("ArtworkDB.bak")).unwrap(), foreign);
    assert_eq!(status(&root, "artworkdb"), CheckStatus::Ok);
}

#[test]
fn reports_foreign_music_in_ipod_control_without_touching_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = fake_ipod(dir.path());
    let f = root.join("iPod_Control/Music/F00");
    std::fs::create_dir_all(&f).unwrap();
    std::fs::write(f.join("Hand copied.mp3"), b"x").unwrap();
    let before = snapshot(&root);
    assert_eq!(status(&root, "itunes"), CheckStatus::Info);
    assert_eq!(snapshot(&root), before);
}

#[test]
fn removing_an_album_only_touches_its_folder() {
    let dir = tempfile::tempdir().unwrap();
    let root = fake_ipod(dir.path());
    let folder = root.join("Music/Album");
    cd_flac(
        &folder.join("1.flac"),
        Tags {
            title: "1",
            artist: "A",
            album: Some("Album"),
            ..Default::default()
        },
    );
    std::fs::write(folder.join("cover.jpg"), b"jpg").unwrap();
    cd_flac(
        &root.join("Music/Keep/2.flac"),
        Tags {
            title: "2",
            artist: "B",
            album: Some("Keep"),
            ..Default::default()
        },
    );
    let lib = scan(&root);
    let album = lib.albums.iter().find(|a| a.title == "Album").unwrap();
    assert_eq!(remove_album(&root, album).unwrap(), 1);
    assert!(!folder.exists());
    assert!(root.join("Music/Keep/2.flac").is_file());
}

#[test]
fn the_ipod_tells_its_model_id_and_extensions() {
    let dir = tempfile::tempdir().unwrap();
    let root = fake_ipod(dir.path());
    std::fs::write(
        root.join("iPod_Control/Device/SysInfo"),
        "ModelNumStr: xMB565\npszSerialNumber: 8L8TEST\nFirewireGuid: 0x000a270012345678\n",
    )
    .unwrap();
    let info = inspect(&root, None).unwrap();
    assert_eq!(info.model.as_deref(), Some("xMB565"));
    assert_eq!(info.model_name.as_deref(), Some("iPod classic 120 GB"));
    assert_eq!(info.id, "fw:000A270012345678");
    assert!(info.reprise);
    assert_eq!(info.extensions, ["codec", "flac", "foldersync"]);
    // Without a GUID the id falls back to the path (a hand-chosen folder has no volume).
    std::fs::remove_file(root.join("iPod_Control/Device/SysInfo")).unwrap();
    assert!(inspect(&root, None).unwrap().id.starts_with("path:"));
}
