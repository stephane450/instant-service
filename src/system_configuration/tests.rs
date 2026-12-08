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
//! Tests métier de validation et des garanties de persistance, sans couche HTTP.

use super::store::{read_at, save_at};
use super::validation::validate;
use super::*;
use crate::{opcua::OpcuaServerConfig, rest::config::ServerConfig};
fn server() -> Value {
    serde_json::to_value(ServerConfig::default()).unwrap()
}
fn opcua() -> Value {
    serde_json::to_value(OpcuaServerConfig::default()).unwrap()
}

#[test]
fn persistent_login_duration_validates_bounds_and_legacy_default() {
    let mut config = server();
    config["security"]
        .as_object_mut()
        .unwrap()
        .remove("persistent_login_max_duration_hours");
    let parsed: ServerConfig = serde_json::from_value(config.clone()).unwrap();
    assert_eq!(parsed.security.persistent_login_max_duration_hours, 168);
    for hours in [0, 8761, u64::MAX] {
        config["security"]["persistent_login_max_duration_hours"] = hours.into();
        assert!(validate(ConfigurationKind::Server, &config).is_err());
    }
    for hours in [1, 168, 8760] {
        config["security"]["persistent_login_max_duration_hours"] = hours.into();
        assert!(validate(ConfigurationKind::Server, &config).is_ok());
    }
}

#[test]
fn save_preserves_extensions_and_backs_up_exact_previous_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("server_config.json");
    let mut config = server();
    config["extension"] = serde_json::json!({"custom": true});
    config["server"]["extension"] = "keep".into();
    let before = serde_json::to_vec(&config).unwrap();
    std::fs::write(&path, &before).unwrap();
    let loaded = read_at(&path, ConfigurationKind::Server).unwrap();
    let mut edited = loaded.config.clone();
    edited["server"]["port"] = 4321.into();
    edited.as_object_mut().unwrap().remove("extension");
    let saved = save_at(
        &path,
        ConfigurationKind::Server,
        ConfigurationUpdate {
            config: edited,
            revision: loaded.revision,
        },
    )
    .unwrap();
    assert_eq!(saved.config["server"]["port"], 4321);
    assert_eq!(saved.config["extension"]["custom"], true);
    assert_eq!(saved.config["server"]["extension"], "keep");
    assert_eq!(
        std::fs::read(path.with_extension("json.bak")).unwrap(),
        before
    );
    assert_eq!(
        saved.revision,
        read_at(&path, ConfigurationKind::Server).unwrap().revision
    );
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
}
#[test]
fn invalid_or_stale_save_never_changes_configuration_or_backup() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("server_config.json");
    let before = serde_json::to_vec(&server()).unwrap();
    std::fs::write(&path, &before).unwrap();
    let mut invalid = server();
    invalid["server"]["port"] = 0.into();
    assert!(matches!(
        save_at(
            &path,
            ConfigurationKind::Server,
            ConfigurationUpdate {
                config: invalid,
                revision: read_at(&path, ConfigurationKind::Server).unwrap().revision
            }
        ),
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        save_at(
            &path,
            ConfigurationKind::Server,
            ConfigurationUpdate {
                config: server(),
                revision: "stale".into()
            }
        ),
        Err(Error::Conflict)
    ));
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert!(!path.with_extension("json.bak").exists());
}
#[test]
fn missing_opcua_file_can_be_created_with_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config/opcua_server_config.json");
    let loaded = read_at(&path, ConfigurationKind::Opcua).unwrap();
    assert_eq!(loaded.config["enabled"], false);
    save_at(
        &path,
        ConfigurationKind::Opcua,
        ConfigurationUpdate {
            config: loaded.config,
            revision: loaded.revision,
        },
    )
    .unwrap();
    assert!(path.exists());
    assert!(!path.with_extension("json.bak").exists());
}
#[test]
fn legacy_read_fills_defaults_without_writing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("server_config.json");
    let mut config = server();
    config.as_object_mut().unwrap().remove("ui");
    config["modules"].as_object_mut().unwrap().remove("debug");
    let before = serde_json::to_vec(&config).unwrap();
    std::fs::write(&path, &before).unwrap();
    let loaded = read_at(&path, ConfigurationKind::Server).unwrap();
    assert_eq!(loaded.config["ui"]["default_language"], "fr");
    assert_eq!(loaded.config["modules"]["debug"], true);
    assert_eq!(std::fs::read(&path).unwrap(), before);
}
#[test]
fn validates_security_endpoint_and_cors_combinations() {
    assert!(validate(ConfigurationKind::Server, &server()).is_ok());
    assert!(validate(ConfigurationKind::Opcua, &opcua()).is_ok());
    for (path, value) in [
        ("endpoint", Value::from("opc.tcp://localhost:99999")),
        ("endpoint", Value::from("http://localhost:4840")),
        ("endpoint", Value::from("opc.tcp://localhost:4840/path")),
        ("namespace_uri", Value::from("invalid")),
        ("uncertain_after_secs", Value::from(0)),
        ("uncertain_after_secs", Value::from(3601)),
    ] {
        let mut c = opcua();
        c[path] = value;
        assert!(validate(ConfigurationKind::Opcua, &c).is_err());
    }
    let mut c = opcua();
    c["uncertain_after_secs"] = 3.into();
    assert!(validate(ConfigurationKind::Opcua, &c).is_ok());
    // Un fichier antérieur sans ce champ garde le seuil par défaut.
    c.as_object_mut().unwrap().remove("uncertain_after_secs");
    let config: OpcuaServerConfig = serde_json::from_value(c).unwrap();
    assert_eq!(config.uncertain_after_secs, 10);
    let mut c = opcua();
    c["security"]["policy"] = "Basic256Sha256".into();
    assert!(validate(ConfigurationKind::Opcua, &c).is_err());
    c["security"]["mode"] = "SignAndEncrypt".into();
    c["security"]["allow_anonymous"] = false.into();
    c["enabled"] = true.into();
    assert!(validate(ConfigurationKind::Opcua, &c).is_ok());
    c["security"]["mode"] = "Sign".into();
    assert!(validate(ConfigurationKind::Opcua, &c).is_err());
    let mut c = server();
    c["cors"]["allow_origin"] = "https://example.com".into();
    assert!(validate(ConfigurationKind::Server, &c).is_err());
    c["cors"]["allow_methods"] = "GET, POST".into();
    c["cors"]["allow_headers"] = "Content-Type".into();
    assert!(validate(ConfigurationKind::Server, &c).is_ok());
    c["cors"]["allow_origin"] = "https://example.com/path".into();
    assert!(validate(ConfigurationKind::Server, &c).is_err());
    let mut c = server();
    c["ui"]["default_language"] = "de".into();
    assert!(validate(ConfigurationKind::Server, &c).is_err());
}
#[test]
fn empty_or_malformed_files_are_not_replaced_by_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("opcua_server_config.json");
    for content in ["", "{invalid"] {
        std::fs::write(&path, content).unwrap();
        assert!(read_at(&path, ConfigurationKind::Opcua).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), content);
    }
}

#[test]
fn backup_failure_keeps_original_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("server_config.json");
    let before = serde_json::to_vec(&server()).unwrap();
    std::fs::write(&path, &before).unwrap();
    std::fs::create_dir(path.with_extension("json.bak")).unwrap();
    assert!(save_at(
        &path,
        ConfigurationKind::Server,
        ConfigurationUpdate {
            config: server(),
            revision: read_at(&path, ConfigurationKind::Server).unwrap().revision
        }
    )
    .is_err());
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
}

/// Les chemins de l’IA doivent rester bruts sur disque : leur adaptation relève du démarrage.
#[test]
fn ai_settings_validate_ranges_and_preserve_paths() {
    let config = serde_json::to_value(crate::ai::AiConfig::default()).unwrap();
    assert!(validate(ConfigurationKind::Ai, &config).is_ok());
    for (field, invalid) in [
        ("chunk_size", serde_json::json!(0)),
        ("chunk_overlap", serde_json::json!(512)),
        ("min_similarity", serde_json::json!(1.1)),
        ("min_similarity_knowledge", serde_json::json!(-0.1)),
        ("bm25_weight", serde_json::json!(1.5)),
        ("bm25_k1", serde_json::json!(0)),
        ("supported_formats", serde_json::json!(["docx"])),
        ("ollama_url", serde_json::json!("not-an-url")),
    ] {
        let mut invalid_config = config.clone();
        invalid_config[field] = invalid;
        assert!(
            validate(ConfigurationKind::Ai, &invalid_config).is_err(),
            "{field}"
        );
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ai_config.json");
    let loaded = read_at(&path, ConfigurationKind::Ai).unwrap();
    save_at(
        &path,
        ConfigurationKind::Ai,
        ConfigurationUpdate {
            config: loaded.config,
            revision: loaded.revision,
        },
    )
    .unwrap();
    let saved: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(saved["to_ingest_path"], "documents/to_ingest");
}

#[test]
fn historian_settings_remove_legacy_subscriptions_and_preserve_unknown_fields() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("historian_config.json");
    let mut config =
        serde_json::to_value(crate::historian::config::HistorianConfig::default()).unwrap();
    // Les extensions de configuration restent disponibles après la migration.
    config["extension"] = serde_json::json!({"note": "preserve"});
    config["subscriptions"] = serde_json::json!([{
        "path": "plant.temperature", "mode": "OnChange", "deadband": {"Absolute": 0.5},
        "enabled": true, "extension": "preserve",
    }]);
    let before = serde_json::to_vec(&config).unwrap();
    std::fs::write(&path, &before).unwrap();
    let loaded = read_at(&path, ConfigurationKind::Historian).unwrap();
    assert!(loaded.config.get("subscriptions").is_none());
    let mut edited = loaded.config;
    edited["questdb"]["pool"]["max_size"] = 8.into();
    let result = save_at(
        &path,
        ConfigurationKind::Historian,
        ConfigurationUpdate {
            config: edited,
            revision: loaded.revision,
        },
    )
    .unwrap();
    assert!(result.config.get("subscriptions").is_none());
    let saved: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert!(saved.get("subscriptions").is_none());
    assert_eq!(saved["extension"], config["extension"]);
    assert_eq!(saved["questdb"]["pool"]["max_size"], 8);
    assert_eq!(
        std::fs::read(path.with_extension("json.bak")).unwrap(),
        before
    );
    let mut malicious = result.config;
    malicious["subscriptions"] = serde_json::json!([]);
    assert!(matches!(
        save_at(
            &path,
            ConfigurationKind::Historian,
            ConfigurationUpdate {
                config: malicious,
                revision: result.revision
            }
        ),
        Err(Error::Invalid(_))
    ));
    let unchanged: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(unchanged, saved);
}

#[test]
fn historian_settings_reuse_startup_validation_and_create_missing_file() {
    let mut config =
        serde_json::to_value(crate::historian::config::HistorianConfig::default()).unwrap();
    assert!(validate(ConfigurationKind::Historian, &config).is_ok());
    config["questdb"]["pool"]["max_size"] = 0.into();
    assert!(validate(ConfigurationKind::Historian, &config).is_err());
    config["questdb"]["pool"]["max_size"] = 4.into();
    config["questdb"]["pg_address"] = "localhost:99999".into();
    assert!(validate(ConfigurationKind::Historian, &config).is_err());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("historian_config.json");
    let loaded = read_at(&path, ConfigurationKind::Historian).unwrap();
    assert!(loaded.config.get("subscriptions").is_none());
    save_at(
        &path,
        ConfigurationKind::Historian,
        ConfigurationUpdate {
            config: loaded.config,
            revision: loaded.revision,
        },
    )
    .unwrap();
    let saved: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert!(saved.get("subscriptions").is_none());
}
