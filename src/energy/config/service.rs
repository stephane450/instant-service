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
//! Applique les modifications du référentiel énergétique sous le verrou du projet.
//! Les abonnements Historian sont réconciliés après une sauvegarde réussie.

use super::{validation::validate_meter_refs, EnergyLocations, EnergyMeters, EnergyUsages};
use crate::{
    energy::{
        self, historian_bridge::reconcile_meter_subscriptions, EnergyMeter, EnergyUsage,
        LocationNode,
    },
    historian::HistorianManager,
};

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ErrorKind {
    Invalid,
    Conflict,
    NotFound,
    Internal,
}
pub(crate) type Error = (ErrorKind, String);

/// Prépare le message de sauvegarde remonté à l’appelant.
fn save_err(e: std::io::Error) -> Error {
    (ErrorKind::Internal, format!("Erreur de sauvegarde: {}", e))
}

/// Partage le verrou des imports CSV avec toutes les modifications des référentiels.
fn lock_configuration() -> Result<crate::lock::MutexGuard<'static, ()>, Error> {
    super::write_lock().map_err(|_| (ErrorKind::Internal, "Configuration verrouillée".to_string()))
}

/// Vrai si `candidate_id` est `node_id` lui-même ou un de ses descendants (évite de créer un
/// cycle en assignant un `parent_id` dans son propre sous-arbre).
fn is_self_or_descendant(locations: &[LocationNode], node_id: &str, candidate_id: &str) -> bool {
    if node_id == candidate_id {
        return true;
    }
    locations
        .iter()
        .filter(|n| n.parent_id.as_deref() == Some(node_id))
        .any(|child| is_self_or_descendant(locations, &child.id, candidate_id))
}

/// Attribue un identifiant aux nouvelles règles d’alerte.
fn assign_alert_rule_ids(payload: &mut EnergyMeter) {
    for rule in &mut payload.alert_rules {
        if rule.id.trim().is_empty() {
            rule.id = uuid::Uuid::new_v4().to_string();
        }
    }
}

fn validate_location_name(name: &str) -> Result<(), Error> {
    if name.trim().is_empty() {
        return Err((
            ErrorKind::Invalid,
            "Le nom de la localisation est requis".to_string(),
        ));
    }
    if name.contains(['<', '>']) {
        return Err((
            ErrorKind::Invalid,
            "Les caractères < et > sont interdits dans le nom de la localisation".to_string(),
        ));
    }
    Ok(())
}

#[test]
fn location_name_validation() {
    assert!(validate_location_name("Étage A & B").is_ok());
    assert!(validate_location_name("  ").is_err());
    assert!(validate_location_name("<img onerror=...>").is_err());
}

/// Crée une localisation et vérifie son parent.
pub(crate) fn create_location(mut payload: LocationNode) -> Result<LocationNode, Error> {
    let _configuration_guard = lock_configuration()?;
    validate_location_name(&payload.name)?;
    let mut locations = EnergyLocations::load_or_default(&EnergyLocations::path());
    if let Some(parent_id) = &payload.parent_id {
        if locations.locations.iter().all(|n| &n.id != parent_id) {
            return Err((
                ErrorKind::Invalid,
                format!("Localisation parente '{}' introuvable", parent_id),
            ));
        }
    }
    payload.id = uuid::Uuid::new_v4().to_string();
    locations.locations.push(payload.clone());
    locations.save(&EnergyLocations::path()).map_err(save_err)?;
    Ok(payload)
}

/// Met à jour une localisation et contrôle sa filiation.
pub(crate) fn update_location(
    id: String,
    mut payload: LocationNode,
) -> Result<LocationNode, Error> {
    let _configuration_guard = lock_configuration()?;
    payload.id = id.clone();
    validate_location_name(&payload.name)?;

    let mut locations = EnergyLocations::load_or_default(&EnergyLocations::path());
    if locations.locations.iter().all(|n| n.id != id) {
        return Err((
            ErrorKind::NotFound,
            format!("Localisation '{}' introuvable", id),
        ));
    }
    if let Some(parent_id) = &payload.parent_id {
        if locations.locations.iter().all(|n| &n.id != parent_id) {
            return Err((
                ErrorKind::Invalid,
                format!("Localisation parente '{}' introuvable", parent_id),
            ));
        }
        if is_self_or_descendant(&locations.locations, &id, parent_id) {
            return Err((
                ErrorKind::Invalid,
                "Impossible de déplacer une localisation dans son propre sous-arbre".to_string(),
            ));
        }
    }

    let existing = locations.locations.iter_mut().find(|n| n.id == id).unwrap();
    *existing = payload.clone();
    locations.save(&EnergyLocations::path()).map_err(save_err)?;
    Ok(payload)
}

/// Supprime une localisation sans enfant ni compteur associé.
pub(crate) fn delete_location(id: String) -> Result<(), Error> {
    let _configuration_guard = lock_configuration()?;
    let mut locations = EnergyLocations::load_or_default(&EnergyLocations::path());
    if locations
        .locations
        .iter()
        .any(|n| n.parent_id.as_deref() == Some(id.as_str()))
    {
        return Err((
            ErrorKind::Conflict,
            "Cette localisation a des localisations filles : supprimez-les d'abord".to_string(),
        ));
    }
    if !locations.locations.iter().any(|n| n.id == id) {
        return Err((
            ErrorKind::NotFound,
            format!("Localisation '{}' introuvable", id),
        ));
    }
    // Ne pas interpréter une configuration illisible comme une absence de références.
    let meters: EnergyMeters = match std::fs::read(EnergyMeters::path()) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|error| {
            (
                ErrorKind::Internal,
                format!("Impossible de vérifier les compteurs : {error}"),
            )
        })?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => EnergyMeters::default(),
        Err(error) => {
            return Err((
                ErrorKind::Internal,
                format!("Impossible de vérifier les compteurs : {error}"),
            ))
        }
    };
    let meter_count = meters
        .meters
        .iter()
        .filter(|m| m.location_id.as_deref() == Some(id.as_str()))
        .count();
    if meter_count > 0 {
        return Err((ErrorKind::Conflict, format!(
            "Suppression impossible : cette localisation est référencée par {meter_count} compteur(s). Réaffectez ces compteurs avant de la supprimer."
        )));
    }
    locations.locations.retain(|n| n.id != id);
    locations.save(&EnergyLocations::path()).map_err(save_err)?;
    Ok(())
}

/// Ajoute un usage énergétique au référentiel.
pub(crate) fn create_usage(name: String, color: Option<String>) -> Result<EnergyUsage, Error> {
    let _configuration_guard = lock_configuration()?;
    if name.trim().is_empty() {
        return Err((
            ErrorKind::Invalid,
            "Le nom de l'usage est requis".to_string(),
        ));
    }
    let mut usages = EnergyUsages::load_or_default(&EnergyUsages::path());
    let usage = EnergyUsage {
        id: uuid::Uuid::new_v4().to_string(),
        name: name,
        color: color,
    };
    usages.usages.push(usage.clone());
    usages.save(&EnergyUsages::path()).map_err(save_err)?;
    Ok(usage)
}

/// Met à jour le nom et la couleur d’un usage.
pub(crate) fn update_usage(
    id: String,
    name: String,
    color: Option<String>,
) -> Result<EnergyUsage, Error> {
    let _configuration_guard = lock_configuration()?;
    if name.trim().is_empty() {
        return Err((
            ErrorKind::Invalid,
            "Le nom de l'usage est requis".to_string(),
        ));
    }
    let mut usages = EnergyUsages::load_or_default(&EnergyUsages::path());
    let existing = usages
        .usages
        .iter_mut()
        .find(|u| u.id == id)
        .ok_or_else(|| (ErrorKind::NotFound, format!("Usage '{}' introuvable", id)))?;
    existing.name = name;
    existing.color = color;
    let updated = existing.clone();
    usages.save(&EnergyUsages::path()).map_err(save_err)?;
    Ok(updated)
}

/// Vérifie les références des compteurs et des tableaux de bord avant suppression.
pub(crate) fn delete_usage(id: String) -> Result<(), Error> {
    let _configuration_guard = lock_configuration()?;
    let mut usages = EnergyUsages::load_or_default(&EnergyUsages::path());
    if !usages.usages.iter().any(|u| u.id == id) {
        return Err((ErrorKind::NotFound, format!("Usage '{}' introuvable", id)));
    }
    // Ne pas interpréter une configuration illisible comme une absence de références.
    let meters: EnergyMeters = match std::fs::read(EnergyMeters::path()) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|error| {
            (
                ErrorKind::Internal,
                format!("Impossible de vérifier les compteurs : {error}"),
            )
        })?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => EnergyMeters::default(),
        Err(error) => {
            return Err((
                ErrorKind::Internal,
                format!("Impossible de vérifier les compteurs : {error}"),
            ))
        }
    };
    let meter_count = meters
        .meters
        .iter()
        .filter(|m| m.usage_ids.contains(&id))
        .count();
    let dashboard_count =
        energy::dashboards::store::usage_reference_count(&energy::dashboards::store::path(), &id)
            .map_err(|_| {
            (
                ErrorKind::Internal,
                "Impossible de vérifier les tableaux de bord".to_string(),
            )
        })?;
    if meter_count > 0 || dashboard_count > 0 {
        return Err((ErrorKind::Conflict, format!(
            "Suppression impossible : cet usage est référencé par {meter_count} compteur(s) et {dashboard_count} tableau(x) de bord. Réaffectez ces références avant de le supprimer."
        )));
    }
    usages.usages.retain(|u| u.id != id);
    usages.save(&EnergyUsages::path()).map_err(save_err)?;
    Ok(())
}

/// Valide et enregistre un nouveau compteur avant de l’abonner à Historian.
pub(crate) fn create_meter(
    historian: Option<&HistorianManager>,
    mut payload: EnergyMeter,
) -> Result<EnergyMeter, Error> {
    let _configuration_guard = lock_configuration()?;
    assign_alert_rule_ids(&mut payload);
    let usages = EnergyUsages::load_or_default(&EnergyUsages::path());
    let locations = EnergyLocations::load_or_default(&EnergyLocations::path());
    let mut meters = EnergyMeters::load_or_default(&EnergyMeters::path());
    validate_meter_refs(&payload, &usages, &locations, &meters, None)?;

    payload.id = uuid::Uuid::new_v4().to_string();
    meters.meters.push(payload.clone());
    meters.save(&EnergyMeters::path()).map_err(save_err)?;
    reconcile_meter_subscriptions(
        historian,
        std::iter::empty(),
        std::slice::from_ref(&payload),
    );
    Ok(payload)
}

/// Remplace un compteur et réconcilie les abonnements après sauvegarde.
pub(crate) fn update_meter(
    historian: Option<&HistorianManager>,
    id: String,
    mut payload: EnergyMeter,
) -> Result<EnergyMeter, Error> {
    let _configuration_guard = lock_configuration()?;
    payload.id = id.clone();
    assign_alert_rule_ids(&mut payload);
    let usages = EnergyUsages::load_or_default(&EnergyUsages::path());
    let locations = EnergyLocations::load_or_default(&EnergyLocations::path());
    let mut meters = EnergyMeters::load_or_default(&EnergyMeters::path());
    if meters.meters.iter().all(|m| m.id != id) {
        return Err((
            ErrorKind::NotFound,
            format!("Compteur '{}' introuvable", id),
        ));
    }
    validate_meter_refs(&payload, &usages, &locations, &meters, Some(&id))?;

    let existing = meters.meters.iter_mut().find(|m| m.id == id).unwrap();
    let previous = existing.clone();
    *existing = payload.clone();
    meters.save(&EnergyMeters::path()).map_err(save_err)?;
    reconcile_meter_subscriptions(historian, [&previous], &meters.meters);
    Ok(payload)
}

/// Supprime un compteur sans enfant puis rétablit les abonnements partagés.
pub(crate) fn delete_meter(historian: Option<&HistorianManager>, id: String) -> Result<(), Error> {
    let _configuration_guard = lock_configuration()?;
    let mut meters = EnergyMeters::load_or_default(&EnergyMeters::path());
    if meters
        .meters
        .iter()
        .any(|m| m.parent_meter_id.as_deref() == Some(id.as_str()))
    {
        return Err((
            ErrorKind::Conflict,
            "Ce compteur a des compteurs enfants : supprimez-les d'abord".to_string(),
        ));
    }
    let removed = meters.meters.iter().find(|m| m.id == id).cloned();
    let before = meters.meters.len();
    meters.meters.retain(|m| m.id != id);
    if meters.meters.len() == before {
        return Err((
            ErrorKind::NotFound,
            format!("Compteur '{}' introuvable", id),
        ));
    }
    meters.save(&EnergyMeters::path()).map_err(save_err)?;
    reconcile_meter_subscriptions(historian, removed.iter(), &meters.meters);
    Ok(())
}
