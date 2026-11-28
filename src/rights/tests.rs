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
//! Tests unitaires du modèle de droits/profils (src/rights.rs)

use super::*;
use tempfile::TempDir;

#[test]
fn builtin_right_id_format() {
    let right = BuiltinRight::new(Module::Schedulers, "edit_holidays", "", false);
    assert_eq!(right.id(), "schedulers.edit_holidays");
}

#[test]
fn catalog_all_ids_are_unique() {
    let ids: Vec<String> = BuiltinRightsCatalog::all().iter().map(|r| r.id()).collect();
    let unique: BTreeSet<String> = ids.iter().cloned().collect();
    assert_eq!(ids.len(), unique.len());
}

#[test]
fn catalog_all_rights_have_description() {
    assert!(BuiltinRightsCatalog::all()
        .iter()
        .all(|r| !r.description.is_empty()));
}

#[test]
fn loading_profiles_preserves_stored_rights_without_implicit_migration() {
    let mut cfg = RightsConfig::default();
    cfg.profiles.push(Profile {
        name: "op".to_string(),
        description: String::new(),
        builtin_rights: [
            "designer.write_variables",
            "editor.call_functions",
            "schedulers.view",
            "obsolete.right",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect(),
        custom_rights: BTreeSet::new(),
    });
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("rights.json");
    cfg.save_to(&path).unwrap();
    let loaded = RightsConfig::load_or_create_at(&path);
    assert_eq!(
        loaded.profiles[0].builtin_rights,
        cfg.profiles[0].builtin_rights
    );
}

#[test]
fn catalog_for_module_filters_correctly() {
    let rights = BuiltinRightsCatalog::for_module(Module::Admin);
    assert!(!rights.is_empty());
    assert!(rights.iter().all(|r| r.module == Module::Admin));
}

#[test]
fn catalog_exists_checks_id() {
    assert!(BuiltinRightsCatalog::exists("admin.manage_profiles"));
    let persistent = BuiltinRightsCatalog::all()
        .into_iter()
        .find(|right| right.id() == "security.persistent_login")
        .unwrap();
    assert!(persistent.is_warning_flag());
    assert!(!BuiltinRightsCatalog::exists("admin.does_not_exist"));
}

#[test]
fn profile_has_builtin_and_custom() {
    let mut profile = Profile {
        name: "operateur".to_string(),
        description: String::new(),
        builtin_rights: BTreeSet::new(),
        custom_rights: BTreeSet::new(),
    };
    let right = BuiltinRight::new(Module::Schedulers, "view", "", false);
    assert!(!profile.has_builtin(&right));

    profile.builtin_rights.insert(right.id());
    profile.custom_rights.insert("pilote_chaudiere".to_string());

    assert!(profile.has_builtin(&right));
    assert!(profile.has_custom("pilote_chaudiere"));
    assert!(!profile.has_custom("autre_droit"));
}

#[test]
fn rights_config_load_or_create_defaults_when_missing() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("rights_config.json");

    let cfg = RightsConfig::load_or_create_at(&path);
    assert!(cfg.profiles.is_empty());
    assert!(cfg.custom_rights.is_empty());
    assert!(path.exists());
}

#[test]
fn rights_config_save_and_reload_roundtrip() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("rights_config.json");

    let mut cfg = RightsConfig::default();
    cfg.custom_rights.push(CustomRight {
        name: "pilote_chaudiere".to_string(),
        description: "Piloter la chaudière".to_string(),
    });
    let mut profile = Profile {
        name: "operateur".to_string(),
        description: "Opérateur terrain".to_string(),
        builtin_rights: BTreeSet::new(),
        custom_rights: BTreeSet::new(),
    };
    profile
        .builtin_rights
        .insert(BuiltinRight::new(Module::Schedulers, "view", "", false).id());
    profile.custom_rights.insert("pilote_chaudiere".to_string());
    cfg.profiles.push(profile);

    cfg.save_to(&path).unwrap();

    let reloaded = RightsConfig::load_or_create_at(&path);
    assert_eq!(
        reloaded.custom_right_names(),
        vec!["pilote_chaudiere".to_string()]
    );
    let reloaded_profile = reloaded.profile("operateur").expect("profil attendu");
    assert!(reloaded_profile.has_builtin(&BuiltinRight::new(
        Module::Schedulers,
        "view",
        "",
        false
    )));
    assert!(reloaded_profile.has_custom("pilote_chaudiere"));
}

#[test]
fn rights_config_invalid_json_falls_back_to_default() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("rights_config.json");
    std::fs::write(&path, "not valid json").unwrap();

    let cfg = RightsConfig::load_or_create_at(&path);
    assert!(cfg.profiles.is_empty());
    assert!(cfg.custom_rights.is_empty());
}

#[test]
fn energy_data_permissions_are_declared_without_granting_them_to_meter_editors() {
    assert!(BuiltinRightsCatalog::exists("energy.import_readings"));
    assert!(BuiltinRightsCatalog::exists("energy.edit_readings"));
    let profile = Profile {
        name: "gestionnaire".into(),
        description: String::new(),
        builtin_rights: ["energy.view".to_string(), "energy.edit_meters".to_string()]
            .into_iter()
            .collect(),
        custom_rights: BTreeSet::new(),
    };
    assert!(!profile.builtin_rights.contains("energy.import_readings"));
    assert!(!profile.builtin_rights.contains("energy.edit_readings"));
}
