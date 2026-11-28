use super::*;
use std::io::{Cursor, Write};

fn zip_with(name: &str) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file(name, zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(b"fixture").unwrap();
    zip.finish().unwrap().into_inner()
}

#[test]
fn require_matching_sha256() {
    let digest = "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    upstream::verify(Some(digest), b"abc").unwrap();
    assert!(upstream::verify(None, b"abc").is_err());
    assert!(upstream::verify(Some(digest), b"abd").is_err());
}

#[test]
fn archive_cannot_pick_destination() {
    let root = tempfile::tempdir().unwrap();
    let stage = tempfile::tempdir_in(root.path()).unwrap();
    assert!(archive::unpack(
        &zip_with("../mihomo.exe"),
        "official.zip",
        &stage.path().join(EXE)
    )
    .is_err());
    assert!(!root.path().join("mihomo.exe").exists());
    archive::unpack(
        &zip_with("mihomo-windows-amd64-v3.exe"),
        "official.zip",
        &stage.path().join("good"),
    )
    .unwrap();
    assert_eq!(fs::read(stage.path().join("good")).unwrap(), b"fixture");
}

#[test]
fn bad_candidate_does_not_replace_previous_install() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    let good = tempfile::tempdir_in(root).unwrap();
    fs::write(good.path().join(EXE), b"previous installation").unwrap();
    activate(root, good, None).unwrap();
    let installed = receipt(root).unwrap().unwrap().binary(root);
    let bad = tempfile::tempdir_in(root).unwrap();
    assert!(archive::unpack(b"corrupt", "broken.gz", &bad.path().join(EXE)).is_err());
    assert_eq!(fs::read(installed).unwrap(), b"previous installation");
    assert_eq!(status(root).unwrap()["installed"], true);
    remove(root).unwrap();
    remove(root).unwrap();
    assert_eq!(status(root).unwrap()["installed"], false);
}

#[tokio::test]
#[ignore = "downloads the official binary into a temporary directory"]
async fn live_component_install() {
    let root = tempfile::tempdir().unwrap();
    upstream::install(root.path()).await.unwrap();
    let state = status(root.path()).unwrap();
    assert_eq!(state["installed"], true);
    assert_eq!(state["version"], tag());
    remove(root.path()).unwrap();
    assert_eq!(status(root.path()).unwrap()["installed"], false);
}
