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
//! Tests du domaine et de la reprise sur des bases SQLite temporaires.
//! Aucun test ne modifie le registre ou les services du projet reel.

use super::engine::AlertEngine;
use super::model::{AlertHistoryFilter, AlertOccurrence, AlertTransition, EvaluationCheckpoint};
use super::periods::{day_bounds, replay_calendar, Observation};
use super::service::EnergyAlertManager;
use super::store::AlertStore;
use super::windows::{replay_windows, MeterSeries};
use crate::energy::model::{AlertComparison, AlertPeriod, EnergyAlertMetric, EnergyAlertRule};

fn meter() -> crate::energy::model::EnergyMeter {
    serde_json::from_value(serde_json::json!({
        "id": "meter-1", "name": "Meter", "unit": "kWh",
        "kind": {"Cumulative": {"context_path": "isolated.counter", "unit_per_count": 1.0}},
        "alert_rules": [occurrence().rule_snapshot]
    }))
    .unwrap()
}

fn occurrence() -> AlertOccurrence {
    AlertOccurrence {
        id: "occurrence-1".into(),
        meter_id: "meter-1".into(),
        meter_name: "Meter".into(),
        rule_id: "rule-1".into(),
        rule_name: "Limit".into(),
        metric: EnergyAlertMetric::ConsumptionRate,
        rule_snapshot: EnergyAlertRule {
            id: "rule-1".into(),
            name: "Limit".into(),
            metric: EnergyAlertMetric::ConsumptionRate,
            threshold: 10.0,
            window_ms: 60_000,
            for_ms: 0,
            cooldown_ms: 0,
            enabled: true,
            comparison: Default::default(),
            period: Default::default(),
            recovery_threshold: None,
        },
        current_value: 12.0,
        trigger_value: 12.0,
        threshold: 10.0,
        unit: "kWh/h".into(),
        active: true,
        triggered_at_ms: 1000,
        detected_at_ms: 1100,
        updated_at_ms: 1000,
        resolved_at_ms: None,
        resolution_reason: None,
        acknowledged_at_ms: None,
        acknowledged_by: None,
        acknowledgement_comment: None,
    }
}

#[test]
fn minimum_requires_continuous_hold_and_hysteresis_for_recovery() {
    let meter = meter();
    let mut rule = meter.alert_rules[0].clone();
    rule.metric = EnergyAlertMetric::Consumption;
    rule.comparison = AlertComparison::Below;
    rule.recovery_threshold = Some(12.0);
    rule.for_ms = 60_000;
    let mut engine = AlertEngine::default();
    engine.observe(&meter, &rule, 8.0, 1_000, 1_000);
    engine.observe(&meter, &rule, 10.0, 31_000, 31_000);
    engine.observe(&meter, &rule, 8.0, 61_000, 61_000);
    assert!(engine.latest.is_empty());
    engine.observe(&meter, &rule, 9.0, 121_000, 121_000);
    assert!(engine.latest.values().next().unwrap().active);
    assert_eq!(engine.latest.values().next().unwrap().unit, meter.unit);
    engine.observe(&meter, &rule, 11.0, 151_000, 151_000);
    assert!(engine.latest.values().next().unwrap().active);
    engine.observe(&meter, &rule, 12.0, 181_000, 181_000);
    assert!(!engine.latest.values().next().unwrap().active);
}

#[test]
fn rolling_consumption_is_a_quantity_and_resolves_when_peak_leaves() {
    let meter = meter();
    let mut rule = meter.alert_rules[0].clone();
    rule.metric = EnergyAlertMetric::Consumption;
    rule.window_ms = 60_000;
    rule.threshold = 10.0;
    let series = [MeterSeries {
        meter: &meter,
        max_gap_micros: 60_000_000,
        samples: vec![
            (0, 0.0),
            (30_000_000, 12.0),
            (60_000_000, 12.0),
            (90_000_000, 12.0),
            (120_000_000, 12.0),
        ],
    }];
    let observations = replay_windows(&series, &rule, Some(30_000)).unwrap();
    assert_eq!(observations[0], (60_000, Some(12.0)));
    let mut engine = AlertEngine::default();
    for (timestamp, value) in observations {
        engine.observe(&meter, &rule, value.unwrap(), timestamp, 120_000);
    }
    assert_eq!(engine.transitions.len(), 2);
    assert_eq!(engine.transitions[1].kind, "returned_to_normal");
}

#[test]
fn very_long_window_replay_is_bounded_and_reported_unavailable() {
    let meter = meter();
    let rule = &meter.alert_rules[0];
    let end = 40 * 86_400_000_000;
    let series = [MeterSeries {
        meter: &meter,
        max_gap_micros: end,
        samples: vec![(0, 0.0), (end, 0.0)],
    }];
    assert!(replay_windows(&series, rule, Some(0)).is_none());
}

#[test]
fn calendar_day_respects_timezone_and_daylight_saving() {
    let spring = chrono::DateTime::parse_from_rfc3339("2026-03-29T12:00:00+02:00")
        .unwrap()
        .timestamp_millis();
    let autumn = chrono::DateTime::parse_from_rfc3339("2026-10-25T12:00:00+01:00")
        .unwrap()
        .timestamp_millis();
    let (start, end) = day_bounds(spring, "Europe/Paris").unwrap();
    assert_eq!(end - start, 23 * 3_600_000);
    let (start, end) = day_bounds(autumn, "Europe/Paris").unwrap();
    assert_eq!(end - start, 25 * 3_600_000);
    assert!(day_bounds(spring, "invalid/timezone").is_none());
}

#[test]
fn calendar_check_in_missing_spring_hour_moves_to_first_valid_local_time() {
    let meter = meter();
    let mut rule = meter.alert_rules[0].clone();
    rule.metric = EnergyAlertMetric::Consumption;
    rule.period = AlertPeriod::CalendarDay {
        timezone: "Europe/Paris".into(),
        check_after_ms: 9_000_000,
    };
    let timestamp = |value| {
        chrono::DateTime::parse_from_rfc3339(value)
            .unwrap()
            .timestamp_millis()
    };
    let start = timestamp("2026-03-29T00:00:00+01:00");
    let latest = timestamp("2026-03-29T03:00:00+02:00");
    let series = MeterSeries {
        meter: &meter,
        max_gap_micros: 86_400_000_000,
        samples: vec![(start * 1_000, 0.0), (latest * 1_000, 12.0)],
    };
    assert!(replay_calendar(&series, &rule, Some(start)).unwrap().iter().any(|observation|
        matches!(observation, Observation::Value { timestamp_ms, value } if *timestamp_ms == latest && *value == 12.0)
    ));
}

#[test]
fn calendar_midnight_gap_still_has_valid_day_bounds() {
    let timestamp = chrono::DateTime::parse_from_rfc3339("2018-11-04T12:00:00-02:00")
        .unwrap()
        .timestamp_millis();
    let (start, end) = day_bounds(timestamp, "America/Sao_Paulo").unwrap();
    assert_eq!(end - start, 23 * 3_600_000);
}

#[test]
fn calendar_minimum_waits_until_configured_local_check_time() {
    let meter = meter();
    let mut rule = meter.alert_rules[0].clone();
    rule.metric = EnergyAlertMetric::Consumption;
    rule.comparison = AlertComparison::Below;
    rule.period = AlertPeriod::CalendarDay {
        timezone: "UTC".into(),
        check_after_ms: 18 * 3_600_000,
    };
    let series = MeterSeries {
        meter: &meter,
        max_gap_micros: 86_400_000_000,
        samples: vec![(0, 0.0), (17 * 3_600_000_000, 5.0)],
    };
    assert!(replay_calendar(&series, &rule, None)
        .unwrap()
        .iter()
        .all(|observation| !matches!(observation, Observation::Value { .. })));
    let series = MeterSeries {
        samples: vec![(0, 0.0), (18 * 3_600_000_000, 5.0)],
        ..series
    };
    let observations = replay_calendar(&series, &rule, None).unwrap();
    assert!(observations.iter().any(
        |observation| matches!(observation, Observation::Value { value, .. } if *value == 5.0)
    ));
}

#[test]
fn reset_in_calendar_consumption_is_unavailable_not_a_false_minimum() {
    let meter = meter();
    let mut rule = meter.alert_rules[0].clone();
    rule.metric = EnergyAlertMetric::Consumption;
    rule.period = AlertPeriod::CalendarDay {
        timezone: "UTC".into(),
        check_after_ms: 0,
    };
    let series = MeterSeries {
        meter: &meter,
        max_gap_micros: 60_000_000,
        samples: vec![(0, 100.0), (30_000_000, 2.0), (60_000_000, 3.0)],
    };
    assert!(replay_calendar(&series, &rule, None)
        .unwrap()
        .iter()
        .any(|observation| matches!(observation, Observation::Unavailable)));
}

#[tokio::test]
async fn calendar_period_end_is_durable_and_preserves_acknowledgement() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("alerts.sqlite");
    let meter = meter();
    let mut rule = meter.alert_rules[0].clone();
    rule.metric = EnergyAlertMetric::Consumption;
    rule.period = AlertPeriod::CalendarDay {
        timezone: "UTC".into(),
        check_after_ms: 0,
    };
    let manager = EnergyAlertManager::open(&path).await.unwrap();
    let staged = manager.staged();
    staged.apply_observation(&meter, &rule, Observation::PeriodStart { timestamp_ms: 0 });
    staged.observe(&meter, &rule, 12.0, 60_000);
    manager.commit(&staged).await.unwrap();
    let id = manager.events()[0].id.clone();
    manager.acknowledge(&id, "operator", None).await.unwrap();
    drop(manager);
    let manager = EnergyAlertManager::open(&path).await.unwrap();
    let staged = manager.staged();
    staged.apply_observation(
        &meter,
        &rule,
        Observation::PeriodStart {
            timestamp_ms: 86_400_000,
        },
    );
    manager.commit(&staged).await.unwrap();
    let occurrence = &manager.events()[0];
    assert!(!occurrence.active);
    assert!(occurrence.acknowledged_at_ms.is_some());
    assert_eq!(
        occurrence.resolution_reason.as_deref(),
        Some("period_ended")
    );
    assert_eq!(
        manager
            .journal(&id)
            .await
            .unwrap()
            .unwrap()
            .last()
            .unwrap()
            .kind,
        "period_ended"
    );
    drop(manager);
    assert!(!EnergyAlertManager::open(&path).await.unwrap().events()[0].active);
}

#[tokio::test]
async fn index_drop_survives_restart_and_acknowledgement_until_explicit_validation() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("alerts.sqlite");
    let meter = meter();
    let mut rule = meter.alert_rules[0].clone();
    rule.metric = EnergyAlertMetric::IndexDecrease;
    rule.threshold = 0.0;
    let manager = EnergyAlertManager::open(&path).await.unwrap();
    let staged = manager.staged();
    staged.apply_observation(
        &meter,
        &rule,
        Observation::Index {
            timestamp_ms: 1_000,
            index: 100.0,
        },
    );
    manager.commit(&staged).await.unwrap();
    drop(manager);
    let manager = EnergyAlertManager::open(&path).await.unwrap();
    let staged = manager.staged();
    staged.apply_observation(
        &meter,
        &rule,
        Observation::Index {
            timestamp_ms: 2_000,
            index: 2.0,
        },
    );
    manager.commit(&staged).await.unwrap();
    let id = manager.events()[0].id.clone();
    assert_eq!(manager.events()[0].trigger_value, 98.0);
    manager.acknowledge(&id, "operator", None).await.unwrap();
    let staged = manager.staged();
    staged.apply_observation(
        &meter,
        &rule,
        Observation::Index {
            timestamp_ms: 3_000,
            index: 3.0,
        },
    );
    manager.commit(&staged).await.unwrap();
    assert!(manager.events()[0].active);
    manager
        .validate_index(&id, "operator", Some("Replacement confirmed".into()))
        .await
        .unwrap();
    manager.validate_index(&id, "operator", None).await.unwrap();
    drop(manager);
    let manager = EnergyAlertManager::open(&path).await.unwrap();
    assert!(!manager.events()[0].active);
    assert_eq!(
        manager.events()[0].resolution_reason.as_deref(),
        Some("index_validated")
    );
    assert_eq!(manager.journal(&id).await.unwrap().unwrap().len(), 3);
    let staged = manager.staged();
    staged.apply_observation(
        &meter,
        &rule,
        Observation::Index {
            timestamp_ms: 4_000,
            index: 1.0,
        },
    );
    manager.commit(&staged).await.unwrap();
    assert!(manager.events()[0].active);
    assert_ne!(manager.events()[0].id, id);
    assert!(
        !manager
            .validate_index(&id, "operator", None)
            .await
            .unwrap()
            .unwrap()
            .active
    );
    assert!(manager.events()[0].active);
}

#[tokio::test]
async fn calendar_clock_closes_at_original_period_end_despite_missing_data() {
    let directory = tempfile::tempdir().unwrap();
    let manager = EnergyAlertManager::open(&directory.path().join("alerts.sqlite"))
        .await
        .unwrap();
    let mut meter = meter();
    meter.alert_rules[0].metric = EnergyAlertMetric::Consumption;
    meter.alert_rules[0].period = AlertPeriod::CalendarDay {
        timezone: "UTC".into(),
        check_after_ms: 0,
    };
    let rule = &meter.alert_rules[0];
    let staged = manager.staged();
    staged.apply_observation(&meter, rule, Observation::PeriodStart { timestamp_ms: 0 });
    staged.observe(&meter, rule, 12.0, 60_000);
    staged.apply_observation(&meter, rule, Observation::Unavailable);
    manager.commit(&staged).await.unwrap();
    let staged = manager.staged();
    super::periods::advance_calendar_periods(&staged, &[meter.clone()], 5 * 86_400_000);
    staged.observe(&meter, rule, 14.0, 70_000);
    manager.commit(&staged).await.unwrap();
    assert!(!manager.events()[0].active);
    assert_eq!(manager.events()[0].resolved_at_ms, Some(86_400_000));
    assert_eq!(
        manager.events()[0].resolution_reason.as_deref(),
        Some("period_ended")
    );
    assert_eq!(manager.health().unavailable_rules.len(), 1);
}

#[tokio::test]
async fn index_validation_rejects_other_alert_types_without_writing() {
    let directory = tempfile::tempdir().unwrap();
    let manager = EnergyAlertManager::open(&directory.path().join("alerts.sqlite"))
        .await
        .unwrap();
    let meter = meter();
    let staged = manager.staged();
    staged.observe(&meter, &meter.alert_rules[0], 12.0, 1_000);
    manager.commit(&staged).await.unwrap();
    let id = manager.events()[0].id.clone();
    assert!(matches!(
        manager.validate_index(&id, "operator", None).await,
        Err(super::index::IndexValidationError::NotIndex)
    ));
    assert!(manager.events()[0].active);
    assert_eq!(manager.journal(&id).await.unwrap().unwrap().len(), 1);
}

#[test]
fn alert_validation_rejects_incompatible_parameters() {
    let meter = meter();
    let mut rule = meter.alert_rules[0].clone();
    assert!(super::rules::validate(&meter, &rule).is_err());
    rule.window_ms = 120_000;
    assert!(super::rules::validate(&meter, &rule).is_ok());
    rule.recovery_threshold = Some(11.0);
    assert!(super::rules::validate(&meter, &rule).is_err());
    rule.recovery_threshold = None;
    rule.period = AlertPeriod::CalendarDay {
        timezone: "UTC".into(),
        check_after_ms: 0,
    };
    assert!(super::rules::validate(&meter, &rule).is_err());
    rule.metric = EnergyAlertMetric::Consumption;
    assert!(super::rules::validate(&meter, &rule).is_ok());
    rule.period = AlertPeriod::Rolling;
    rule.metric = EnergyAlertMetric::IndexDecrease;
    assert!(super::rules::validate(&meter, &rule).is_ok());
    rule.for_ms = 1;
    assert!(super::rules::validate(&meter, &rule).is_err());
}

#[tokio::test]
async fn durable_occurrence_checkpoint_and_acknowledgement_survive_reopening() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("alerts.sqlite");
    let store = AlertStore::open(&path).await.unwrap();
    let checkpoint = EvaluationCheckpoint {
        meter_id: "meter-1".into(),
        rule_id: "rule-1".into(),
        state: serde_json::json!({"last_observed_at_ms": 1000}),
    };
    let transition = AlertTransition {
        occurrence_id: "occurrence-1".into(),
        kind: "triggered".into(),
        timestamp_ms: 1000,
        actor: None,
        comment: None,
    };
    store
        .commit_evaluation(&[checkpoint], &[occurrence()], &[transition])
        .await
        .unwrap();
    let acknowledged = store
        .acknowledge("occurrence-1", "operator", 1200, Some("Checked".into()))
        .await
        .unwrap()
        .unwrap();
    assert!(acknowledged.active);
    store
        .acknowledge("occurrence-1", "other", 1300, None)
        .await
        .unwrap();
    drop(store);
    let reopened = AlertStore::open(&path).await.unwrap();
    let history = reopened
        .history(&AlertHistoryFilter::default())
        .await
        .unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(
        reopened
            .count(&AlertHistoryFilter {
                limit: Some(1),
                offset: Some(100),
                ..Default::default()
            })
            .await
            .unwrap(),
        1
    );
    assert_eq!(history[0].acknowledged_by.as_deref(), Some("operator"));
    assert_eq!(
        reopened.checkpoints().await.unwrap()[0].state["last_observed_at_ms"],
        1000
    );
    assert_eq!(reopened.journal("occurrence-1").await.unwrap().len(), 2);
    assert!(reopened
        .history(&AlertHistoryFilter {
            acknowledged: Some(false),
            ..Default::default()
        })
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn failed_evaluation_rolls_back_occurrences_and_checkpoints() {
    let directory = tempfile::tempdir().unwrap();
    let store = AlertStore::open(&directory.path().join("alerts.sqlite"))
        .await
        .unwrap();
    let checkpoint = EvaluationCheckpoint {
        meter_id: "meter-1".into(),
        rule_id: "rule-1".into(),
        state: serde_json::json!({"last": 1000}),
    };
    assert!(store
        .commit_evaluation(&[checkpoint.clone(), checkpoint], &[occurrence()], &[])
        .await
        .is_err());
    assert!(store.checkpoints().await.unwrap().is_empty());
    assert!(store
        .history(&AlertHistoryFilter::default())
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn manager_restart_replay_and_new_episode_preserve_acknowledgement() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("alerts.sqlite");
    let manager = EnergyAlertManager::open(&path).await.unwrap();
    let meter = meter();
    let rule = &meter.alert_rules[0];
    let staged = manager.staged();
    staged.observe(&meter, rule, 12.0, 1000);
    assert!(manager.events().is_empty());
    manager.commit(&staged).await.unwrap();
    let id = manager.events()[0].id.clone();
    manager.acknowledge(&id, "operator", None).await.unwrap();
    drop(manager);
    let manager = EnergyAlertManager::open(&path).await.unwrap();
    assert!(manager.events()[0].active);
    assert_eq!(
        manager.events()[0].acknowledged_by.as_deref(),
        Some("operator")
    );
    let staged = manager.staged();
    staged.observe(&meter, rule, 0.0, 1000);
    staged.observe(&meter, rule, 8.0, 2000);
    staged.observe(&meter, rule, 13.0, 3000);
    manager.commit(&staged).await.unwrap();
    let history = manager
        .history(&AlertHistoryFilter::default())
        .await
        .unwrap();
    assert_eq!(history.len(), 2);
    assert!(history[0].active);
    assert!(history[0].acknowledged_at_ms.is_none());
    assert!(!history[1].active);
    assert_eq!(history[1].acknowledged_by.as_deref(), Some("operator"));
    assert_eq!(manager.journal(&id).await.unwrap().unwrap().len(), 3);
}

#[test]
fn removed_and_changed_rules_close_without_claiming_return_to_normal() {
    let mut engine = AlertEngine::default();
    let mut meter = meter();
    engine.observe(&meter, &meter.alert_rules[0], 12.0, 1000, 1100);
    meter.alert_rules[0].threshold = 20.0;
    engine.reconcile(&[meter.clone()], 2000);
    assert!(engine.latest.is_empty());
    assert_eq!(
        engine
            .pending
            .values()
            .next()
            .unwrap()
            .resolution_reason
            .as_deref(),
        Some("rule_changed")
    );
    engine.observe(&meter, &meter.alert_rules[0], 25.0, 3000, 3100);
    engine.reconcile(&[], 4000);
    assert!(engine.runtime.is_empty());
    assert!(engine.pending.values().all(|occurrence| !occurrence.active));
    assert_eq!(
        engine.transitions.last().unwrap().kind,
        "rule_disabled_or_removed"
    );
}

#[test]
fn replay_catches_intermediate_episode_and_breaks_hold_on_missing_windows() {
    let meter = meter();
    let mut rule = meter.alert_rules[0].clone();
    rule.window_ms = 30_000;
    let series = [MeterSeries {
        meter: &meter,
        max_gap_micros: 60_000_000,
        samples: vec![
            (0, 0.0),
            (30_000_000, 0.0),
            (60_000_000, 1.0),
            (90_000_000, 1.0),
            (180_000_000, 2.0),
            (210_000_000, 3.0),
            (240_000_000, 4.0),
        ],
    }];
    let observations = replay_windows(&series, &rule, Some(30_000)).unwrap();
    assert_eq!(observations[0].0, 60_000);
    assert!(observations.iter().any(|(_, value)| value.is_none()));
    let mut engine = AlertEngine::default();
    for (timestamp, value) in observations {
        engine.availability(&meter, &rule, value.is_some());
        if let Some(value) = value {
            engine.observe(&meter, &rule, value, timestamp, 250_000);
        }
    }
    assert_eq!(engine.pending.len(), 2);
    assert_eq!(engine.transitions[1].kind, "returned_to_normal");
    assert!(replay_windows(&series, &rule, Some(240_000))
        .unwrap()
        .is_empty());
    rule.for_ms = 90_000;
    let mut engine = AlertEngine::default();
    engine.observe(&meter, &rule, 100.0, 60_000, 250_000);
    for (timestamp, value) in replay_windows(&series, &rule, Some(60_000)).unwrap() {
        engine.availability(&meter, &rule, value.is_some());
        if let Some(value) = value {
            engine.observe(&meter, &rule, value, timestamp, 250_000);
        }
    }
    assert!(engine.latest.is_empty());
}

#[test]
fn source_change_terminates_old_episode_and_retention_gap_resets_hold() {
    let mut meter = meter();
    let mut engine = AlertEngine::default();
    engine.reconcile(&[meter.clone()], 0);
    engine.observe(&meter, &meter.alert_rules[0], 12.0, 1000, 1100);
    meter.unit = "MWh".into();
    engine.reconcile(&[meter.clone()], 2000);
    assert_eq!(engine.transitions.last().unwrap().kind, "meter_changed");
    let mut rule = meter.alert_rules[0].clone();
    rule.window_ms = 30_000;
    rule.for_ms = 60_000;
    let series = [MeterSeries {
        meter: &meter,
        samples: vec![(300_000_000, 0.0), (330_000_000, 1.0)],
        max_gap_micros: 60_000_000,
    }];
    let observations = replay_windows(&series, &rule, Some(30_000)).unwrap();
    assert_eq!(observations[0], (60_000, None));
    let mut engine = AlertEngine::default();
    engine.observe(&meter, &rule, 100.0, 30_000, 340_000);
    for (timestamp, rate) in observations {
        engine.availability(&meter, &rule, rate.is_some());
        if let Some(rate) = rate {
            engine.observe(&meter, &rule, rate, timestamp, 340_000);
        }
    }
    assert!(engine.latest.is_empty());
}

#[test]
fn health_reports_evaluation_failures_without_claiming_a_success() {
    let manager = EnergyAlertManager::default();
    manager.enable_evaluation();
    manager.record_evaluation(&Err("storage failed".into()));
    assert!(manager.health().last_success_at_ms.is_none());
    assert_eq!(
        manager.health().last_error.as_deref(),
        Some("storage failed")
    );
    manager.record_evaluation(&Ok(()));
    assert!(manager.health().last_success_at_ms.is_some());
    assert!(manager.health().last_error.is_none());
}

#[test]
fn occupant_summary_excludes_operator_identity_comment_and_rule_snapshot() {
    let mut occurrence = occurrence();
    occurrence.acknowledged_by = Some("operator".into());
    occurrence.acknowledgement_comment = Some("private note".into());
    occurrence.acknowledged_at_ms = Some(1200);
    let summary = super::model::AlertSummary::from(occurrence);
    let json = serde_json::to_value(summary).unwrap();
    assert_eq!(json["acknowledged"], true);
    assert!(json.get("acknowledged_by").is_none());
    assert!(json.get("acknowledgement_comment").is_none());
    assert!(json.get("rule_snapshot").is_none());
}

#[test]
fn unavailable_data_interrupts_hold_and_cooldown_survives_rearming() {
    let manager = EnergyAlertManager::default();
    let mut meter = meter();
    meter.alert_rules[0].for_ms = 60_000;
    meter.alert_rules[0].cooldown_ms = 180_000;
    let rule = &meter.alert_rules[0];
    manager.reconcile_rules(&[meter.clone()]);
    manager.observe(&meter, rule, 12.0, 0);
    assert!(manager.update_data_availability(&meter, rule, false));
    manager.observe(&meter, rule, 12.0, 60_000);
    assert!(manager.events().is_empty());
    manager.observe(&meter, rule, 12.0, 120_000);
    assert!(manager.events()[0].active);
    manager.observe(&meter, rule, 8.0, 121_000);
    manager.observe(&meter, rule, 12.0, 180_000);
    manager.observe(&meter, rule, 12.0, 240_000);
    assert!(!manager.events()[0].active);
    manager.observe(&meter, rule, 12.0, 300_000);
    assert!(manager.events()[0].active);
}

#[tokio::test]
async fn storage_failure_does_not_publish_or_advance_the_engine() {
    use sqlx::ConnectOptions;
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("alerts.sqlite");
    let manager = EnergyAlertManager::open(&path).await.unwrap();
    let mut connection = sqlx::sqlite::SqliteConnectOptions::new()
        .filename(&path)
        .connect()
        .await
        .unwrap();
    sqlx::query("CREATE TRIGGER deny_alert_write BEFORE INSERT ON energy_alert_occurrences BEGIN SELECT RAISE(ABORT, 'injected storage failure'); END")
        .execute(&mut connection).await.unwrap();
    let meter = meter();
    let staged = manager.staged();
    staged.observe(&meter, &meter.alert_rules[0], 12.0, 1000);
    assert!(manager.commit(&staged).await.is_err());
    assert!(manager.events().is_empty());
    assert!(manager.snapshot().runtime.is_empty());
    assert!(manager
        .history(&AlertHistoryFilter::default())
        .await
        .unwrap()
        .is_empty());
    sqlx::query("DROP TRIGGER deny_alert_write")
        .execute(&mut connection)
        .await
        .unwrap();
    manager.commit(&staged).await.unwrap();
    assert!(manager.events()[0].active);
    assert_eq!(
        manager
            .history(&AlertHistoryFilter::default())
            .await
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn legacy_rate_payload_reopens_without_losing_occurrence_or_checkpoint() {
    use sqlx::ConnectOptions;
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("alerts.sqlite");
    let store = AlertStore::open(&path).await.unwrap();
    let checkpoint = EvaluationCheckpoint {
        meter_id: "meter-1".into(),
        rule_id: "rule-1".into(),
        state: serde_json::to_value(super::engine::RuleRuntime {
            active: true,
            occurrence_id: Some("occurrence-1".into()),
            last_observed_at_ms: Some(1000),
            ..Default::default()
        })
        .unwrap(),
    };
    store
        .commit_evaluation(&[checkpoint], &[occurrence()], &[])
        .await
        .unwrap();
    let mut legacy = serde_json::to_value(occurrence()).unwrap();
    let object = legacy.as_object_mut().unwrap();
    let value = object.remove("current_value").unwrap();
    let unit = object.remove("unit").unwrap();
    object.insert("current_rate".into(), value);
    object.insert("unit_per_hour".into(), unit);
    let mut connection = sqlx::sqlite::SqliteConnectOptions::new()
        .filename(&path)
        .connect()
        .await
        .unwrap();
    sqlx::query("UPDATE energy_alert_occurrences SET payload = ? WHERE id = ?")
        .bind(serde_json::to_string(&legacy).unwrap())
        .bind("occurrence-1")
        .execute(&mut connection)
        .await
        .unwrap();
    drop(connection);
    drop(store);
    let manager = EnergyAlertManager::open(&path).await.unwrap();
    assert_eq!(manager.events()[0].current_value, 12.0);
    assert_eq!(manager.events()[0].unit, "kWh/h");
    assert_eq!(manager.events()[0].id, "occurrence-1");
    assert_eq!(
        manager.snapshot().runtime[&("meter-1".into(), "rule-1".into())].last_observed_at_ms,
        Some(1000)
    );
}

#[test]
fn public_alert_health_hides_error_details_and_rule_identifiers() {
    let public = super::model::PublicAlertHealth::from(super::model::AlertHealth {
        evaluation_enabled: true,
        last_error: Some("private database path".into()),
        unavailable_rules: vec![super::model::UnavailableRule {
            meter_id: "private meter".into(),
            rule_id: "private rule".into(),
        }],
        ..Default::default()
    });
    let json = serde_json::to_value(public).unwrap();
    assert_eq!(json["available"], false);
    assert_eq!(json["unavailable_rule_count"], 1);
    assert!(json.get("last_error").is_none());
    assert!(json.get("unavailable_rules").is_none());
}
