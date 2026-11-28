/*
 * Copyright 2025 Stéphane Berruer
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */
//! Validation des definitions KPI : references, formules et dependances.
//! Les erreurs de configuration sont detectees avant toute lecture de mesures.

use std::collections::HashSet;

use super::expression;
use super::model::{KpiConfig, KpiObjective, KpiSource};

impl KpiConfig {
    /// Vérifie les limites de taille, identifiants, catégories, fuseaux, sources,
    /// formules et objectifs, puis détecte les références KPI inconnues ou cycliques.
    /// Ne lit pas Historian et ne vérifie pas l'existence des compteurs : leur
    /// disponibilité est contrôlée lors de la résolution des sources.
    pub fn validate(&self) -> Result<(), String> {
        if self.indicators.len() > 256 || self.categories.len() > 256 {
            return Err("Maximum 256 KPI et 256 categories".into());
        }
        let mut categories = HashSet::new();
        for category in &self.categories {
            if category.id.trim().is_empty()
                || category.name.trim().is_empty()
                || !categories.insert(category.id.as_str())
            {
                return Err("Categorie vide ou dupliquee".into());
            }
        }
        let mut ids = HashSet::new();
        for indicator in &self.indicators {
            match indicator.objective {
                Some(KpiObjective::Fixed { value, .. }) if !value.is_finite() => {
                    return Err("Objectif non fini".into());
                }
                Some(KpiObjective::PreviousYear { change_percent, .. })
                    if !change_percent.is_finite() || change_percent < -100.0 =>
                {
                    return Err("Evolution de l'objectif invalide (minimum -100 %)".into());
                }
                _ => {}
            }
            indicator
                .timezone
                .parse::<chrono_tz::Tz>()
                .map_err(|_| format!("{} : fuseau horaire inconnu", indicator.name))?;
            if indicator.id.trim().is_empty()
                || indicator.name.trim().is_empty()
                || !ids.insert(indicator.id.as_str())
            {
                return Err("Identifiant ou nom de KPI vide, ou identifiant duplique".into());
            }
            if indicator
                .category_id
                .as_deref()
                .is_some_and(|id| !categories.contains(id))
            {
                return Err(format!("{} : categorie inconnue", indicator.name));
            }
            if indicator.inputs.len() > 32 {
                return Err("Maximum 32 sources par KPI".into());
            }
            let mut names = HashSet::new();
            for input in &indicator.inputs {
                let mut chars = input.name.chars();
                if !chars.next().is_some_and(|ch| ch.is_ascii_alphabetic())
                    || !chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
                    || ["pi", "e"].contains(&input.name.as_str())
                    || !names.insert(input.name.as_str())
                {
                    return Err(format!(
                        "{} : nom de source invalide ou duplique",
                        input.name
                    ));
                }
                match &input.source {
                    KpiSource::Constant { value } if !value.is_finite() => {
                        return Err("Constante non finie".into());
                    }
                    KpiSource::Context {
                        path,
                        factor,
                        sample_formula,
                        ..
                    } => {
                        if path.trim().is_empty() || !factor.is_finite() {
                            return Err("Chemin de source vide ou facteur non fini".into());
                        }
                        if let Some(formula) = sample_formula {
                            expression::compile(formula, &["value"])?;
                        }
                    }
                    KpiSource::Meter { meter_id } if meter_id.trim().is_empty() => {
                        return Err("Compteur non renseigne".into());
                    }
                    _ => {}
                }
            }
            expression::compile(&indicator.formula, &names.into_iter().collect::<Vec<_>>())?;
        }
        let mut complete = HashSet::new();
        for indicator in &self.indicators {
            self.visit(&indicator.id, &mut HashSet::new(), &mut complete)?;
        }
        Ok(())
    }

    // Parcours en profondeur : `active` détecte les cycles dans la branche courante,
    // `complete` évite de revisiter les dépendances déjà entièrement validées.
    fn visit<'a>(
        &'a self,
        id: &'a str,
        active: &mut HashSet<&'a str>,
        complete: &mut HashSet<&'a str>,
    ) -> Result<(), String> {
        if complete.contains(id) {
            return Ok(());
        }
        if !active.insert(id) {
            return Err(format!("Dependance circulaire : {id}"));
        }
        let indicator = self
            .indicators
            .iter()
            .find(|kpi| kpi.id == id)
            .ok_or_else(|| format!("KPI inconnu : {id}"))?;
        for input in &indicator.inputs {
            if let KpiSource::Kpi { kpi_id } = &input.source {
                self.visit(kpi_id, active, complete)?;
            }
        }
        active.remove(id);
        complete.insert(id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn objective_configuration_is_optional_and_strictly_validated() {
        let mut config: KpiConfig = serde_json::from_str(
            r#"{"indicators":[{"id":"a","name":"A","unit":"","formula":"1","inputs":[]}]}"#,
        )
        .unwrap();
        assert!(config.indicators[0].objective.is_none());
        for json in [
            r#"{"mode":"fixed","value":0,"direction":"at_least"}"#,
            r#"{"mode":"previous_year","change_percent":-5,"direction":"at_most"}"#,
            r#"{"mode":"previous_year","change_percent":-100,"direction":"at_most"}"#,
        ] {
            config.indicators[0].objective = Some(serde_json::from_str(json).unwrap());
            assert!(config.validate().is_ok());
        }
        config.indicators[0].objective = Some(KpiObjective::PreviousYear {
            change_percent: -101.0,
            direction: super::super::model::ObjectiveDirection::AtMost,
        });
        assert!(config.validate().is_err());
        for json in [
            r#"{"mode":"fixed","value":1,"direction":"unknown"}"#,
            r#"{"mode":"fixed","value":null,"direction":"at_most"}"#,
            r#"{"mode":"previous_year","value":10,"direction":"at_most"}"#,
            r#"{"mode":"previous_month","change_percent":-5,"direction":"at_most"}"#,
        ] {
            assert!(serde_json::from_str::<KpiObjective>(json).is_err());
        }
    }

    #[test]
    fn validation_rejects_cycles_unknown_inputs_and_duplicate_names() {
        let mut config: KpiConfig = serde_json::from_str(r#"{
            "indicators": [{"id":"a","name":"Ratio","unit":"kWh/piece","formula":"x / y",
                "inputs":[{"name":"x","type":"constant","value":120}, {"name":"y","type":"constant","value":40}]}]
        }"#).unwrap();
        assert!(config.validate().is_ok());
        config.indicators[0].inputs[0].source = KpiSource::Kpi { kpi_id: "a".into() };
        assert!(config.validate().unwrap_err().contains("circulaire"));
        config.indicators[0].inputs[0].source = KpiSource::Kpi {
            kpi_id: "absent".into(),
        };
        assert!(config.validate().is_err());
        config.indicators[0].inputs[0].source = KpiSource::Constant { value: 120.0 };
        config.indicators[0].formula = "z / y".into();
        assert!(config.validate().is_err());
        config.indicators[0].formula = "x".into();
        config.indicators[0].inputs[1].name = "x".into();
        assert!(config.validate().is_err());
    }
}
