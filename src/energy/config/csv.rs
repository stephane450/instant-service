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
//! Prépare et applique les imports CSV sous le verrou du référentiel Energy.
//! Recalcule le plan avant sauvegarde et réconcilie ensuite les abonnements.

use crate::{
    energy::{
        csv::{
            self,
            store::{Snapshot, StoreError},
        },
        historian_bridge::reconcile_meter_subscriptions,
    },
    historian::HistorianManager,
};
use crate::lock::MutexGuard;

/// Réserve le référentiel pour une opération CSV et conserve son code d’erreur.
pub(crate) fn lock() -> Result<MutexGuard<'static, ()>, StoreError> {
    super::write_lock().map_err(|error| StoreError {
        code: "CONFIG_LOCK",
        message: error.to_string(),
    })
}

/// Construit le plan avec les références de l’instantané, sans modifier le projet.
fn plan(snapshot: &Snapshot, content: &str, create_missing_usages: bool) -> csv::Plan {
    csv::prepare_with_usage_creation(
        content,
        &snapshot.revision,
        &snapshot.meters,
        &snapshot.usages,
        &snapshot.locations,
        create_missing_usages,
    )
}

/// Prépare un aperçu avec la révision utilisée pour la validation.
pub(crate) fn preview(
    content: &str,
    create_missing_usages: bool,
) -> Result<(String, csv::Plan), StoreError> {
    let _guard = lock()?;
    let snapshot = Snapshot::load_project()?;
    let plan = plan(&snapshot, content, create_missing_usages);
    Ok((snapshot.revision, plan))
}

/// Revalide la révision et le lot avant toute écriture ou modification d’abonnement.
pub(crate) fn apply(
    content: &str,
    expected_revision: Option<&str>,
    create_missing_usages: bool,
    historian: Option<&HistorianManager>,
) -> Result<(String, csv::Plan), StoreError> {
    let _guard = lock()?;
    let snapshot = Snapshot::load_project()?;
    snapshot.check_revision(expected_revision)?;
    let plan = plan(&snapshot, content, create_missing_usages);
    if plan.valid()
        && plan
            .changes
            .iter()
            .any(|change| change.action != "unchanged")
    {
        snapshot.commit(&plan)?;
        let previous = plan
            .changes
            .iter()
            .filter(|change| change.action == "updated")
            .filter_map(|change| change.before.as_ref());
        reconcile_meter_subscriptions(historian, previous, &plan.meters);
    }
    Ok((snapshot.revision, plan))
}
