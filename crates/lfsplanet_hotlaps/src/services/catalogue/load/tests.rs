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
fn seed_requires_an_explicit_kind() {
    let directory = tempfile::tempdir().unwrap();
    let era = definition::test_definitions().remove(0);
    let yaml = serde_saphyr::to_string(&era).unwrap();
    let path = write_definition(directory.path(), "era.yaml", &yaml);
    let error = files(&[path]).expect_err("seed accepted an untagged document");
    let message = format!("{error:#}");
    assert!(message.contains("kind"), "{message}");
    assert!(message.contains("era.yaml"), "{message}");
}

#[test]
fn rejects_unknown_kinds_fields_and_duplicate_eras_with_source_context() {
    let directory = tempfile::tempdir().unwrap();
    let era = definition::test_definitions().remove(0);
    let yaml = serde_saphyr::to_string(&EraDocument::Era(era)).unwrap();
    for input in [
        yaml.replace("kind: Era", "kind: Unknown"),
        format!("{yaml}\nunrecognised: true\n"),
    ] {
        let path = write_definition(directory.path(), "invalid.yaml", &input);
        let error = files(&[path]).expect_err("invalid input was accepted");
        assert!(format!("{error:#}").contains("invalid.yaml"));
    }
    let first = write_definition(directory.path(), "first.yaml", &yaml);
    let second = write_definition(directory.path(), "second.yaml", &yaml);
    let error = files(&[first, second]).expect_err("duplicate era was accepted");
    assert!(error.to_string().contains("duplicate era"));
    assert!(error.to_string().contains("second.yaml"));
}

#[test]
fn ranking_discipline_defaults_to_circuit_and_is_validated_by_serde() {
    use crate::hotlap_discipline::HotLapDiscipline;
    let mut ranking = serde_json::to_value(&definition::test_definitions()[0].rankings[0]).unwrap();
    ranking.as_object_mut().unwrap().remove("discipline");
    let parsed: definition::RankingDefinition = serde_json::from_value(ranking.clone()).unwrap();
    assert_eq!(parsed.discipline, HotLapDiscipline::Circuit);
    ranking["discipline"] = serde_json::json!("drag");
    let parsed: definition::RankingDefinition = serde_json::from_value(ranking.clone()).unwrap();
    assert_eq!(parsed.discipline, HotLapDiscipline::Drag);
    ranking["discipline"] = serde_json::json!("drift");
    assert!(serde_json::from_value::<definition::RankingDefinition>(ranking).is_err());
}
