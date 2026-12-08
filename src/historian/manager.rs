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

use crate::ast::Value;
use crate::historian::types::{
    DataPoint, DataValue, Deadband, Quality, RecordingMode, SubscriptionConfig,
};
use crate::historian::writer::ILPWriter;
use std::collections::HashMap;
use std::sync::Arc;
use crate::lock::Mutex;
use std::time::Duration;

/// Gestionnaire principal de l'historian
///
/// Responsable de :
/// - Gérer les abonnements (subscriptions)
/// - Détecter les changements de valeurs
/// - Appliquer les filtres (deadband)
/// - Déclencher l'écriture vers QuestDB
pub struct HistorianManager {
    /// Configuration des abonnements par chemin
    subscriptions: Arc<Mutex<HashMap<String, SubscriptionConfig>>>,
    /// Politiques déclarées dans le projet, indépendantes des abonnements du module énergie.
    declared_subscriptions: Arc<Mutex<HashMap<String, SubscriptionConfig>>>,
    /// Writer ILP pour QuestDB
    writer: Arc<ILPWriter>,
    /// Dernières valeurs enregistrées (pour détection de changement)
    last_values: Arc<Mutex<HashMap<String, (DataValue, Quality, i64)>>>,
    /// Statistiques
    stats: Arc<Mutex<HistorianStats>>,
}

/// Statistiques de l'historian
#[derive(Debug, Default, Clone)]
pub struct HistorianStats {
    /// Nombre total de points enregistrés
    pub total_points: u64,
    /// Nombre de points rejetés (deadband)
    pub rejected_points: u64,
    /// Nombre d'erreurs d'écriture
    pub write_errors: u64,
}

impl HistorianManager {
    /// Crée un nouveau gestionnaire historian
    ///
    /// # Arguments
    ///
    /// * `questdb_address` - Adresse ILP de QuestDB (ex: "127.0.0.1:9009")
    /// * `batch_size` - Taille des batchs d'écriture
    /// * `flush_interval` - Intervalle de flush automatique
    pub fn new(questdb_address: String, batch_size: usize, flush_interval: Duration) -> Self {
        Self::from_writer(ILPWriter::new(questdb_address, batch_size, flush_interval))
    }

    pub fn from_config(config: &crate::historian::config::HistorianConfig) -> Self {
        Self::from_writer(ILPWriter::from_config(
            config.questdb.ilp_address.clone(),
            &config.writer,
        ))
    }

    fn from_writer(writer: ILPWriter) -> Self {
        let writer = Arc::new(writer);

        // Démarrer le thread d'écriture
        writer.start();

        Self {
            subscriptions: Arc::new(Mutex::new(HashMap::new())),
            declared_subscriptions: Arc::new(Mutex::new(HashMap::new())),
            writer,
            last_values: Arc::new(Mutex::new(HashMap::new())),
            stats: Arc::new(Mutex::new(HistorianStats::default())),
        }
    }

    /// Ajoute un abonnement
    pub fn subscribe(&self, config: SubscriptionConfig) {
        let mut subs = self.subscriptions.lock().unwrap();
        println!(
            "[Historian] Abonnement: {} (mode: {:?})",
            config.path, config.mode
        );
        subs.insert(config.path.clone(), config);
    }

    /// Supprime un abonnement
    pub fn unsubscribe(&self, path: &str) {
        let mut subs = self.subscriptions.lock().unwrap();
        if subs.remove(path).is_some() {
            println!("[Historian] Désabonnement: {}", path);
        }
    }

    /// Liste tous les abonnements actifs
    pub fn list_subscriptions(&self) -> Vec<SubscriptionConfig> {
        let mut subscriptions = self.subscriptions.lock().unwrap().clone();
        subscriptions.extend(self.declared_subscriptions.lock().unwrap().clone());
        subscriptions.into_values().collect()
    }

    pub(crate) fn replace_declared_subscriptions(&self, subscriptions: Vec<SubscriptionConfig>) {
        let next: HashMap<_, _> = subscriptions.into_iter().map(|config| (config.path.clone(), config)).collect();
        let mut previous = self.declared_subscriptions.lock().unwrap();
        let mut values = self.last_values.lock().unwrap();
        for path in previous.keys().chain(next.keys()) {
            if previous.get(path) != next.get(path) {
                values.remove(path);
            }
        }
        *previous = next;
    }

    pub fn record_json_value(&self, path: String, value: &serde_json::Value) {
        if let Some((value, quality)) = Self::json_to_sample(value) {
            self.record_value(path, value, quality);
        }
    }

    /// Collecte les valeurs courantes, même sans événement de changement.
    pub fn sample_periodic(&self, context: &crate::context::Context) {
        let declared = self.declared_subscriptions.lock().unwrap().clone();
        for subscription in self.list_subscriptions() {
            // Le relevé capte aussi les changements effectués sans notification du contexte.
            if !subscription.enabled
                || (!declared.contains_key(&subscription.path)
                    && !matches!(subscription.mode, RecordingMode::Periodic { .. } | RecordingMode::Hybrid { .. }))
            {
                continue;
            }
            let Some(value) = context.get_value_by_path(&subscription.path) else {
                continue;
            };
            let json = match &value {
                Value::Template(instance) => {
                    let instance = instance.lock().unwrap();
                    if !crate::runtime::builtin_measurements::is_io_template(&instance.template_name) {
                        continue;
                    }
                    let fields: serde_json::Map<String, serde_json::Value> = instance.fields.iter()
                        .map(|(name, value)| (name.clone(), context.value_to_json_ws(value)))
                        .collect();
                    serde_json::Value::Object(fields)
                }
                _ => context.value_to_json_ws(&value),
            };
            self.record_json_value(subscription.path, &json);
        }
    }

    fn json_to_sample(value: &serde_json::Value) -> Option<(Value, Quality)> {
        let (data, quality) = if value.is_object() {
            let quality = Quality::from_status_code(value.get("quality")?.as_i64()?);
            (value.get("data")?, quality)
        } else {
            (value, Quality::Good)
        };
        let value = match data {
            serde_json::Value::Number(number) => {
                if let Some(integer) = number.as_i64() {
                    Value::Integer(integer)
                } else {
                    Value::Float(number.as_f64()?)
                }
            }
            serde_json::Value::String(text) => Value::String(text.clone()),
            serde_json::Value::Bool(boolean) => Value::Boolean(*boolean),
            _ => return None,
        };
        Some((value, quality))
    }

    /// Enregistre une valeur (point d'entrée principal)
    ///
    /// Cette méthode est appelée par le runtime quand une valeur change.
    /// Elle applique les filtres (deadband, mode d'enregistrement) et
    /// déclenche l'écriture si nécessaire.
    ///
    /// # Arguments
    ///
    /// * `path` - Chemin de la variable (ex: "section1.temp1.value")
    /// * `value` - Valeur à enregistrer
    /// * `quality` - Qualité de la donnée
    pub fn record_value(&self, path: String, value: Value, quality: Quality) {
        let declared = self.declared_subscriptions.lock().unwrap().get(&path).cloned();
        let config = declared.or_else(|| self.subscriptions.lock().unwrap().get(&path).cloned());
        let Some(config) = config.filter(|config| config.enabled) else { return; };

        // Convertir Value → DataValue
        let data_value = match Self::value_to_datavalue(&value) {
            Some(v) => v,
            None => {
                eprintln!("[Historian] Type non supporté pour {}: {:?}", path, value);
                return;
            }
        };

        let now = DataPoint::now_micros();

        // Décide si on enregistre CE changement, selon le `RecordingMode` de l'abonnement
        // (jusqu'ici totalement ignoré : tout changement était écrit immédiatement, quel
        // que soit le mode configuré — Periodic ne limitait donc rien en pratique).
        let should_record = {
            let last_vals = self.last_values.lock().unwrap();
            let last = last_vals.get(&path);
            let has_changed = |last_value: &DataValue| match &config.deadband {
                Some(deadband) => Self::exceeds_deadband(last_value, &data_value, deadband),
                None => !last_value.equals(&data_value),
            };
            match &config.mode {
                RecordingMode::OnChange => match last {
                    None => true,
                    Some((last_value, last_quality, _)) => {
                        *last_quality != quality || has_changed(last_value)
                    }
                },
                RecordingMode::Periodic { interval_ms } => match last {
                    None => true,
                    Some((_, last_quality, last_ts)) => {
                        *last_quality != quality || now - last_ts >= (*interval_ms as i64) * 1000
                    }
                },
                RecordingMode::Hybrid { interval_ms } => match last {
                    None => true,
                    Some((last_value, last_quality, last_ts)) => {
                        *last_quality != quality
                            || now - last_ts >= (*interval_ms as i64) * 1000
                            || has_changed(last_value)
                    }
                },
            }
        };

        if !should_record {
            let mut stats = self.stats.lock().unwrap();
            stats.rejected_points += 1;
            return;
        }

        // Mettre à jour la dernière valeur enregistrée
        {
            let mut last_vals = self.last_values.lock().unwrap();
            last_vals.insert(path.clone(), (data_value.clone(), quality, now));
        }

        // Créer le DataPoint et l'enregistrer
        let point = DataPoint::from_path_value(path, data_value, quality);
        self.writer.write(point);

        // Mettre à jour les statistiques
        let mut stats = self.stats.lock().unwrap();
        stats.total_points += 1;
    }

    /// Enregistre une valeur avec un chemin décomposé
    pub fn record_value_decomposed(
        &self,
        section: &str,
        instance: &str,
        field: &str,
        value: Value,
        quality: Quality,
    ) {
        let path = format!("{}.{}.{}", section, instance, field);
        self.record_value(path, value, quality);
    }

    /// Retourne les statistiques de l'historian
    pub fn get_stats(&self) -> HistorianStats {
        let stats = self.stats.lock().unwrap();
        stats.clone()
    }

    /// Retourne le nombre de points en attente d'écriture
    pub fn pending_count(&self) -> usize {
        self.writer.pending_count()
    }

    /// Force l'écriture immédiate de tous les points en attente
    pub fn flush(&self) -> Result<usize, std::io::Error> {
        self.writer.flush()
    }

    /// Vérifie si un changement de valeur dépasse le deadband
    fn exceeds_deadband(old: &DataValue, new: &DataValue, deadband: &Deadband) -> bool {
        // Convertir en f64 pour la comparaison
        let old_f = match old.as_f64() {
            Some(v) => v,
            None => return true, // Type non numérique, toujours enregistrer
        };

        let new_f = match new.as_f64() {
            Some(v) => v,
            None => return true,
        };

        match deadband {
            Deadband::Absolute(threshold) => {
                let diff = (old_f - new_f).abs();
                diff > *threshold
            }
            Deadband::Percent(percent) => {
                if old_f.abs() < f64::EPSILON {
                    // Un passage de zéro à une valeur différente constitue un changement.
                    return old_f != new_f;
                }
                let relative_change = ((old_f - new_f).abs() / old_f.abs()) * 100.0;
                relative_change > *percent
            }
        }
    }

    /// Convertit un Value en DataValue
    fn value_to_datavalue(value: &Value) -> Option<DataValue> {
        match value {
            Value::Integer(i) => Some(DataValue::Int(*i)),
            Value::Float(f) => Some(DataValue::Float(*f)),
            Value::Boolean(b) => Some(DataValue::Bool(*b)),
            Value::String(s) => Some(DataValue::String(s.clone())),
            _ => None, // Types non supportés (List, Map, Template, etc.)
        }
    }
}

impl Clone for HistorianManager {
    fn clone(&self) -> Self {
        Self {
            subscriptions: Arc::clone(&self.subscriptions),
            declared_subscriptions: Arc::clone(&self.declared_subscriptions),
            writer: Arc::clone(&self.writer),
            last_values: Arc::clone(&self.last_values),
            stats: Arc::clone(&self.stats),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declared_historization_tracks_instances_and_replaces_policies() {
        let source = r#"
            template Base {
                attribute historized temperature: IoFloat { data: 3 };
                attribute published historized(change, 0.5) pressure: float = 2;
            }
            template Probe extends Base {
                attribute historized(every 60s) value: IoInt;
                attribute historized(every 10s or change 2%) load: int = 0;
            }
            template Rack { attribute local: Probe {}; }
            global plant { direct: Probe; rack: Rack; }
        "#;
        let mut context = crate::context::Context::with_source(source.into());
        let ast = crate::validation::parse_code(source).unwrap();
        crate::validation::load_code_full(&mut context, &ast).unwrap();

        let manager = HistorianManager::new("127.0.0.1:9009".into(), 100, Duration::from_secs(60));
        manager.subscribe(SubscriptionConfig::on_change("energy.index".into()));
        let subscriptions = context.historized_subscriptions();
        assert_eq!(subscriptions.len(), 8);
        let config = |path| subscriptions.iter().find(|config| config.path == path).unwrap();
        assert_eq!(config("direct.temperature").mode, RecordingMode::OnChange);
        assert_eq!(config("direct.pressure").deadband, Some(Deadband::Absolute(0.5)));
        assert_eq!(config("rack.local.value").mode, RecordingMode::Periodic { interval_ms: 60_000 });
        assert_eq!(config("rack.local.load").mode, RecordingMode::Hybrid { interval_ms: 10_000 });
        assert_eq!(config("rack.local.load").deadband, Some(Deadband::Percent(2.0)));

        manager.replace_declared_subscriptions(subscriptions);
        manager.sample_periodic(&context);
        assert_eq!(manager.stats.lock().unwrap().total_points, 8);
        manager.sample_periodic(&context);
        assert_eq!(manager.stats.lock().unwrap().total_points, 8);
        context.set_runtime_value_by_path("direct.pressure", Value::Float(3.0)).unwrap();
        manager.sample_periodic(&context);
        assert_eq!(manager.stats.lock().unwrap().total_points, 9);
        context.delete_global_section("plant").unwrap();
        manager.replace_declared_subscriptions(context.historized_subscriptions());
        assert_eq!(manager.list_subscriptions(), [SubscriptionConfig::on_change("energy.index".into())]);
    }

    #[test]
    fn periodic_samples_nested_io_initialized_with_empty_braces() {
        let code = "template Blinker { attribute value: IoInt = {}; } global app_state { blinker: Blinker {}; }";
        let mut context = crate::context::Context::with_source(code.into());
        let ast = crate::validation::parse_code(code).unwrap();
        crate::validation::load_code_full(&mut context, &ast).unwrap();
        let manager = HistorianManager::new("127.0.0.1:1".into(), 100, Duration::from_secs(3600));
        manager.subscribe(SubscriptionConfig::periodic("blinker.value".into(), 60000));
        manager.sample_periodic(&context);
        assert_eq!(manager.get_stats().total_points, 1, "value: {:?}", context.get_value_by_path("blinker.value"));
    }

    #[test]
    fn periodic_samples_unchanged_io_without_notifications() {
        let manager = HistorianManager::new("127.0.0.1:1".into(), 100, Duration::from_secs(3600));
        let mut context = crate::context::Context::new();
        let (_, value) = crate::runtime::builtin_measurements::create_io_measurement(
            crate::acquisition::model::FieldValue::Integer(42), 0, 123, 456,
        );
        context.vars.insert("sensor".into(), value);
        manager.subscribe(SubscriptionConfig::periodic("sensor".into(), 60000));
        manager.subscribe(SubscriptionConfig::on_change("sensor.data".into()));

        manager.sample_periodic(&context);
        assert_eq!(manager.get_stats().total_points, 1);
        assert_eq!(manager.pending_count(), 1);
        manager.sample_periodic(&context);
        assert_eq!(manager.get_stats().total_points, 1);
        manager.last_values.lock().unwrap().get_mut("sensor").unwrap().2 -= 60_000_000;
        manager.sample_periodic(&context);
        assert_eq!(manager.get_stats().total_points, 2);
        let last = manager.last_values.lock().unwrap();
        assert!(last["sensor"].0.equals(&DataValue::Int(42)));
        assert_eq!(last["sensor"].1, Quality::Good);
    }

    #[test]
    fn test_io_json_preserves_data_and_quality() {
        for (data, expected) in [
            (serde_json::json!(23.5), DataValue::Float(23.5)),
            (serde_json::json!(42), DataValue::Int(42)),
            (serde_json::json!(true), DataValue::Bool(true)),
            (
                serde_json::json!("running"),
                DataValue::String("running".to_string()),
            ),
        ] {
            for (code, expected_quality) in [
                (0, Quality::Good),
                (0x8000_0000_i64, Quality::Bad),
                (0x4000_0000_i64, Quality::Uncertain),
            ] {
                let json = serde_json::json!({ "data": data, "quality": code, "timestamp": 123 });
                let (value, quality) = HistorianManager::json_to_sample(&json).unwrap();
                let actual = HistorianManager::value_to_datavalue(&value).unwrap();
                assert!(actual.equals(&expected));
                assert_eq!(quality, expected_quality);
                let point =
                    DataPoint::from_path_value("sensor.temperature".to_string(), actual, quality);
                assert!(point.to_ilp().contains(&format!("quality={}i", code)));
            }
        }
        assert!(HistorianManager::json_to_sample(&serde_json::json!({ "other": 1 })).is_none());
        assert!(HistorianManager::json_to_sample(&serde_json::Value::Null).is_none());
    }

    #[test]
    fn test_io_quality_change_bypasses_deadband() {
        let manager =
            HistorianManager::new("127.0.0.1:1".to_string(), 100, Duration::from_secs(60));
        let mut subscription = SubscriptionConfig::on_change("sensor.temperature".to_string());
        subscription.deadband = Some(Deadband::Absolute(100.0));
        manager.subscribe(subscription);
        for code in [0, 0, 0x8000_0000_i64, 0x4000_0000_i64] {
            manager.record_json_value(
                "sensor.temperature".to_string(),
                &serde_json::json!({
                    "data": 23.5, "quality": code
                }),
            );
        }
        assert_eq!(manager.get_stats().total_points, 3);
        let last_values = manager.last_values.lock().unwrap();
        let (data, quality, _) = &last_values["sensor.temperature"];
        assert!(data.equals(&DataValue::Float(23.5)));
        assert_eq!(*quality, Quality::Uncertain);
    }

    #[test]
    fn test_opcua_quality_codes_and_legacy_values() {
        assert_eq!(Quality::Good as u32, 0);
        assert_eq!(Quality::Uncertain as u32, 1_073_741_824);
        assert_eq!(Quality::Bad as u32, 2_147_483_648);
        for (code, expected) in [
            (0, Quality::Good),
            (0x0030_0000, Quality::Good),
            (0x4090_0000, Quality::Uncertain),
            (0x803a_0000, Quality::Bad),
            (1, Quality::Bad),
            (2, Quality::Uncertain),
            (-1, Quality::Bad),
            (0x1_0000_0000, Quality::Bad),
        ] {
            assert_eq!(Quality::from_status_code(code), expected);
        }
    }

    #[test]
    fn test_deadband_absolute() {
        let old = DataValue::Float(10.0);
        let new1 = DataValue::Float(10.3);
        let new2 = DataValue::Float(10.6);

        let deadband = Deadband::Absolute(0.5);

        assert!(!HistorianManager::exceeds_deadband(&old, &new1, &deadband));
        assert!(HistorianManager::exceeds_deadband(&old, &new2, &deadband));
    }

    #[test]
    fn test_deadband_percent() {
        let old = DataValue::Float(100.0);
        let new1 = DataValue::Float(104.0); // 4%
        let new2 = DataValue::Float(106.0); // 6%

        let deadband = Deadband::Percent(5.0);

        assert!(!HistorianManager::exceeds_deadband(&old, &new1, &deadband));
        assert!(HistorianManager::exceeds_deadband(&old, &new2, &deadband));
    }

    #[test]
    fn test_subscription_management() {
        // Adresse bidon (pas le port QuestDB par défaut 9009) : `HistorianManager::new`
        // démarre un vrai thread d'écriture en arrière-plan, inutile de le pointer sur une
        // instance QuestDB réelle pour un test qui ne fait que s'abonner/désabonner.
        let manager = HistorianManager::new("127.0.0.1:1".to_string(), 100, Duration::from_secs(1));

        let config = SubscriptionConfig::on_change("test.path".to_string());
        manager.subscribe(config);

        assert_eq!(manager.list_subscriptions().len(), 1);

        manager.unsubscribe("test.path");
        assert_eq!(manager.list_subscriptions().len(), 0);
    }
}
