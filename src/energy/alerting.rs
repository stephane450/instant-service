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
//! Évaluation périodique des règles d'alerte Energy à partir des séries Historian.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[cfg(test)]
use crate::energy::alerts::windows::aligned_rate;
#[cfg(test)]
use crate::energy::alerts::windows::{replay_windows, MeterSeries};
use crate::energy::config::EnergyMeters;
#[cfg(test)]
use crate::energy::model::{EnergyAlertMetric, EnergyAlertRule, EnergyMeter, MeterKind};
use crate::historian::{HistorianClient, HistorianConfig};

pub use crate::energy::alerts::model::AlertSummary as EnergyAlertEvent;
pub use crate::energy::alerts::service::EnergyAlertManager;

const EVALUATION_INTERVAL: Duration = Duration::from_secs(30);

/// Journalise les transitions, sans masquer les mises à jour de santé de chaque cycle.
#[derive(Default)]
struct EvaluationStatus {
    interrupted: bool,
}

impl EvaluationStatus {
    fn message(&mut self, result: &Result<(), String>) -> Option<String> {
        match (self.interrupted, result) {
            (false, Err(error)) => {
                self.interrupted = true;
                Some(format!(
                    "[Energy] Evaluation des alertes interrompue: {error}"
                ))
            }
            (true, Ok(())) => {
                self.interrupted = false;
                Some("[Energy] Evaluation des alertes rétablie".into())
            }
            _ => None,
        }
    }
}

/// Lance la tâche Tokio d'évaluation toutes les 30 secondes et active son suivi
/// de santé. Une erreur est enregistrée et journalisée ; la boucle continue.
pub fn spawn_evaluator(config: HistorianConfig, manager: Arc<EnergyAlertManager>) {
    manager.enable_evaluation();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(EVALUATION_INTERVAL);
        let mut status = EvaluationStatus::default();
        loop {
            interval.tick().await;
            let evaluation = evaluate_once(&config, &manager);
            let Some(result) =
                crate::supervision::guarded_async("Alertes énergie", evaluation).await
            else {
                continue;
            };
            manager.record_evaluation(&result);
            if let Some(message) = status.message(&result) {
                eprintln!("{message}");
            }
        }
    });
}

// Le verrou commun sérialise évaluation, acquittement et validation d'index.
// Les mutations se font sur une copie préparée et ne deviennent visibles qu'au commit.
// Même sans Historian, la perte de disponibilité et les clôtures civiles sont traitées.
async fn evaluate_once(
    config: &HistorianConfig,
    manager: &EnergyAlertManager,
) -> Result<(), String> {
    let _guard = manager.gate.lock().await;
    let staged = manager.staged();
    let meters = if std::path::Path::new(&EnergyMeters::path()).exists() {
        EnergyMeters::load(&EnergyMeters::path())
            .map_err(|error| error.to_string())?
            .meters
    } else {
        Vec::new()
    };
    staged.reconcile_rules(&meters);
    // Évite d'ouvrir une connexion Historian quand aucune règle n'est à évaluer.
    if !meters
        .iter()
        .any(|meter| meter.enabled && meter.alert_rules.iter().any(|rule| rule.enabled))
    {
        return manager.commit(&staged).await;
    }

    let (host, port) = config.pg_host_port();
    let now_ms = now_ms();
    let client = match HistorianClient::connect_with_config(host, port, &config.questdb.pool).await
    {
        Ok(client) => client,
        Err(error) => {
            crate::energy::alerts::evaluation::historian_unavailable(&staged, &meters, now_ms);
            manager.commit(&staged).await?;
            return Err(format!("connexion QuestDB: {error}"));
        }
    };

    crate::energy::alerts::evaluation::evaluate(&client, &staged, &meters, now_ms).await;
    manager.commit(&staged).await
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluation_logs_only_failure_and_recovery_transitions() {
        let mut status = EvaluationStatus::default();
        assert!(status.message(&Ok(())).is_none());
        assert!(status
            .message(&Err("connexion QuestDB".into()))
            .unwrap()
            .contains("interrompue"));
        assert!(status.message(&Err("connexion QuestDB".into())).is_none());
        assert!(status
            .message(&Err("autre erreur pendant la même interruption".into()))
            .is_none());
        assert!(status.message(&Ok(())).unwrap().contains("rétablie"));
        assert!(status.message(&Ok(())).is_none());
        assert!(status
            .message(&Err("nouvelle panne".into()))
            .unwrap()
            .contains("nouvelle panne"));
    }

    #[test]
    fn data_availability_only_reports_transitions_per_rule() {
        let manager = EnergyAlertManager::default();
        let meter = meter();
        let first = rule();
        let mut second = rule();
        second.id = "second".into();
        assert!(!manager.update_data_availability(&meter, &first, true));
        assert!(manager.update_data_availability(&meter, &first, false));
        for _ in 0..5 {
            assert!(!manager.update_data_availability(&meter, &first, false));
        }
        assert!(manager.update_data_availability(&meter, &second, false));
        assert!(manager.update_data_availability(&meter, &first, true));
        assert!(!manager.update_data_availability(&meter, &first, true));
        assert!(!manager.update_data_availability(&meter, &second, false));
        assert!(manager.update_data_availability(&meter, &first, false));
        let mut other_meter = meter.clone();
        other_meter.id = "other".into();
        assert!(manager.update_data_availability(&other_meter, &first, false));
    }

    #[test]
    fn unavailable_data_resets_hold_time_and_removed_rules_clear_status() {
        let manager = EnergyAlertManager::default();
        let meter = meter();
        let rule = rule();
        manager.observe(&meter, &rule, 12.0, 1_000);
        assert!(manager.update_data_availability(&meter, &rule, false));
        let key = (meter.id.clone(), rule.id.clone());
        assert_eq!(manager.snapshot().runtime[&key].above_since_ms, None);
        assert!(manager.events().is_empty());
        manager.reconcile_rules(&[]);
        assert!(manager.snapshot().runtime.is_empty());
        assert!(manager.update_data_availability(&meter, &rule, false));
    }

    #[test]
    fn restart_replays_sustained_residual_with_different_cadences() {
        let parent = meter();
        let mut child = meter();
        child.id = "child".into();
        child.sampling_interval_ms = 600_000;
        let series = [
            MeterSeries {
                meter: &parent,
                samples: (0..=20)
                    .map(|step| (step * 60_000_000, step as f64 * 2.0))
                    .collect(),
                max_gap_micros: 120_000_000,
            },
            MeterSeries {
                meter: &child,
                samples: vec![(0, 0.0), (600_000_000, 10.0), (1_200_000_000, 20.0)],
                max_gap_micros: 1_200_000_000,
            },
        ];
        let manager = EnergyAlertManager::default();
        let observations = replay_windows(&series, &rule(), None).unwrap();
        for (timestamp, rate) in observations {
            manager.observe(&parent, &rule(), rate.unwrap(), timestamp);
        }
        assert!(manager.events()[0].active);
        assert_eq!(manager.events()[0].current_value, 60.0);
    }

    #[test]
    fn incomplete_history_cannot_satisfy_the_hold_time() {
        let parent = meter();
        let series = [MeterSeries {
            meter: &parent,
            samples: vec![(0, 0.0), (300_000_000, 100.0)],
            max_gap_micros: 600_000_000,
        }];
        let manager = EnergyAlertManager::default();
        for (timestamp, rate) in replay_windows(&series, &rule(), None).unwrap() {
            manager.observe(&parent, &rule(), rate.unwrap(), timestamp);
        }
        assert!(manager.events().is_empty());
    }

    #[test]
    fn repeated_history_does_not_advance_or_rewind_alert_state() {
        let manager = EnergyAlertManager::default();
        let parent = meter();
        let rule = rule();
        manager.observe(&parent, &rule, 12.0, 1_000);
        manager.observe(&parent, &rule, 12.0, 1_000);
        assert!(manager.events().is_empty());
        manager.observe(&parent, &rule, 12.0, 61_000);
        manager.observe(&parent, &rule, 0.0, 1_000);
        assert!(manager.events()[0].active);
    }

    #[test]
    fn resets_and_uncovered_bounds_are_not_interpolated() {
        let parent = meter();
        let series = MeterSeries {
            meter: &parent,
            samples: vec![(0, 100.0), (600_000_000, 10.0)],
            max_gap_micros: 1_200_000_000,
        };
        assert!(aligned_rate(&series, 100_000_000, 200_000_000).is_none());
        assert!(aligned_rate(&series, 600_000_000, 700_000_000).is_none());
    }

    fn meter() -> EnergyMeter {
        EnergyMeter {
            id: "general".to_string(),
            name: "Compteur général".to_string(),
            description: String::new(),
            unit: "kWh".to_string(),
            usage_ids: vec!["electricite".to_string()],
            location_id: None,
            parent_meter_id: None,
            kind: MeterKind::Cumulative {
                context_path: "main.counter".to_string(),
                unit_per_count: 1.0,
            },
            enabled: true,
            source: crate::energy::model::MeterSource::Context,
            sampling_interval_ms: 60_000,
            alert_rules: Vec::new(),
        }
    }

    fn rule() -> EnergyAlertRule {
        EnergyAlertRule {
            id: "leak".to_string(),
            name: "Fuite".to_string(),
            metric: EnergyAlertMetric::UnaccountedRate,
            threshold: 10.0,
            window_ms: 300_000,
            for_ms: 60_000,
            cooldown_ms: 120_000,
            enabled: true,
            comparison: Default::default(),
            period: Default::default(),
            recovery_threshold: None,
        }
    }

    #[test]
    fn event_triggers_after_sustained_threshold_and_resolves_below_it() {
        let manager = EnergyAlertManager::default();
        let meter = meter();
        let rule = rule();

        manager.observe(&meter, &rule, 12.0, 1_000);
        assert!(manager.events().is_empty());
        manager.observe(&meter, &rule, 12.0, 61_000);
        assert_eq!(manager.events()[0].active, true);
        manager.observe(&meter, &rule, 8.0, 62_000);
        assert_eq!(manager.events()[0].active, false);
    }

    #[test]
    fn removed_rules_drop_their_events() {
        let manager = EnergyAlertManager::default();
        let meter = meter();
        let mut rule = rule();
        rule.for_ms = 0;
        manager.observe(&meter, &rule, 12.0, 1_000);
        assert_eq!(manager.events().len(), 1);

        manager.reconcile_rules(&[]);

        assert!(manager.events().is_empty());
    }
}
