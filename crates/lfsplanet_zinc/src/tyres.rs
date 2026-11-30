//! Allowed tyre compounds for a ZINC vehicle variant.

use insim::insim::TyreCompound;
use sea_orm::FromJsonQueryResult;
use serde::{Deserialize, Serialize};

/// An empty list permits every compound. Otherwise every wheel must use one
/// of the listed compounds; mixing compounds and changing them in pits is legal.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, FromJsonQueryResult)]
#[serde(transparent)]
pub struct TyreChoices(pub Vec<TyreCompound>);

// TyreCompound is a fieldless enum with reflexive equality, but does not derive Eq.
impl Eq for TyreChoices {}

impl TyreChoices {
    /// Whether no restriction is configured.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Validate configuration, excluding the protocol's pit-only sentinel.
    pub fn validate(&self) -> anyhow::Result<()> {
        for (index, tyre) in self.0.iter().enumerate() {
            anyhow::ensure!(
                *tyre != TyreCompound::NoChange,
                "NoChange is not a tyre compound"
            );
            anyhow::ensure!(
                !self.0[..index].contains(tyre),
                "duplicate tyre compound {tyre:?}"
            );
        }
        Ok(())
    }

    /// True when every wheel uses a permitted compound.
    pub fn allows(&self, tyres: &[TyreCompound; 4]) -> bool {
        self.is_empty() || tyres.iter().all(|tyre| self.0.contains(tyre))
    }

    /// Compound names, matching their serde representation.
    pub fn names(&self) -> Vec<String> {
        self.0
            .iter()
            .map(|tyre| {
                match serde_json::to_value(tyre).expect("TyreCompound serialization is infallible")
                {
                    serde_json::Value::String(name) => name,
                    _ => unreachable!("TyreCompound serializes as a string"),
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serde_names_round_trip_and_invalid_choices_fail() {
        let choices: TyreChoices = serde_saphyr::from_str("[R2, R3, RoadSuper]").unwrap();
        choices.validate().unwrap();
        assert_eq!(choices.names(), ["R2", "R3", "RoadSuper"]);
        let all: TyreChoices =
            serde_saphyr::from_str("[R1, R2, R3, R4, RoadSuper, RoadNormal, Hybrid, Knobbly]")
                .unwrap();
        all.validate().unwrap();
        assert_eq!(
            serde_json::to_value(all.names()).unwrap(),
            serde_json::to_value(&all).unwrap()
        );
        let json = serde_json::to_value(&choices).unwrap();
        assert_eq!(
            serde_json::from_value::<TyreChoices>(json).unwrap(),
            choices
        );
        for yaml in ["[NoChange]", "[R2, R2]"] {
            assert!(
                serde_saphyr::from_str::<TyreChoices>(yaml)
                    .unwrap()
                    .validate()
                    .is_err()
            );
        }
        assert!(serde_saphyr::from_str::<TyreChoices>("[R5]").is_err());
    }
}
