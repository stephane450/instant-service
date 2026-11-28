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
//! Évaluation bornée des consommations de grands parcs pour les widgets agrégés.
//! Chaque définition éphémère est indépendante ; les graphes de dépendances des
//! vrais KPI restent évalués ensemble par leur moteur habituel.

use super::period::Bounds;
use crate::{
    energy::{
        kpi::{self, KpiConfig, KpiEvaluation},
        EnergyMeter,
    },
    historian::HistorianConfig,
};
use std::collections::BTreeMap;

const BATCH_SIZE: usize = 32;

/// Libère les relevés bruts après chaque lot. Seuls les résultats scalaires et
/// leur couverture survivent : aucune troncature du nombre de compteurs retenus.
pub async fn evaluate(
    config: &KpiConfig,
    historian: Option<&HistorianConfig>,
    bounds: Bounds,
    meters: &[EnergyMeter],
) -> KpiEvaluation {
    let mut results = Vec::with_capacity(config.indicators.len());
    let mut coverage = BTreeMap::new();
    for batch in config.indicators.chunks(BATCH_SIZE) {
        let config = KpiConfig {
            categories: vec![],
            indicators: batch.to_vec(),
        };
        let evaluation = kpi::evaluate(&config, historian, bounds.from, bounds.to, meters).await;
        results.extend(evaluation.results);
        for source in evaluation.coverage {
            coverage.entry(source.path.clone()).or_insert(source);
        }
    }
    KpiEvaluation {
        from: bounds.from,
        to: bounds.to,
        results,
        coverage: coverage.into_values().collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn every_independent_result_survives_across_batches_and_kpi_catalog_limit() {
        let config: KpiConfig = serde_json::from_value(serde_json::json!({"indicators": (0..600).map(|i|
            serde_json::json!({"id":format!("m{i}"),"name":format!("Compteur {i}"),"unit":"kWh","formula":i.to_string(),"inputs":[]})
        ).collect::<Vec<_>>() })).unwrap();
        let evaluation = evaluate(
            &config,
            None,
            Bounds {
                from: 0,
                to: 86400000,
                adjusted: false,
            },
            &[],
        )
        .await;
        assert_eq!(evaluation.results.len(), 600);
        for (i, result) in evaluation.results.iter().enumerate() {
            assert_eq!(result.id, format!("m{i}"));
            assert_eq!(result.value, Some(i as f64));
            assert!(result.error.is_none());
        }
    }
}
