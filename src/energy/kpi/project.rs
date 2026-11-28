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
//! Prépare les évaluations, aperçus et tendances KPI à partir du projet.
//! Les erreurs distinguent les paramètres invalides et les sources indisponibles.

use super::{CalculationPeriod, KpiConfig, KpiEvaluation, TrendResult};
use crate::{energy::config::EnergyMeters, historian::HistorianConfig};
use serde::{Deserialize, Serialize};

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ErrorKind {
    Invalid,
    Internal,
    NotFound,
    Unavailable,
}
pub(crate) type Error = (ErrorKind, String);

#[derive(Debug, Deserialize)]
pub struct KpiPeriod {
    pub from: i64,
    pub to: i64,
}

impl KpiPeriod {
    /// Vérifie l’ordre des bornes et leur conversion sans débordement.
    pub(super) fn validate(&self) -> Result<(), Error> {
        if self.from >= self.to
            || self.from.checked_mul(1000).is_none()
            || self.to.checked_mul(1000).is_none()
            || self.to.checked_sub(self.from).is_none()
        {
            return Err((
                ErrorKind::Invalid,
                "Periode invalide (millisecondes)".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Serialize)]
pub struct KpiTag {
    id: String,
    label: String,
    name: String,
    unit: String,
    group: Vec<String>,
    calculation_period: CalculationPeriod,
    timezone: String,
}

#[derive(Deserialize)]
pub struct MeterPeriod {
    from: i64,
    to: i64,
    calculation_period: CalculationPeriod,
    timezone: String,
}

/// Charge et valide la configuration sans exposer de détails internes.
pub(super) fn load_config() -> Result<KpiConfig, Error> {
    let config = KpiConfig::load()
        .map_err(|_| (ErrorKind::Internal, "Configuration KPI indisponible".into()))?;
    config
        .validate()
        .map_err(|_| (ErrorKind::Internal, "Configuration KPI invalide".into()))?;
    Ok(config)
}

/// Distingue une indisponibilité Historian des paramètres de tendance invalides.
fn trend_error(error: String) -> Error {
    let status = if error.starts_with("Lecture Historian") || error == "Historian desactive" {
        ErrorKind::Unavailable
    } else {
        ErrorKind::Invalid
    };
    (status, error)
}

/// Valide la période et la configuration avant une évaluation ou un aperçu privé.
pub(crate) async fn evaluate_private(
    config: &KpiConfig,
    historian: Option<&HistorianConfig>,
    period: KpiPeriod,
) -> Result<KpiEvaluation, Error> {
    period.validate()?;
    config
        .validate()
        .map_err(|error| (ErrorKind::Invalid, error))?;
    Ok(evaluate_config(config, historian, period).await)
}

/// Charge les compteurs du projet et appelle le moteur d’évaluation commun.
pub(super) async fn evaluate_config(
    config: &KpiConfig,
    historian: Option<&HistorianConfig>,
    period: KpiPeriod,
) -> KpiEvaluation {
    let meters = EnergyMeters::load_or_default(&EnergyMeters::path()).meters;
    super::evaluate(config, historian, period.from, period.to, &meters).await
}

/// Retourne les indicateurs disponibles pour le catalogue des tendances.
pub(crate) fn tags() -> Result<Vec<KpiTag>, Error> {
    let config = load_config()?;
    let tags = config
        .indicators
        .iter()
        .map(|item| KpiTag {
            id: item.id.clone(),
            label: item.name.clone(),
            name: item.name.clone(),
            unit: item.unit.clone(),
            group: item
                .category_id
                .as_ref()
                .and_then(|id| config.categories.iter().find(|category| &category.id == id))
                .map(|category| vec![category.name.clone()])
                .unwrap_or_default(),
            calculation_period: item.calculation_period,
            timezone: item.timezone.clone(),
        })
        .collect();
    Ok(tags)
}

/// Évalue la tendance d’un KPI du projet sur la période demandée.
pub(crate) async fn samples(
    historian: Option<&HistorianConfig>,
    id: &str,
    period: KpiPeriod,
) -> Result<TrendResult, Error> {
    period.validate()?;
    let config = load_config()?;
    if !config.indicators.iter().any(|item| item.id == id) {
        return Err((ErrorKind::NotFound, "KPI introuvable".into()));
    }
    let meters = EnergyMeters::load_or_default(&EnergyMeters::path()).meters;
    super::evaluate_trend(&config, historian, id, period.from, period.to, &meters)
        .await
        .map_err(trend_error)
}

/// Évalue la tendance d’un compteur actif sur la période demandée.
pub(crate) async fn meter_samples(
    historian: Option<&HistorianConfig>,
    id: &str,
    period: MeterPeriod,
) -> Result<TrendResult, Error> {
    KpiPeriod {
        from: period.from,
        to: period.to,
    }
    .validate()?;
    let meters = EnergyMeters::load_or_default(&EnergyMeters::path()).meters;
    let meter = meters
        .iter()
        .find(|meter| meter.id == id && meter.enabled)
        .ok_or_else(|| (ErrorKind::NotFound, "Compteur introuvable".into()))?;
    super::meter_trend(
        historian,
        meter,
        period.from,
        period.to,
        period.calculation_period,
        &period.timezone,
    )
    .await
    .map_err(trend_error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn period_rejects_invalid_bounds() {
        assert!(KpiPeriod { from: 0, to: 1000 }.validate().is_ok());
        assert!(KpiPeriod { from: 1, to: 1 }.validate().is_err());
        assert!(KpiPeriod {
            from: 0,
            to: i64::MAX
        }
        .validate()
        .is_err());
    }
}
