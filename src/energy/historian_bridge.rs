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
//! Provisioning automatique des abonnements Historian pour les compteurs d'énergie : un
//! compteur `Cumulative`/`Power` a besoin d'un échantillonnage périodique régulier (pas
//! seulement "on change") pour que les deltas de consommation par période calendaire soient
//! fiables même si la valeur ne change pas pendant tout l'intervalle. `Estimated` n'a pas de
//! `context_path` et n'a donc rien à abonner.

use crate::energy::model::{EnergyMeter, MeterKind, MeterSource};
use crate::historian::{HistorianManager, RecordingMode, SubscriptionConfig};

fn meter_context_path(meter: &EnergyMeter) -> Option<&str> {
    // Une série externe appartient à son producteur : ne jamais la (dés)abonner.
    if meter.source == MeterSource::Questdb {
        return None;
    }
    match &meter.kind {
        MeterKind::Cumulative { context_path, .. } => Some(context_path),
        MeterKind::Power { context_path, .. } => Some(context_path),
        MeterKind::Estimated { .. } | MeterKind::PeriodConsumption { .. } => None,
    }
}

/// Abonne (ou réabonne, les abonnements sont indexés par chemin) Historian au chemin de
/// contexte d'un compteur, à la cadence propre à CE compteur (`sampling_interval_ms`,
/// configurable par compteur, 60s par défaut).
pub fn provision_meter_subscription(manager: &HistorianManager, meter: &EnergyMeter) {
    if let Some(path) = meter_context_path(meter) {
        manager.subscribe(SubscriptionConfig {
            path: path.to_string(),
            mode: RecordingMode::Periodic {
                interval_ms: meter.sampling_interval_ms,
            },
            deadband: None,
            enabled: meter.enabled,
        });
    }
}

/// Désabonne un compteur local. L'appelant reprovisionne les compteurs restants
/// pour préserver une éventuelle collecte partageant ce chemin.
pub fn deprovision_meter_subscription(manager: &HistorianManager, meter: &EnergyMeter) {
    if let Some(path) = meter_context_path(meter) {
        manager.unsubscribe(path);
    }
}

/// Retire les anciens abonnements puis rétablit les chemins encore utilisés.
/// À appeler sous le verrou de configuration, après la sauvegarde.
pub(crate) fn reconcile_meter_subscriptions<'a>(
    manager: Option<&HistorianManager>,
    previous: impl IntoIterator<Item = &'a EnergyMeter>,
    current: &[EnergyMeter],
) {
    if let Some(manager) = manager {
        for meter in previous {
            deprovision_meter_subscription(manager, meter);
        }
        for meter in current {
            provision_meter_subscription(manager, meter);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_series_is_read_without_provisioning_a_context_subscription() {
        for kind in [
            serde_json::json!({"Cumulative": {"context_path": "external.water", "unit_per_count": 1.0}}),
            serde_json::json!({"Power": {"context_path": "external.water", "input_unit": "L/h", "integration_factor": null}}),
        ] {
            let mut meter: EnergyMeter = serde_json::from_value(serde_json::json!({
                "id": "water", "name": "Water", "unit": "L", "kind": kind
            }))
            .unwrap();
            // Une configuration existante continue de collecter localement.
            assert_eq!(meter.source, MeterSource::Context);
            assert_eq!(meter_context_path(&meter), Some("external.water"));

            meter.source = MeterSource::Questdb;
            let saved = serde_json::to_value(&meter).unwrap();
            assert_eq!(saved["source"], "questdb");
            let restored: EnergyMeter = serde_json::from_value(saved).unwrap();
            // Provisionnement et suppression utilisent tous deux ce filtre.
            assert_eq!(meter_context_path(&restored), None);
        }
    }

    #[test]
    fn energy_reconciliation_restores_shared_paths_and_skips_external_series() {
        let manager = HistorianManager::new(
            "127.0.0.1:9009".into(),
            100,
            std::time::Duration::from_secs(60),
        );
        let previous: EnergyMeter = serde_json::from_value(serde_json::json!({
            "id": "removed", "name": "Eau", "unit": "L",
            "kind": {"Cumulative": {"context_path": "energy.water", "unit_per_count": 1.0}}
        }))
        .unwrap();
        provision_meter_subscription(&manager, &previous);
        let mut remaining = previous.clone();
        remaining.id = "remaining".into();
        remaining.sampling_interval_ms = 2_000;
        let mut external = previous.clone();
        external.id = "external".into();
        external.source = MeterSource::Questdb;
        reconcile_meter_subscriptions(Some(&manager), [&previous], &[remaining, external]);

        let subscriptions = manager.list_subscriptions();
        assert_eq!(subscriptions.len(), 1);
        assert_eq!(subscriptions[0].path, "energy.water");
        assert_eq!(
            subscriptions[0].mode,
            RecordingMode::Periodic { interval_ms: 2_000 }
        );
    }
}
