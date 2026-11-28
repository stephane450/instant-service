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
//! Validation des regles, comparaison mini/maxi et choix de l'unite affichee.
//! Configuration et evaluation utilisent les memes seuils et la meme hysteresis.

use crate::energy::model::{
    AlertComparison, AlertPeriod, EnergyAlertMetric, EnergyAlertRule, EnergyMeter, MeterKind,
};

/// Refuse les combinaisons incompatibles avant sauvegarde ou evaluation.
pub fn validate(meter: &EnergyMeter, rule: &EnergyAlertRule) -> Result<(), String> {
    if rule.name.trim().is_empty() {
        return Err("Le nom de chaque regle d'alerte est requis".into());
    }
    if matches!(meter.kind, MeterKind::Estimated { .. }) {
        return Err("Les alertes necessitent un compteur mesure".into());
    }
    if !rule.threshold.is_finite() || rule.threshold < 0.0 {
        return Err("Le seuil doit etre un nombre positif ou nul".into());
    }
    if rule.metric == EnergyAlertMetric::IndexDecrease {
        if !matches!(meter.kind, MeterKind::Cumulative { .. }) {
            return Err("La baisse d'index necessite un compteur cumulatif".into());
        }
        if rule.for_ms != 0
            || rule.comparison != AlertComparison::Above
            || rule.period != AlertPeriod::Rolling
            || rule.recovery_threshold.is_some()
        {
            return Err(
                "Une baisse d'index est un evenement immediat, sans periode ni hysteresis".into(),
            );
        }
        return Ok(());
    }
    match &rule.period {
        AlertPeriod::Rolling => {
            if rule.window_ms < meter.sampling_interval_ms.saturating_mul(2) {
                return Err("La fenetre doit couvrir au moins deux echantillons".into());
            }
        }
        AlertPeriod::CalendarDay {
            timezone,
            check_after_ms,
        } => {
            if rule.metric != EnergyAlertMetric::Consumption {
                return Err(
                    "La journee civile s'applique uniquement a une quantite consommee".into(),
                );
            }
            if timezone.parse::<chrono_tz::Tz>().is_err() || *check_after_ms >= 86_400_000 {
                return Err("Fuseau horaire ou heure de controle invalide".into());
            }
            if rule.for_ms >= 86_400_000 - check_after_ms {
                return Err("Le maintien doit pouvoir se terminer avant la fin de journee".into());
            }
        }
    }
    if let Some(recovery) = rule.recovery_threshold {
        let valid = recovery.is_finite()
            && recovery >= 0.0
            && match rule.comparison {
                AlertComparison::Above => recovery <= rule.threshold,
                AlertComparison::Below => recovery >= rule.threshold,
            };
        if !valid {
            return Err("Le seuil de retour est incompatible avec le sens de comparaison".into());
        }
    }
    Ok(())
}

/// Déclenchement strict : une valeur égale au seuil n'est pas un dépassement.
/// L'appelant vérifie la validité numérique de la mesure et de la règle.
pub fn breached(rule: &EnergyAlertRule, value: f64) -> bool {
    match rule.comparison {
        AlertComparison::Above => value > rule.threshold,
        AlertComparison::Below => value < rule.threshold,
    }
}

/// Le seuil de retour est inclusif, contrairement au seuil de declenchement.
pub fn recovered(rule: &EnergyAlertRule, value: f64) -> bool {
    let threshold = rule.recovery_threshold.unwrap_or(rule.threshold);
    match rule.comparison {
        AlertComparison::Above => value <= threshold,
        AlertComparison::Below => value >= threshold,
    }
}

/// Ajoute le dénominateur horaire pour les métriques de débit uniquement.
/// Le libellé d'unité du compteur est repris tel quel, sans conversion physique.
pub fn unit(meter: &EnergyMeter, rule: &EnergyAlertRule) -> String {
    match rule.metric {
        EnergyAlertMetric::ConsumptionRate | EnergyAlertMetric::UnaccountedRate => {
            format!("{}/h", meter.unit)
        }
        _ => meter.unit.clone(),
    }
}
