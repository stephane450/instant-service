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
//! Tests du cumul des droits et du contrat de réponse de l’endpoint.
use super::*;
use crate::ast::Value;

fn user(rights: &[&str]) -> AuthUser {
    AuthUser {
        username: "test".into(),
        profiles: vec![],
        builtin_rights: rights.iter().map(|s| s.to_string()).collect(),
        custom_rights: Default::default(),
        must_change_password: false,
        session_id: String::new(),
    }
}
#[tokio::test]
async fn endpoint_guards_data_and_paginates_search() {
    let ctx = Arc::new(Mutex::new(Context::with_source(String::new())));
    for rights in [
        vec![],
        vec!["debug.view_context"],
        vec!["context.read_variables"],
        vec!["editor.view", "runtime.view"],
    ] {
        let response = browse_context_handler(
            user(&rights),
            State(ctx.clone()),
            Query(BrowseQuery::default()),
        )
        .await;
        assert!(matches!(response, Err((StatusCode::FORBIDDEN, _))));
    }
    let mut auth = user(&["debug.view_context", "context.read_variables"]);
    auth.must_change_password = true;
    assert!(matches!(
        browse_context_handler(auth, State(ctx.clone()), Query(BrowseQuery::default())).await,
        Err((StatusCode::FORBIDDEN, _))
    ));
    // La liste fait partie d’une instance déclarée dans une section globale.
    let instance = Arc::new(Mutex::new(crate::ast::TemplateInstance {
        template_name: "DebugValues".into(),
        fields: [(
            "measurements".into(),
            Value::List(Arc::new(Mutex::new((0..250).map(Value::Integer).collect()))),
        )]
        .into_iter()
        .collect(),
        builtin_data: None,
    }));
    ctx.lock()
        .unwrap()
        .global_sections
        .lock()
        .unwrap()
        .insert("plant.values".into(), instance);
    let query = BrowseQuery {
        path: None,
        q: Some("int".into()),
        offset: 100,
        value_selection: None,
    };
    let result = browse_context_handler(
        user(&["debug.view_context", "context.read_variables"]),
        State(ctx.clone()),
        Query(query),
    )
    .await
    .unwrap()
    .0;
    assert_eq!(result.total, 250);
    assert_eq!(result.nodes.len(), 100);
    assert!(result.nodes.iter().all(|n| n.field_type == "Int"));
    let query = BrowseQuery {
        path: Some("[\"plant\",\"values\",\"measurements\"]".into()),
        q: None,
        offset: 200,
        value_selection: None,
    };
    let result = browse_context_handler(
        user(&["debug.view_context", "context.read_variables"]),
        State(ctx),
        Query(query),
    )
    .await
    .unwrap()
    .0;
    assert_eq!(result.nodes.len(), 50);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn context_refresh_retries_transient_contention() {
    let ctx = Arc::new(Mutex::new(Context::with_source(String::new())));
    let locked = ctx.clone();
    let (ready, acquired) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        let _guard = locked.lock().unwrap();
        ready.send(()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(60));
    });
    acquired.recv().unwrap();
    let result = browse_with_retry(&ctx, BrowseQuery::default()).await;
    worker.join().unwrap();
    assert!(result.is_ok());
}

#[tokio::test]
async fn context_refresh_keeps_persistent_contention_bounded() {
    let ctx = Arc::new(Mutex::new(Context::with_source(String::new())));
    let locked = ctx.clone();
    let (ready, acquired) = std::sync::mpsc::channel();
    let (release, wait) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        let _guard = locked.lock().unwrap();
        ready.send(()).unwrap();
        let _ = wait.recv_timeout(std::time::Duration::from_secs(3));
    });
    acquired.recv().unwrap();
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        browse_with_retry(&ctx, BrowseQuery::default()),
    )
    .await
    .expect("une lecture occupée doit rester bornée");
    release.send(()).unwrap();
    worker.join().unwrap();
    assert!(matches!(result, Err(BrowseError::Busy)));
}
