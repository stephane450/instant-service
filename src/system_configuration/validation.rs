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
//! Validation sémantique des paramètres effectivement acceptés par les serveurs.
//!
//! La désérialisation contrôle les types ; les fonctions suivantes contrôlent les
//! combinaisons et les contraintes du démarrage. Le JSON original reste conservé
//! par le stockage pour ne pas supprimer ses éventuelles extensions.

use super::{bad, ConfigurationKind, Error};
use crate::{
    ai::AiConfig,
    historian::config::HistorianConfig,
    opcua::OpcuaServerConfig,
    rest::config::{CorsSettings, ServerConfig},
    rights::rate_limit::LoginRateLimitConfig,
};
use reqwest::{
    header::{HeaderName, HeaderValue},
    Method,
};
use serde_json::Value;

// Borne également les durées acceptées par les formulaires (en secondes).
const MAX_LOGIN_DURATION_SECONDS: u64 = 31_536_000;

/// Répartit explicitement les règles ; un nom inconnu n’est jamais traité comme OPC UA.
pub(super) fn validate(kind: ConfigurationKind, value: &Value) -> Result<(), Error> {
    match kind {
        ConfigurationKind::Server => validate_server(value),
        ConfigurationKind::Opcua => validate_opcua(value),
        ConfigurationKind::Ai => validate_ai(value),
        ConfigurationKind::Historian => validate_historian(value),
    }
}

fn nonempty(value: &str, field: &str) -> Result<(), Error> {
    if value.trim().is_empty() {
        Err(bad(format!("{field} : valeur obligatoire")))
    } else {
        Ok(())
    }
}

/// Vérifie les paramètres réseau, d’interface et de sécurité du serveur web.
fn validate_server(value: &Value) -> Result<(), Error> {
    let config: ServerConfig =
        serde_json::from_value(value.clone()).map_err(|e| bad(e.to_string()))?;
    nonempty(&config.server.host, "server.host")?;
    if config.server.host.parse::<std::net::IpAddr>().is_err() {
        return Err(bad("server.host : adresse IPv4 ou IPv6 attendue"));
    }
    if config.server.port == 0 {
        return Err(bad("server.port : port attendu entre 1 et 65535"));
    }
    if !matches!(value["ui"]["default_language"].as_str(), Some("fr" | "en")) {
        return Err(bad("ui.default_language : fr ou en attendu"));
    }
    nonempty(
        &config.security.certificate_path,
        "security.certificate_path",
    )?;
    nonempty(
        &config.security.private_key_path,
        "security.private_key_path",
    )?;
    validate_login_rate_limit(&config.security.login_rate_limit)?;
    if !(1..=crate::rights::persistent::MAX_HOURS)
        .contains(&config.security.persistent_login_max_duration_hours)
    {
        return Err(bad(
            "security.persistent_login_max_duration_hours : entre 1 et 8760 heures",
        ));
    }
    validate_cors(&config.cors)?;
    Ok(())
}

/// Évite les durées nulles ou excessives avant leur utilisation par le limiteur.
fn validate_login_rate_limit(limits: &LoginRateLimitConfig) -> Result<(), Error> {
    if limits.max_attempts == 0 || limits.window_seconds == 0 || limits.lockout_seconds == 0 {
        return Err(bad(
            "security.login_rate_limit : les limites doivent être strictement positives",
        ));
    }
    if limits.window_seconds > MAX_LOGIN_DURATION_SECONDS
        || limits.lockout_seconds > MAX_LOGIN_DURATION_SECONDS
    {
        return Err(bad("security.login_rate_limit : les durées ne doivent pas dépasser un an (31536000 secondes)"));
    }
    Ok(())
}

/// Utilise les mêmes types HTTP que la construction de la couche CORS dans rest.rs.
fn validate_cors(cors: &CorsSettings) -> Result<(), Error> {
    for (field, text) in [
        ("allow_origin", &cors.allow_origin),
        ("allow_methods", &cors.allow_methods),
        ("allow_headers", &cors.allow_headers),
    ] {
        nonempty(text, &format!("cors.{field}"))?;
        if text.trim() == "*" {
            continue;
        }
        for item in text.split(',').map(str::trim) {
            let valid = match field {
                "allow_methods" => item.parse::<Method>().is_ok(),
                "allow_headers" => item.parse::<HeaderName>().is_ok(),
                _ => {
                    item.parse::<HeaderValue>().is_ok()
                        && reqwest::Url::parse(item).is_ok_and(|u| {
                            matches!(u.scheme(), "http" | "https")
                                && u.host_str().is_some()
                                && u.path() == "/"
                                && u.query().is_none()
                                && u.fragment().is_none()
                                && u.username().is_empty()
                                && u.password().is_none()
                        })
                }
            };
            if item.is_empty() || !valid {
                return Err(bad(format!("cors.{field} : valeur invalide « {item} »")));
            }
        }
    }
    // tower-http interdit les jokers méthodes/en-têtes avec credentials.
    if cors.allow_origin.trim() != "*"
        && (cors.allow_methods.trim() == "*" || cors.allow_headers.trim() == "*")
    {
        return Err(bad("cors : avec des origines explicites, renseigner aussi les méthodes et en-têtes explicitement"));
    }
    Ok(())
}

/// Valide limits’identité, le transport et les modes d’authentification OPC UA.
fn validate_opcua(value: &Value) -> Result<(), Error> {
    let config: OpcuaServerConfig =
        serde_json::from_value(value.clone()).map_err(|e| bad(e.to_string()))?;
    nonempty(&config.server_name, "server_name")?;
    nonempty(&config.namespace_uri, "namespace_uri")?;
    if reqwest::Url::parse(&config.namespace_uri).is_err() {
        return Err(bad("namespace_uri : URI absolue attendue"));
    }
    validate_opcua_endpoint(&config.endpoint)?;
    if !(1..=3600).contains(&config.uncertain_after_secs) {
        return Err(bad("uncertain_after_secs : entre 1 et 3600 secondes"));
    }
    // Les comptes utilisateurs ne sont proposés que sur un transport chiffré.
    // Les autres modes restent possibles avec un accès anonyme explicite.
    let secure = matches!(config.security.mode.as_str(), "Sign" | "SignAndEncrypt")
        && matches!(
            config.security.policy.as_str(),
            "Basic128Rsa15" | "Basic256" | "Basic256Sha256"
        );
    if !(secure || config.security.mode == "None" && config.security.policy == "None") {
        return Err(bad(
            "security : combinaison mode/politique non prise en charge",
        ));
    }
    if config.enabled
        && !config.security.allow_anonymous
        && config.security.mode != "SignAndEncrypt"
    {
        return Err(bad(
            "security.mode : SignAndEncrypt requis pour les connexions authentifiées",
        ));
    }
    if config.security.anonymous_write && !config.security.allow_anonymous {
        return Err(bad(
            "security.anonymous_write : activer aussi les connexions anonymes",
        ));
    }
    for (field, path) in [
        ("certificate_path", config.security.certificate_path),
        ("private_key_path", config.security.private_key_path),
    ] {
        if path.as_ref().is_some_and(|p| p.as_os_str().is_empty()) {
            return Err(bad(format!(
                "security.{field} : chemin vide, utiliser null pour la valeur automatique"
            )));
        }
    }
    Ok(())
}

/// Suit le parseur actuel de opcua/server.rs : hôte:port, sans IPv6 ni chemin.
fn validate_opcua_endpoint(endpoint: &str) -> Result<(), Error> {
    let address = endpoint
        .strip_prefix("opc.tcp://")
        .ok_or_else(|| bad("endpoint : protocole opc.tcp:// attendu"))?;
    let parts: Vec<_> = address.split(':').collect();
    if parts.len() != 2
        || parts[0].is_empty()
        || parts[0]
            .chars()
            .any(|ch| !(ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-')))
        || parts[1].parse::<u16>().ok().filter(|p| *p > 0).is_none()
    {
        return Err(bad(
            "endpoint : format opc.tcp://hote:port attendu (port entre 1 et 65535)",
        ));
    }
    Ok(())
}

/// Contrôle une URL de service sans la contacter ni exposer de secret dans le formulaire.
fn validate_http_url(value: &str, field: &str) -> Result<(), Error> {
    if !reqwest::Url::parse(value).is_ok_and(|url| {
        matches!(url.scheme(), "http" | "https")
            && url.host_str().is_some()
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
    }) {
        return Err(bad(format!("{field} : URL HTTP(S) valide attendue")));
    }
    Ok(())
}

/// Reste compatible avec le parseur hôte:port du client PostgreSQL de l’historien.
fn validate_host_port(value: &str, field: &str) -> Result<(), Error> {
    let valid = value.split_once(':').is_some_and(|(host, port)| {
        !host.is_empty()
            && host
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-'))
            && port.parse::<u16>().is_ok_and(|port| port > 0)
    });
    if !valid {
        return Err(bad(format!(
            "{field} : hôte:port attendu, port entre 1 et 65535"
        )));
    }
    Ok(())
}

/// Valide les paramètres de découpage et de recherche avant le prochain démarrage.
/// Ne résout pas les chemins : AiConfig::adapt_paths le fait au chargement du module.
fn validate_ai(value: &Value) -> Result<(), Error> {
    let config: AiConfig =
        serde_json::from_value(value.clone()).map_err(|error| bad(error.to_string()))?;
    for (field, value) in [
        ("to_ingest_path", &config.to_ingest_path),
        ("indexed_path", &config.indexed_path),
        ("database_path", &config.database_path),
        ("tokenizer_path", &config.tokenizer_path),
        ("ollama_model", &config.ollama_model),
        ("embedding_model", &config.embedding_model),
    ] {
        nonempty(value, field)?;
    }
    validate_http_url(&config.ollama_url, "ollama_url")?;
    if config.chunk_size == 0 || config.chunk_overlap >= config.chunk_size {
        return Err(bad(
            "chunk_overlap : doit être inférieur à chunk_size, qui doit être positif",
        ));
    }
    if config.top_k == 0 || config.top_k_knowledge == 0 || config.ollama_timeout_secs == 0 {
        return Err(bad(
            "top_k, top_k_knowledge et ollama_timeout_secs : valeurs positives requises",
        ));
    }
    for (field, value) in [
        ("min_similarity", config.min_similarity),
        ("min_similarity_knowledge", config.min_similarity_knowledge),
        ("bm25_weight", config.bm25_weight),
        ("bm25_b", config.bm25_b),
    ] {
        if !(0.0..=1.0).contains(&value) {
            return Err(bad(format!("{field} : valeur entre 0 et 1 attendue")));
        }
    }
    if !config.bm25_k1.is_finite() || config.bm25_k1 <= 0.0 {
        return Err(bad("bm25_k1 : valeur strictement positive attendue"));
    }
    if config.supported_formats.is_empty()
        || config
            .supported_formats
            .iter()
            .any(|format| !matches!(format.as_str(), "pdf" | "txt" | "md"))
    {
        return Err(bad(
            "supported_formats : sélectionner au moins un format parmi pdf, txt et md",
        ));
    }
    Ok(())
}

/// Réutilise les contraintes de démarrage de l’historien puis vérifie ses adresses.
/// La liste d’abonnements est préservée par le stockage et n’est pas éditée ici.
fn validate_historian(value: &Value) -> Result<(), Error> {
    let config: HistorianConfig =
        serde_json::from_value(value.clone()).map_err(|error| bad(error.to_string()))?;
    config.validate().map_err(bad)?;
    validate_host_port(&config.questdb.ilp_address, "questdb.ilp_address")?;
    validate_host_port(&config.questdb.pg_address, "questdb.pg_address")?;
    validate_http_url(&config.questdb.rest_url, "questdb.rest_url")?;
    if config.retention.enabled && config.retention.days == 0 {
        return Err(bad("retention.days : durée strictement positive attendue"));
    }
    Ok(())
}
