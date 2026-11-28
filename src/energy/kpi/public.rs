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
//! Projette les résultats KPI destinés à la vue occupant.
//! La projection expose les valeurs et objectifs sans les formules ni les sources.

use super::{
    project::{self, Error, KpiPeriod},
    KpiConfig, KpiEvaluation, ObjectiveComparison,
};
use crate::historian::HistorianConfig;
use serde::Serialize;

#[derive(Serialize)]
struct PublicCategory {
    id: String,
    name: String,
}

#[derive(Serialize)]
struct PublicIndicator {
    id: String,
    name: String,
    unit: String,
    category_id: Option<String>,
    value: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    objective: Option<ObjectiveComparison>,
}

#[derive(Serialize)]
pub struct PublicEvaluation {
    from: i64,
    to: i64,
    partial: bool,
    categories: Vec<PublicCategory>,
    indicators: Vec<PublicIndicator>,
}

/// Limite la réponse publique aux catégories, aux valeurs et aux objectifs.
fn public_results(config: KpiConfig, evaluation: KpiEvaluation) -> PublicEvaluation {
    PublicEvaluation {
        from: evaluation.from,
        to: evaluation.to,
        partial: evaluation.coverage.iter().any(|source| {
            source.error.is_some()
                || source.from.map_or(true, |from| from > evaluation.from)
                || source.to.map_or(true, |to| to < evaluation.to)
        }),
        categories: config
            .categories
            .into_iter()
            .map(|category| PublicCategory {
                id: category.id,
                name: category.name,
            })
            .collect(),
        indicators: config
            .indicators
            .into_iter()
            .map(|indicator| PublicIndicator {
                objective: evaluation
                    .results
                    .iter()
                    .find(|result| result.id == indicator.id)
                    .and_then(|result| result.objective.clone()),
                value: evaluation
                    .results
                    .iter()
                    .find(|result| result.id == indicator.id)
                    .and_then(|result| result.value),
                id: indicator.id,
                name: indicator.name,
                unit: indicator.unit,
                category_id: indicator.category_id,
            })
            .collect(),
    }
}

/// Évalue la configuration publiée sur la période validée.
pub(crate) async fn evaluate(
    historian: Option<&HistorianConfig>,
    period: KpiPeriod,
) -> Result<PublicEvaluation, Error> {
    period.validate()?;
    let config = project::load_config()?;
    let evaluation = project::evaluate_config(&config, historian, period).await;
    Ok(public_results(config, evaluation))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn public_results_hide_formulas_sources_and_internal_errors() {
        let config: KpiConfig = serde_json::from_str(r#"{"indicators":[
            {"id":"a","name":"Ratio","unit":"kWh","formula":"secret","inputs":[{"name":"secret","type":"context","path":"private.value","aggregation":"last"}]},
            {"id":"b","name":"Constant","unit":"L/piece","formula":"120/40","inputs":[]}
        ]}"#).unwrap();
        let evaluation = crate::energy::kpi::evaluate(&config, None, 0, 1000, &[]).await;
        let json = serde_json::to_value(public_results(config, evaluation)).unwrap();
        assert_eq!(json["indicators"][0]["name"], "Ratio");
        assert!(json["indicators"][0]["value"].is_null());
        assert_eq!(json["indicators"][1]["value"], 3.0);
        assert_eq!(json["partial"], true);
        let serialized = json.to_string();
        for forbidden in [
            "private", "secret", "formula", "inputs", "coverage", "error",
        ] {
            assert!(!serialized.contains(forbidden), "{forbidden}");
        }
    }
}
