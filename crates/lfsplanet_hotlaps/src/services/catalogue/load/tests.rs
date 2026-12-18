use super::*;
use crate::models::era::definition;
use crate::services::catalogue::EraDocument;
use definition::CombinationDefinition;

fn pair(track: &str, vehicle: &str) -> CombinationDefinition {
    CombinationDefinition {
        track: track.parse().unwrap(),
        vehicle: vehicle.parse().unwrap(),
    }
}

#[test]
fn definitions_admit_pairs_not_the_product_of_their_axes() {
    let mut era = definition::test_definitions().remove(0);
    era.rankings[0].combinations = vec![pair("BL2", "XFG"), pair("FE1", "MRT")].into();
    assert!(era.allows_combination("BL2".parse().unwrap(), "XFG".parse().unwrap()));
    assert!(!era.allows_combination("BL2".parse().unwrap(), "MRT".parse().unwrap()));
    assert!(!era.allows_combination("FE1".parse().unwrap(), "XFG".parse().unwrap()));
}

#[test]
fn bundled_definitions_validate_and_round_trip_without_policies() {
    let paths = ["2005-06-24", "2006-04-21", "2007-12-21", "2026-08-26"]
        .map(|id| crate::test_support::assets_dir().join(format!("eras/{id}.yaml")));
    for document in files(&paths).unwrap() {
        let era = document.definition;
        let yaml = serde_saphyr::to_string(&EraDocument::Era(era.clone())).unwrap();
        let EraDocument::Era(exported) = serde_saphyr::from_str(&yaml).unwrap();
        assert!(yaml.starts_with("kind: Era\n"));
        assert_eq!(era, exported);
        assert!(!yaml.contains("\ntracks:"));
        assert!(!yaml.contains("\nvehicles:"));
        assert!(
            !era.allows_combination("BL3".parse().unwrap(), "MRT".parse().unwrap()),
            "{}",
            era.id
        );
    }
}

fn write_definition(directory: &Path, name: &str, input: &str) -> PathBuf {
    let path = directory.join(name);
    std::fs::write(&path, input).unwrap();
    path
}

#[test]
fn rejects_duplicate_eras() {
    let directory = tempfile::tempdir().unwrap();
    let era = definition::test_definitions().remove(0);
    let yaml = serde_saphyr::to_string(&EraDocument::Era(era)).unwrap();
    let first = write_definition(directory.path(), "first.yaml", &yaml);
    let second = write_definition(directory.path(), "second.yaml", &yaml);
    let error = files(&[first, second]).expect_err("duplicate era was accepted");
    assert!(error.to_string().contains("duplicate era"));
    assert!(error.to_string().contains("second.yaml"));
}
