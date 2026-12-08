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
//! Handler WebSocket pour les connexions client

use super::manager::SubscriptionManager;
use super::metrics::WebSocketMetrics;
use super::observer::ContextObserver;
use super::protocol::*;
use crate::rest::auth_guard::AuthUser;
use crate::{
    context::Context,
    runtime::alarm::{CatalogEvent, CatalogVersion, ACKNOWLEDGE_RIGHT},
};
use axum::{
    extract::{
        ws::{Message, WebSocket},
        State, WebSocketUpgrade,
    },
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use futures::{sink::SinkExt, stream::StreamExt};
use std::sync::Arc;
use crate::lock::Mutex;
use uuid::Uuid;

/// État partagé du WebSocket
#[derive(Clone)]
pub struct WebSocketState {
    pub subscription_manager: Arc<SubscriptionManager>,
    pub metrics: Arc<WebSocketMetrics>,
    pub observer: Arc<ContextObserver>,
    pub context: Arc<Mutex<Context>>,
}

impl WebSocketState {
    pub fn new(buffer_size: usize, context: Arc<Mutex<Context>>) -> Self {
        Self {
            subscription_manager: Arc::new(SubscriptionManager::new(buffer_size)),
            metrics: Arc::new(WebSocketMetrics::new()),
            observer: Arc::new(ContextObserver::new(buffer_size)),
            context,
        }
    }
}

/// Anti Cross-Site WebSocket Hijacking : le navigateur envoie le cookie de session quel que
/// soit le site d'origine, on exige donc que `Origin` (s'il est présent) désigne ce serveur.
fn origin_matches_host(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) else {
        return true;
    };
    let Some(host) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) else {
        return false;
    };
    origin.split_once("://").map(|(_, rest)| rest) == Some(host)
}

/// Handler pour upgrade vers WebSocket
pub async fn websocket_handler(
    auth: AuthUser,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
    State(state): State<WebSocketState>,
    State(sessions): State<crate::rights::auth::SessionStore>,
) -> Response {
    if !origin_matches_host(&headers) {
        return (StatusCode::FORBIDDEN, "Origine non autorisée".to_string()).into_response();
    }
    if let Err(e) = auth.require_builtin("context.read_variables") {
        return e.into_response();
    }
    ws.on_upgrade(move |socket| handle_socket(socket, state, sessions, auth.session_id))
}

async fn acknowledge_alarm(
    state: &WebSocketState,
    auth: &AuthUser,
    id: uuid::Uuid,
) -> Result<(), String> {
    auth.require_builtin(ACKNOWLEDGE_RIGHT)
        .map_err(|(_, message)| message)?;
    let writer = {
        let context = state.context.lock().unwrap();
        let catalog = context.alarm_catalog.lock().unwrap();
        if !catalog.has_active_occurrence(id) {
            return Err("Cette occurrence n’est plus active".into());
        }
        catalog
            .writer()?
            .ok_or("Stockage SQLite des alarmes indisponible")?
    };
    // Attendre SQLite sans conserver les verrous du contexte ni du registre.
    let saved = writer.acknowledge(id, auth.username.clone()).await?;
    let context = state.context.lock().unwrap();
    let mut catalog = context.alarm_catalog.lock().unwrap();
    if let Some(event) = catalog.confirm_acknowledgement(saved) {
        context.notify_alarm_catalog(&catalog, event);
    }
    Ok(())
}

async fn alarm_snapshot(
    state: &WebSocketState,
) -> Result<
    (
        CatalogVersion,
        Vec<crate::runtime::alarm::Occurrence>,
    ),
    String,
> {
    let (version, alarms, pending) = {
        let context = state.context.lock().unwrap();
        let catalog = context.alarm_catalog.lock().unwrap();
        let pending = if let Some(writer) = catalog.writer()? {
            Some(
                writer
                    .request_flush()
                    .ok_or("Stockage SQLite des alarmes indisponible")?,
            )
        } else {
            None
        };
        (catalog.version, catalog.occurrences(), pending)
    };
    // Les données capturées ne sont envoyées qu’après validation des écritures de cette révision.
    if let Some(pending) = pending {
        tokio::time::timeout(std::time::Duration::from_secs(5), pending)
            .await
            .map_err(|_| "Stockage SQLite des alarmes occupé")?
            .map_err(|_| "Stockage SQLite des alarmes indisponible")?;
    }
    Ok((version, alarms))
}

async fn send_alarm_snapshot(
    state: &WebSocketState,
    tx: &tokio::sync::mpsc::UnboundedSender<ServerMessage>,
) -> Option<CatalogVersion> {
    match alarm_snapshot(state).await {
        Ok((version, alarms)) => {
            let _ = tx.send(ServerMessage::AlarmSnapshot {
                alarms,
                can_acknowledge: false,
            });
            Some(version)
        }
        Err(message) => {
            let _ = tx.send(ServerMessage::Error {
                code: "ALARM_STORE_UNAVAILABLE".into(),
                message,
            });
            None
        }
    }
}

async fn receive_observer_changes(
    receiver: &mut tokio::sync::broadcast::Receiver<Vec<VariableChangeEvent>>,
) -> Option<Vec<VariableChangeEvent>> {
    loop {
        match receiver.recv().await {
            Ok(changes) => return Some(changes),
            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
            Err(tokio::sync::broadcast::error::RecvError::Closed) => return None,
        }
    }
}

/// Gestion d'une connexion WebSocket individuelle
async fn handle_socket(
    socket: WebSocket,
    state: WebSocketState,
    sessions: crate::rights::auth::SessionStore,
    session_id: String,
) {
    let (mut sender, mut receiver) = socket.split();
    let client_id = Uuid::new_v4().to_string();

    // Enregistrer le client
    state
        .subscription_manager
        .register_client(client_id.clone());
    state.metrics.on_client_connected(client_id.clone());

    // Canal pour envoyer des messages au client depuis d'autres tâches
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<ServerMessage>();

    // S'abonner aux changements du context observer
    let mut observer_rx = state.observer.subscribe();
    let mut alarms_rx = state.observer.subscribe_alarms();
    let mut alarm_version: Option<CatalogVersion> = None;
    let client_id_observer = client_id.clone();
    let tx_observer = tx.clone();
    let sub_manager_observer = state.subscription_manager.clone();
    let metrics_observer = state.metrics.clone();

    // Tâche pour broadcaster les changements du context
    let observer_task = tokio::spawn(async move {
        while let Some(changes) = receive_observer_changes(&mut observer_rx).await {
            // Filtrer les changements pertinents pour ce client
            let subscriptions = sub_manager_observer.get_subscriptions(&client_id_observer);

            let relevant_changes: Vec<_> = changes
                .into_iter()
                .filter(|change| subscriptions.contains(&change.path))
                .collect();

            if !relevant_changes.is_empty() {
                // Publier dans le manager et récupérer l'event_id
                let event_id = sub_manager_observer.publish_change(relevant_changes.clone());

                let message = ServerMessage::VariableChange {
                    event_id,
                    timestamp: system_time_to_millis(std::time::SystemTime::now()),
                    changes: relevant_changes,
                };

                // Envoyer au client
                let _ = tx_observer.send(message);
                metrics_observer.on_event_sent(&client_id_observer, 0); // Taille calculée plus tard
            }
        }
    });

    // Tâche pour envoyer les messages au client
    let client_id_sender = client_id.clone();
    let metrics_sender = state.metrics.clone();
    let sender_state = state.clone();
    let sender_sessions = sessions.clone();
    let sender_session_id = session_id.clone();
    let mut sender_task = tokio::spawn(async move {
        while let Some(mut message) = rx.recv().await {
            // Aucun flux sortant ne doit entretenir la session ni contourner sa révocation.
            let Some(auth) =
                socket_auth(&sender_state, &sender_sessions, &sender_session_id, false).await
            else {
                break;
            };
            if let ServerMessage::AlarmSnapshot {
                can_acknowledge, ..
            } = &mut message
            {
                *can_acknowledge = auth.has_builtin(ACKNOWLEDGE_RIGHT);
            }
            {
                let context = sender_state.context.lock().unwrap();
                let visible = |path: &str| context.validate_external_path(path).is_ok();
                match &mut message {
                    ServerMessage::VariableChange { changes, .. } => {
                        changes.retain(|change| visible(&change.path));
                        if changes.is_empty() {
                            continue;
                        }
                    }
                    ServerMessage::Snapshot { variables, .. } => {
                        variables.retain(|variable| visible(&variable.path));
                    }
                    ServerMessage::Replay { events, .. } => {
                        let subscriptions = sender_state.subscription_manager.get_subscriptions(&client_id_sender);
                        for event in events.iter_mut() {
                            event.changes.retain(|change| subscriptions.contains(&change.path) && visible(&change.path));
                        }
                        events.retain(|event| !event.changes.is_empty());
                    }
                    _ => {}
                }
            }
            if let Ok(json) = serde_json::to_string(&message) {
                let bytes = json.len();

                if sender.send(Message::Text(json.into())).await.is_err() {
                    println!(
                        "[ERREUR] Erreur envoi message au client {}",
                        client_id_sender
                    );
                    break;
                }

                metrics_sender.on_event_sent(&client_id_sender, bytes);
            }
        }
    });

    // Boucle principale de réception des messages du client
    let mut validity_tick = tokio::time::interval(std::time::Duration::from_secs(1));
    loop {
        let message = tokio::select! {
            _ = &mut sender_task => { break; }
            _ = validity_tick.tick() => {
                if socket_auth(&state, &sessions, &session_id, false).await.is_none() { break; }
                continue;
            }
            event = alarms_rx.recv(), if alarm_version.is_some() => {
                use tokio::sync::broadcast::error::RecvError;
                let previous = alarm_version.unwrap();
                match event {
                    Ok(CatalogEvent::Changed(version, updates)) => {
                        if version.generation == previous.generation && version.revision > previous.revision {
                            // Les données de l’occurrence disparue restent dans l’historique.
                            let (upserts, disappeared): (Vec<_>, Vec<_>) =
                                updates.into_iter().partition(|row| row.alarm.active);
                            let removed = disappeared.into_iter().map(|row| row.id).collect();
                            let _ = tx.send(ServerMessage::AlarmChanges { upserts, removed });
                            alarm_version = Some(version);
                        }
                    }
                    Ok(CatalogEvent::Replaced) | Err(RecvError::Lagged(_)) => {
                        // S’abonner avant la lecture pour recevoir les modifications concurrentes.
                        // La révision permet ensuite d’ignorer celles déjà incluses dans l’instantané.
                        alarms_rx = state.observer.subscribe_alarms();
                        alarm_version = send_alarm_snapshot(&state, &tx).await;
                    }
                    Err(RecvError::Closed) => alarm_version = None,
                }
                continue;
            }
            message = receiver.next() => message,
        };
        let Some(Ok(message)) = message else {
            break;
        };
        let Some(auth) = socket_auth(&state, &sessions, &session_id, true).await else {
            break;
        };
        let can_write = auth.has_builtin("context.write_variables");
        if let Message::Text(text) = message {
            if let Ok(client_msg) = serde_json::from_str::<ClientMessage>(&text) {
                match client_msg {
                    ClientMessage::SubscribeAlarms => {
                        alarms_rx = state.observer.subscribe_alarms();
                        alarm_version = send_alarm_snapshot(&state, &tx).await;
                    }
                    ClientMessage::UnsubscribeAlarms => alarm_version = None,
                    ClientMessage::AcknowledgeAlarm { id } => {
                        let error = acknowledge_alarm(&state, &auth, id).await.err();
                        let _ = tx.send(ServerMessage::AlarmAcknowledged { id, error });
                    }
                    message => {
                        handle_client_message(message, &client_id, &state, &tx, can_write).await
                    }
                }
            } else {
                let error = ServerMessage::Error {
                    code: "INVALID_MESSAGE".to_string(),
                    message: "Message JSON invalide".to_string(),
                };
                let _ = tx.send(error);
            }
        } else if let Message::Close(_) = message {
            break;
        }
    }

    // Cleanup
    state.subscription_manager.unregister_client(&client_id);
    state.metrics.on_client_disconnected(&client_id);

    observer_task.abort();
    sender_task.abort();
}

/// Réévalue la session et les droits pour tous les modes de connexion.
/// Les refus ferment le flux ; les erreurs ne conservent jamais les anciens droits.
async fn socket_auth(
    state: &WebSocketState,
    sessions: &crate::rights::auth::SessionStore,
    id: &str,
    touch: bool,
) -> Option<AuthUser> {
    let auth = AuthUser::from_session(&state.context, sessions, id, touch)
        .await
        .ok()?;
    auth.require_builtin("context.read_variables").ok()?;
    Some(auth)
}

/// Traitement des messages après validation de la session et des droits.
async fn handle_client_message(
    message: ClientMessage,
    client_id: &str,
    state: &WebSocketState,
    tx: &tokio::sync::mpsc::UnboundedSender<ServerMessage>,
    can_write: bool,
) {
    match message {
        ClientMessage::SubscribeAlarms
        | ClientMessage::UnsubscribeAlarms
        | ClientMessage::AcknowledgeAlarm { .. } => return,
        ClientMessage::Subscribe { paths, .. } => {
            let validation = {
                let ctx = state.context.lock().unwrap();
                paths
                    .iter()
                    .try_for_each(|path| ctx.validate_external_path(path))
            };
            if let Err(error) = validation {
                let _ = tx.send(ServerMessage::SubscribeAck {
                    client_id: client_id.to_string(),
                    paths,
                    success: false,
                    error: Some(error),
                });
                return;
            }
            match state
                .subscription_manager
                .subscribe(client_id, paths.clone())
            {
                Ok(_) => {
                    state.metrics.update_subscriptions(client_id, paths.clone());

                    let ack = ServerMessage::SubscribeAck {
                        client_id: client_id.to_string(),
                        paths: paths.clone(),
                        success: true,
                        error: None,
                    };
                    let _ = tx.send(ack);

                    // Envoyer un snapshot initial des valeurs actuelles
                    let ctx = state.context.lock().unwrap();
                    let mut initial_changes = Vec::new();

                    for path in &paths {
                        if let Some(json_value) = ctx.get_value_by_path(path)
                            .and_then(|value| Context::published_value_to_json(&ctx.templates, &value, 0).ok())
                        {
                            initial_changes.push(VariableChangeEvent {
                                path: path.clone(),
                                value: json_value,
                                old_value: None,
                            });
                        }
                    }

                    drop(ctx); // Libérer le lock

                    if !initial_changes.is_empty() {
                        let snapshot = ServerMessage::VariableChange {
                            event_id: 0, // ID 0 pour snapshot initial
                            timestamp: system_time_to_millis(std::time::SystemTime::now()),
                            changes: initial_changes,
                        };
                        let _ = tx.send(snapshot);
                    }
                }
                Err(err) => {
                    let ack = ServerMessage::SubscribeAck {
                        client_id: client_id.to_string(),
                        paths,
                        success: false,
                        error: Some(err),
                    };
                    let _ = tx.send(ack);
                }
            }
        }

        ClientMessage::Unsubscribe { paths, .. } => {
            state
                .subscription_manager
                .unsubscribe(client_id, paths.clone());
            let updated_subs = state.subscription_manager.get_subscriptions(client_id);
            state.metrics.update_subscriptions(client_id, updated_subs);
        }

        ClientMessage::Ping { timestamp, .. } => {
            state.metrics.update_last_ping(client_id);

            let pong = ServerMessage::Pong {
                timestamp,
                server_time: system_time_to_millis(std::time::SystemTime::now()),
            };
            let _ = tx.send(pong);

            // Calculer la latence (approximative)
            let server_time = system_time_to_millis(std::time::SystemTime::now());
            if let Some(latency) = server_time.checked_sub(timestamp) {
                state
                    .metrics
                    .update_latency(client_id, latency as f64 / 2.0);
            }
        }

        ClientMessage::RequestSnapshot { .. } => {
            let subscriptions = state.subscription_manager.get_subscriptions(client_id);
            let snapshot_vars = {
                let context = state.context.lock().unwrap();
                subscriptions.into_iter().filter_map(|path| {
                    context.validate_external_path(&path).ok()?;
                    let value = context.get_value_by_path(&path)?;
                    let value = Context::published_value_to_json(&context.templates, &value, 0).ok()?;
                    Some(VariableSnapshot { path, value })
                }).collect()
            };
            let event_id = state.subscription_manager.get_last_event_id();

            let snapshot = ServerMessage::Snapshot {
                event_id,
                timestamp: system_time_to_millis(std::time::SystemTime::now()),
                variables: snapshot_vars,
            };
            let _ = tx.send(snapshot);
        }

        ClientMessage::ReplayRequest { last_event_id, .. } => {
            let events = state.subscription_manager.get_events_since(last_event_id);

            if !events.is_empty() {
                let replay_events: Vec<ReplayEvent> = events
                    .iter()
                    .map(|e| ReplayEvent {
                        event_id: e.event_id,
                        timestamp: system_time_to_millis(e.timestamp),
                        changes: e.changes.clone(),
                    })
                    .collect();

                let to_event_id = events.last().map(|e| e.event_id).unwrap_or(last_event_id);

                let replay = ServerMessage::Replay {
                    from_event_id: last_event_id,
                    to_event_id,
                    events: replay_events,
                };
                let _ = tx.send(replay);
            }
        }

        ClientMessage::WriteVariable { path, value, .. } => {
            if !can_write {
                let _ = tx.send(ServerMessage::WriteAck {
                    client_id: client_id.to_string(),
                    path,
                    success: false,
                    error: Some("Droit manquant: 'context.write_variables'".to_string()),
                });
                let _ = tx.send(ServerMessage::Error {
                    code: "FORBIDDEN".to_string(),
                    message: "Droit manquant: 'context.write_variables'".to_string(),
                });
                return;
            }
            // Écrire dans le contexte
            let mut ctx = state.context.lock().unwrap();
            let result = ctx.validate_external_path(&path).and_then(|_| {
                ctx.set_value_by_path(&path, value.clone())
                    .map_err(|error| error.to_string())
            });
            drop(ctx);

            match result {
                Ok(_) => {
                    // Envoyer une confirmation
                    let ack = ServerMessage::WriteAck {
                        client_id: client_id.to_string(),
                        path: path.clone(),
                        success: true,
                        error: None,
                    };
                    let _ = tx.send(ack);

                    // Le changement sera automatiquement broadcasté par l'observer
                }
                Err(err) => {
                    let ack = ServerMessage::WriteAck {
                        client_id: client_id.to_string(),
                        path,
                        success: false,
                        error: Some(err.to_string()),
                    };
                    let _ = tx.send(ack);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn ordinary_socket_rechecks_account_session_and_rights() {
        let mut ctx = Context::new();
        ctx.users_config.users.push(
            crate::rights::users::User::new("operator", "password", vec!["socket".into()]).unwrap(),
        );
        ctx.rights_config.profiles.push(crate::rights::Profile {
            name: "socket".into(),
            description: String::new(),
            builtin_rights: [
                "context.read_variables".into(),
                "context.write_variables".into(),
            ]
            .into_iter()
            .collect(),
            custom_rights: Default::default(),
        });
        let state = WebSocketState::new(16, Arc::new(Mutex::new(ctx)));
        let sessions = crate::rights::auth::SessionStore::new(8, 24);
        let id = sessions.create_test_session("operator");
        assert!(socket_auth(&state, &sessions, &id, false)
            .await
            .unwrap()
            .has_builtin("context.write_variables"));
        state.context.lock().unwrap().rights_config.profiles[0]
            .builtin_rights
            .remove("context.write_variables");
        assert!(!socket_auth(&state, &sessions, &id, false)
            .await
            .unwrap()
            .has_builtin("context.write_variables"));
        state.context.lock().unwrap().users_config.users[0].active = false;
        assert!(socket_auth(&state, &sessions, &id, false).await.is_none());
        state.context.lock().unwrap().users_config.users[0].active = true;
        let id = sessions.create_test_session("operator");
        state.context.lock().unwrap().rights_config.profiles[0]
            .builtin_rights
            .clear();
        assert!(socket_auth(&state, &sessions, &id, false).await.is_none());
        state.context.lock().unwrap().rights_config.profiles[0]
            .builtin_rights
            .insert("context.read_variables".into());
        assert!(socket_auth(&state, &sessions, &id, false).await.is_some());
        sessions.remove_session(&id);
        assert!(socket_auth(&state, &sessions, &id, false).await.is_none());
    }

    #[tokio::test]
    async fn golden_test_alarm_acknowledgement_requires_specific_right() {
        let source = "template Probe { alarm fault when true; } global plant { probe: Probe {}; }";
        let mut context = Context::with_source(source.into());
        let ast = crate::validation::parse_code(source).unwrap();
        crate::validation::load_code_full(&mut context, &ast).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let lifecycle = crate::runtime::alarm::AlarmLifecycle::open(
            &directory.path().join("occurrences.sqlite"),
        )
        .await;
        context
            .alarm_catalog
            .lock()
            .unwrap()
            .install_lifecycle(lifecycle, true);
        let state = WebSocketState::new(16, Arc::new(Mutex::new(context)));
        let id = state
            .context
            .lock()
            .unwrap()
            .alarm_catalog
            .lock()
            .unwrap()
            .occurrences()[0]
            .id;
        let mut operator = AuthUser {
            username: "operator".into(),
            profiles: Vec::new(),
            builtin_rights: [
                "context.read_variables".into(),
                "context.write_variables".into(),
            ]
            .into_iter()
            .collect(),
            custom_rights: Default::default(),
            must_change_password: false,
            session_id: String::new(),
        };
        assert!(acknowledge_alarm(&state, &operator, id).await.is_err());
        operator.builtin_rights.insert(ACKNOWLEDGE_RIGHT.into());
        acknowledge_alarm(&state, &operator, id).await.unwrap();
        let rows = state
            .context
            .lock()
            .unwrap()
            .alarm_catalog
            .lock()
            .unwrap()
            .occurrences();
        assert_eq!(rows[0].acknowledged_by.as_deref(), Some("operator"));
    }

    #[tokio::test]
    async fn observer_stream_keeps_receiving_after_lagging() {
        let (sender, mut receiver) = tokio::sync::broadcast::channel(1);
        let changes = |value| {
            vec![VariableChangeEvent {
                path: "blinker.counter".to_string(),
                value: serde_json::json!(value),
                old_value: None,
            }]
        };
        sender.send(changes(1)).unwrap();
        sender.send(changes(2)).unwrap();
        assert_eq!(
            receive_observer_changes(&mut receiver).await.unwrap()[0].value,
            serde_json::json!(2)
        );
        sender.send(changes(3)).unwrap();
        assert_eq!(
            receive_observer_changes(&mut receiver).await.unwrap()[0].value,
            serde_json::json!(3)
        );
        drop(sender);
        assert!(receive_observer_changes(&mut receiver).await.is_none());
    }
}
