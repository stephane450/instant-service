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
//! Contrat optionnel d'aide à la création. Aucun accès au Context ou aux fichiers
//! projet : le résultat décrit des candidats que l'utilisateur ajoutera au brouillon.
use super::{driver::DriverError, model::IoType};
use serde::{Deserialize, Serialize};
use tokio::sync::watch;

#[derive(Clone, Debug, Serialize)]
pub struct AssistanceCapability {
    pub id: String,
    pub label: String,
    pub network: bool,
    pub parameters_schema: serde_json::Value,
}
#[derive(Deserialize)]
pub struct AssistanceRequest {
    pub capability: String,
    #[serde(default)]
    pub reference: Option<String>,
    #[serde(default)]
    pub parameters: serde_json::Value,
}
#[derive(Serialize)]
pub struct Candidate {
    pub reference: String,
    pub label: String,
    pub address: Option<String>,
    pub io_type: Option<IoType>,
    pub browsable: bool,
}
#[derive(Serialize)]
pub struct AssistanceWarning {
    pub code: String,
    pub message: String,
}
#[derive(Default, Serialize)]
pub struct AssistanceResult {
    pub candidates: Vec<Candidate>,
    pub warnings: Vec<AssistanceWarning>,
    pub previews: Vec<ValuePreview>,
}

/// Une instance indépendante de l'acquisition active.
///
/// « Coopérative » signifie que le driver vérifie `cancel` entre ses opérations.
/// Un appel à la bibliothèque du protocole déjà en attente réseau n'est pas
/// interrompu de force :
/// le driver constate l'annulation au prochain contrôle, libère ses ressources
/// puis retourne. Le délai de réponse HTTP ne garantit donc pas un arrêt immédiat
/// du travail sous-jacent. L'interface doit aussi ignorer les résultats tardifs.
#[async_trait::async_trait]
pub trait DriverAssistance: Send + Sync {
    async fn prepare(
        &self,
        request: AssistanceRequest,
        cancel: watch::Receiver<bool>,
    ) -> Result<AssistanceResult, DriverError>;
}

#[derive(Serialize)]
pub struct ValuePreview {
    pub address: String,
    pub value: Option<serde_json::Value>,
    pub error: Option<String>,
    pub read_at: String,
}
impl ValuePreview {
    pub fn new(address: String, result: Result<super::model::FieldValue, String>) -> Self {
        use super::model::FieldValue;
        let (value, error) = match result {
            Ok(v) => (
                Some(match v {
                    FieldValue::Integer(v) => serde_json::json!(v),
                    FieldValue::Float(v) if v.is_finite() => serde_json::json!(v),
                    FieldValue::Float(_) => {
                        return Self::new(address, Err("Valeur non finie".into()))
                    }
                    FieldValue::String(v) => serde_json::json!(v),
                    FieldValue::Boolean(v) => serde_json::json!(v),
                }),
                None,
            ),
            Err(e) => (None, Some(e)),
        };
        Self {
            address,
            value,
            error,
            read_at: chrono::Utc::now().to_rfc3339(),
        }
    }
}
pub fn preview_addresses(request: &AssistanceRequest) -> Result<Vec<String>, DriverError> {
    let addresses: Vec<String> = serde_json::from_value(
        request
            .parameters
            .get("addresses")
            .cloned()
            .unwrap_or_default(),
    )
    .map_err(|_| DriverError("Liste d’adresses requise".into()))?;
    if addresses.is_empty() || addresses.len() > 100 || addresses.iter().any(|a| a.len() > 2048) {
        return Err(DriverError(
            "Sélectionnez de 1 à 100 adresses pour l’aperçu".into(),
        ));
    }
    Ok(addresses)
}

#[cfg(test)]
mod preview_tests {
    use super::*;
    #[test]
    fn preview_request_is_bounded() {
        for addresses in [
            serde_json::json!([]),
            serde_json::json!(vec!["HR0"; 101]),
            serde_json::json!(["x".repeat(2049)]),
            serde_json::json!(null),
        ] {
            let request = AssistanceRequest {
                capability: "preview".into(),
                reference: None,
                parameters: serde_json::json!({"addresses": addresses}),
            };
            assert!(preview_addresses(&request).is_err());
        }
    }
}
