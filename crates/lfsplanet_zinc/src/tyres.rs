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
    pub fn names(&self) -> Vec<&'static str> {
        self.0.iter().map(compound_name).collect()
    }

    /// Return a canonically ordered copy (sorted by compound name, deduplicated)
    /// so JSONB spec comparisons are order-independent.
    #[must_use]
    pub fn canonical(&self) -> Self {
        let mut compounds = self.0.clone();
        compounds.sort_by_key(compound_name);
        compounds.dedup();
        Self(compounds)
    }
}

fn compound_name(tyre: &TyreCompound) -> &'static str {
    match tyre {
        TyreCompound::R1 => "R1",
        TyreCompound::R2 => "R2",
        TyreCompound::R3 => "R3",
        TyreCompound::R4 => "R4",
        TyreCompound::RoadSuper => "RoadSuper",
        TyreCompound::RoadNormal => "RoadNormal",
        TyreCompound::Hybrid => "Hybrid",
        TyreCompound::Knobbly => "Knobbly",
        TyreCompound::NoChange => "NoChange",
        _ => "Unknown",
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
