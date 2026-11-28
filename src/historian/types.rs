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

use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

/// Point de données à enregistrer dans l'historian
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DataPoint {
    /// Timestamp en microsecondes depuis epoch Unix
    pub timestamp: i64,
    /// Chemin complet (ex: "section1.temp_sensor.value")
    pub path: String,
    /// Nom de la section
    pub section: String,
    /// Nom de l'instance
    pub instance: String,
    /// Nom du champ
    pub field: String,
    /// Type de la valeur
    pub value_type: ValueType,
    /// Valeur enregistrée
    pub value: DataValue,
    /// Qualité de la donnée
    pub quality: Quality,
}

/// Type de valeur enregistrée
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ValueType {
    Int,
    Float,
    Bool,
    String,
}

/// Valeur de données (union pour tous les types)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DataValue {
    Int(i64),
    Float(f64),
    Bool(bool),
    String(String),
}

/// Qualité de la donnée (compatible OPC UA)
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[repr(u32)]
pub enum Quality {
    Good = 0x0000_0000,
    Bad = 0x8000_0000,
    Uncertain = 0x4000_0000,
}

impl Quality {
    pub fn from_status_code(code: i64) -> Self {
        match code {
            1 => Self::Bad,
            2 => Self::Uncertain,
            _ => match u32::try_from(code) {
                Ok(status) => match status & 0xc000_0000 {
                    0x0000_0000 => Self::Good,
                    0x4000_0000 => Self::Uncertain,
                    _ => Self::Bad,
                },
                Err(_) => Self::Bad,
            },
        }
    }
}

/// Politique d'historisation d'un attribut.
#[derive(Debug, Clone, PartialEq)]
pub struct Historization {
    pub mode: RecordingMode,
    pub deadband: Option<Deadband>,
}

impl Historization {
    pub fn declaration(&self) -> String {
        let interval = |ms: u64| {
            if ms % 1000 == 0 { format!("{}s", ms / 1000) } else { format!("{ms}ms") }
        };
        let threshold = match &self.deadband {
            Some(Deadband::Absolute(value)) => value.to_string(),
            Some(Deadband::Percent(value)) => format!("{value}%"),
            None => String::new(),
        };
        match self.mode {
            RecordingMode::OnChange if self.deadband.is_none() => "historized".into(),
            RecordingMode::OnChange => format!("historized(change, {threshold})"),
            RecordingMode::Periodic { interval_ms } => format!("historized(every {})", interval(interval_ms)),
            RecordingMode::Hybrid { interval_ms } => {
                format!("historized(every {} or change {threshold})", interval(interval_ms))
            }
        }
    }
}

/// Configuration d'un abonnement historian
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SubscriptionConfig {
    /// Chemin à surveiller
    pub path: String,
    /// Mode d'enregistrement
    pub mode: RecordingMode,
    /// Deadband (seuil de changement minimal)
    pub deadband: Option<Deadband>,
    /// Abonnement actif
    pub enabled: bool,
}

/// Mode d'enregistrement des données
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum RecordingMode {
    /// Enregistrer uniquement lors d'un changement de valeur
    OnChange,
    /// Enregistrer périodiquement à intervalle fixe
    Periodic { interval_ms: u64 },
    /// Enregistrer sur changement OU périodiquement (le plus fréquent)
    Hybrid { interval_ms: u64 },
}

/// Deadband (seuil de changement minimal pour déclencher un enregistrement)
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Deadband {
    /// Différence absolue minimale (ex: 0.5 pour ignorer les changements < 0.5)
    Absolute(f64),
    /// Différence relative minimale en pourcentage (ex: 5.0 pour ignorer < 5%)
    Percent(f64),
}

/// Point agrégé pour les requêtes d'agrégation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AggregatePoint {
    /// Timestamp de début de l'intervalle
    pub timestamp: i64,
    /// Chemin de la variable
    pub path: String,
    /// Valeur agrégée (avg, min, max, etc.)
    pub agg_value: f64,
    /// Nombre de points dans l'intervalle
    pub count: i64,
}

impl DataPoint {
    /// Crée un nouveau DataPoint avec le timestamp actuel
    pub fn new(
        path: String,
        section: String,
        instance: String,
        field: String,
        value_type: ValueType,
        value: DataValue,
        quality: Quality,
    ) -> Self {
        Self {
            timestamp: Self::now_micros(),
            path,
            section,
            instance,
            field,
            value_type,
            value,
            quality,
        }
    }

    /// Crée un DataPoint à partir d'un chemin et d'une valeur
    pub fn from_path_value(path: String, value: DataValue, quality: Quality) -> Self {
        // Parse path: "section.instance.field"
        let parts: Vec<&str> = path.split('.').collect();
        let (section, instance, field) = if parts.len() >= 3 {
            (
                parts[0].to_string(),
                parts[1].to_string(),
                parts[2].to_string(),
            )
        } else {
            ("unknown".to_string(), "unknown".to_string(), path.clone())
        };

        let value_type = match &value {
            DataValue::Int(_) => ValueType::Int,
            DataValue::Float(_) => ValueType::Float,
            DataValue::Bool(_) => ValueType::Bool,
            DataValue::String(_) => ValueType::String,
        };

        Self::new(path, section, instance, field, value_type, value, quality)
    }

    /// Convertit ce DataPoint en format InfluxDB Line Protocol (ILP)
    /// Format: measurement,tag1=value1,tag2=value2 field1=value1,field2=value2 timestamp
    pub fn to_ilp(&self) -> String {
        // Valeur numérique (pour le champ "value")
        let value_numeric = match &self.value {
            DataValue::Int(v) => v.to_string(),
            DataValue::Float(v) => v.to_string(),
            DataValue::Bool(v) => if *v { "1.0" } else { "0.0" }.to_string(),
            DataValue::String(_) => "0.0".to_string(),
        };

        // Valeur string : TOUJOURS émise (vide si le type n'est pas String), pour que QuestDB
        // crée la colonne `value_str` dès la première écriture quel que soit le type de la
        // première valeur enregistrée — sinon une table alimentée uniquement par des valeurs
        // numériques n'a jamais cette colonne et `SELECT ... value_str ...` échoue ensuite
        // avec "Invalid column: value_str" (vu en conditions réelles).
        let value_str_field = {
            let raw = match &self.value {
                DataValue::String(s) => s.as_str(),
                _ => "",
            };
            let escaped = raw.replace('\\', "\\\\").replace('"', "\\\"");
            format!(",value_str=\"{}\"", escaped)
        };

        // Type de valeur comme string
        let value_type_str = match self.value_type {
            ValueType::Int => "int",
            ValueType::Float => "float",
            ValueType::Bool => "bool",
            ValueType::String => "string",
        };

        // Format ILP:
        // historian_data,path=section.instance.field value_type="float",value=23.5,quality=0i 1234567890000000
        // Le timestamp final du protocole ILP (TCP, port 9009) est en NANOSECONDES, alors
        // que `self.timestamp` est stocké en MICROSECONDES partout ailleurs dans Historian
        // (lecture QuestDB, DataPoint::now_micros()...) — conversion ×1000 nécessaire ici
        // uniquement, sinon QuestDB interprète les points comme datés de janvier 1970 (vu en
        // conditions réelles : facteur 1000 ⇒ ~21 jours après l'epoch au lieu de l'année réelle).
        format!(
            "historian_data,path={} value_type=\"{}\",value={},quality={}i{} {}",
            self.escape_tag(&self.path),
            value_type_str,
            value_numeric,
            self.quality as u32,
            value_str_field,
            self.timestamp * 1000
        )
    }

    /// Échappe les caractères spéciaux pour les tags ILP
    fn escape_tag(&self, s: &str) -> String {
        s.replace(',', "\\,")
            .replace('=', "\\=")
            .replace(' ', "\\ ")
    }

    /// Retourne le timestamp actuel en microsecondes
    pub fn now_micros() -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_micros() as i64
    }
}

impl DataValue {
    /// Convertit en valeur flottante (pour calculs numériques)
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            DataValue::Int(i) => Some(*i as f64),
            DataValue::Float(f) => Some(*f),
            DataValue::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
            DataValue::String(_) => None,
        }
    }

    /// Vérifie si deux valeurs sont considérées égales
    pub fn equals(&self, other: &DataValue) -> bool {
        match (self, other) {
            (DataValue::Int(a), DataValue::Int(b)) => a == b,
            (DataValue::Float(a), DataValue::Float(b)) => (a - b).abs() < f64::EPSILON,
            (DataValue::Bool(a), DataValue::Bool(b)) => a == b,
            (DataValue::String(a), DataValue::String(b)) => a == b,
            _ => false,
        }
    }
}

impl SubscriptionConfig {
    /// Crée une nouvelle configuration d'abonnement en mode OnChange
    pub fn on_change(path: String) -> Self {
        Self {
            path,
            mode: RecordingMode::OnChange,
            deadband: None,
            enabled: true,
        }
    }

    /// Crée une nouvelle configuration d'abonnement en mode Periodic
    pub fn periodic(path: String, interval_ms: u64) -> Self {
        Self {
            path,
            mode: RecordingMode::Periodic { interval_ms },
            deadband: None,
            enabled: true,
        }
    }

    /// Ajoute un deadband absolu
    pub fn with_absolute_deadband(mut self, value: f64) -> Self {
        self.deadband = Some(Deadband::Absolute(value));
        self
    }

    /// Ajoute un deadband en pourcentage
    pub fn with_percent_deadband(mut self, percent: f64) -> Self {
        self.deadband = Some(Deadband::Percent(percent));
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_datapoint_to_ilp() {
        let point = DataPoint::new(
            "section1.temp1.value".to_string(),
            "section1".to_string(),
            "temp1".to_string(),
            "value".to_string(),
            ValueType::Float,
            DataValue::Float(23.5),
            Quality::Good,
        );

        let ilp = point.to_ilp();
        assert!(ilp.contains("historian_data"));
        assert!(ilp.contains("path=section1.temp1.value"));
        assert!(ilp.contains("value=23.5"));
        assert!(ilp.contains("quality=0i"));
        assert!(!ilp.contains("section="));
        assert!(!ilp.contains("instance="));
        assert!(!ilp.contains("field="));
    }

    #[test]
    fn test_datavalue_equality() {
        let v1 = DataValue::Float(23.5);
        let v2 = DataValue::Float(23.5);
        let v3 = DataValue::Float(24.0);

        assert!(v1.equals(&v2));
        assert!(!v1.equals(&v3));
    }

    #[test]
    fn test_subscription_config_builder() {
        let config =
            SubscriptionConfig::on_change("test.path".to_string()).with_absolute_deadband(0.5);

        assert_eq!(config.path, "test.path");
        assert_eq!(config.mode, RecordingMode::OnChange);
        assert_eq!(config.deadband, Some(Deadband::Absolute(0.5)));
    }
}
