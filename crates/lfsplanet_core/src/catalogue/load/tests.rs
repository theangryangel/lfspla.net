use super::*;
use std::path::{Path, PathBuf};

fn write_definition(directory: &Path, name: &str, input: &str) -> PathBuf {
    let path = directory.join(name);
    std::fs::write(&path, input).unwrap();
    path
}

#[test]
fn bundled_track_artwork_is_explicit_and_readable() {
    let documents = files(&crate::test_support::bundled_files("tracks", "yaml")).unwrap();
    let outlines = crate::test_support::bundled_files("tracks", "svg").len();
    let tracks: usize = documents
        .iter()
        .map(|document| match &document.definition {
            CatalogueDefinition::Location(location) => location
                .tracks
                .iter()
                .filter(|track| track.outline.is_some())
                .count(),
            _ => panic!("bundled track document changed kind"),
        })
        .sum();
    assert_eq!(tracks, outlines);
    for track in insim_core::track::Track::ALL {
        assert!(documents.iter().any(|document| matches!(&document.definition,
            CatalogueDefinition::Location(location) if location.tracks.iter().any(|definition| definition.id == *track))),
            "canonical track {track} needs an explicit bundled definition");
    }
    assert!(!documents.is_empty());
}

#[test]
fn track_assets_resolve_relative_to_the_definition_and_validate_before_apply() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::create_dir(directory.path().join("images")).unwrap();
    std::fs::write(directory.path().join("images/BL1.svg"), "<svg/>").unwrap();
    let path = write_definition(
        directory.path(),
        "track.yaml",
        "kind: Location\nid: BL\nname: Blackwood\ntracks:\n  - id: BL1\n    outline: ./images/BL1.svg\n",
    );
    assert!(files(std::slice::from_ref(&path)).is_ok());
    let path = write_definition(
        directory.path(),
        "track.yaml",
        "kind: Location\nid: BL\nname: Blackwood\ntracks:\n  - id: BL1\n    image: ./images/missing.webp\n",
    );
    let error = files(&[path]).err().unwrap();
    let message = format!("{error:#}");
    assert!(message.contains("missing.webp"));
    assert!(message.contains("track.yaml"));
}

#[test]
fn bundled_standard_vehicle_artwork_is_complete_and_readable() {
    let documents = files(&crate::test_support::bundled_files("vehicles", "yaml")).unwrap();
    let expected = crate::models::vehicle::STANDARD_VEHICLES;
    assert_eq!(documents.len(), expected.len());
    for (id, _) in expected {
        assert!(documents.iter().any(|document| matches!(&document.definition, CatalogueDefinition::Vehicle(vehicle) if vehicle.id == *id && vehicle.image.is_some())));
    }
}

#[test]
fn vehicle_input_rejects_unknown_and_mod_ids_and_missing_images() {
    let directory = tempfile::tempdir().unwrap();
    for id in ["not-a-vehicle", "ABCDEF"] {
        let path = write_definition(
            directory.path(),
            "vehicle.yaml",
            &format!("kind: Vehicle\nid: {id}\n"),
        );
        let error = files(&[path]).err().unwrap();
        assert!(format!("{error:#}").contains("vehicle.yaml"));
    }
    let path = write_definition(
        directory.path(),
        "vehicle.yaml",
        "kind: Vehicle\nid: XFG\nimage: ./missing.png\n",
    );
    assert!(format!("{:#}", files(&[path]).err().unwrap()).contains("missing.png"));
    let first = write_definition(directory.path(), "first.yaml", "kind: Vehicle\nid: XFG\n");
    let second = write_definition(directory.path(), "second.yaml", "kind: Vehicle\nid: XFG\n");
    assert!(
        files(&[first, second])
            .err()
            .unwrap()
            .to_string()
            .contains("duplicate vehicle")
    );
}

#[test]
fn locations_reject_standalone_tracks_unknown_ids_and_duplicate_tracks() {
    let directory = tempfile::tempdir().unwrap();
    for input in [
        "kind: Track\nid: BL1\n",
        "kind: Location\nid: BL\nname: Blackwood\ntracks:\n  - id: UNKNOWN\n",
        "kind: Location\nid: BL\nname: Blackwood\ntracks:\n  - id: BL1\n  - id: BL1\n",
    ] {
        let path = write_definition(directory.path(), "invalid.yaml", input);
        assert!(format!("{:#}", files(&[path]).err().unwrap()).contains("invalid.yaml"));
    }
    let yaml = "kind: Location\nid: BL\nname: Blackwood\n";
    let first = write_definition(directory.path(), "first.yaml", yaml);
    let second = write_definition(directory.path(), "second.yaml", yaml);
    assert!(
        files(&[first, second])
            .err()
            .unwrap()
            .to_string()
            .contains("duplicate location")
    );
}

#[test]
fn yaml_nesting_defines_location_membership_and_tracks_remain_unique_across_locations() {
    let directory = tempfile::tempdir().unwrap();
    let first = write_definition(
        directory.path(),
        "autocross.yaml",
        "kind: Location\nid: AU\nname: Autocross\ntracks:\n  - id: AU3\n",
    );
    let second = write_definition(
        directory.path(),
        "custom.yaml",
        "kind: Location\nid: CUSTOM\nname: Custom grouping\ntracks:\n  - id: BL1\n  - id: LA1\n",
    );
    assert!(files(&[first.clone(), second.clone()]).is_ok());
    std::fs::write(
        &second,
        "kind: Location\nid: CUSTOM\nname: Custom grouping\ntracks:\n  - id: AU3\n",
    )
    .unwrap();
    let error = files(&[first, second]).err().unwrap();
    let message = format!("{error:#}");
    assert!(message.contains("duplicate track AU3"), "{message}");
    assert!(message.contains("custom.yaml"), "{message}");
}

#[test]
fn documents_require_an_explicit_kind() {
    let directory = tempfile::tempdir().unwrap();
    let path = write_definition(directory.path(), "vehicle.yaml", "id: XFG\n");
    let message = format!("{:#}", files(&[path]).err().unwrap());
    assert!(message.contains("kind"), "{message}");
    assert!(message.contains("vehicle.yaml"), "{message}");
}
