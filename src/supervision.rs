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
//! Survie des tâches de fond à une panique.
//!
//! Une attente de verrou anormale est abandonnée par une panique (voir
//! `crate::lock`). Les tâches de fond doivent y survivre : un cycle abandonné
//! est journalisé puis rejoué, au lieu d'arrêter la tâche pour toujours.

use futures::FutureExt;
use std::any::Any;
use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::time::Duration;

/// Délai avant de relancer une tâche interrompue par une panique.
const RESTART_DELAY: Duration = Duration::from_secs(1);

/// Texte d'une panique, pour la journaliser.
pub(crate) fn panic_message(panic: &(dyn Any + Send)) -> String {
    if let Some(message) = panic.downcast_ref::<String>() {
        message.clone()
    } else if let Some(message) = panic.downcast_ref::<&str>() {
        (*message).to_string()
    } else {
        "panique sans message".into()
    }
}

/// Exécute un cycle synchrone ; une panique est journalisée et donne `None`.
pub(crate) fn guarded<T>(name: &str, cycle: impl FnOnce() -> T) -> Option<T> {
    match std::panic::catch_unwind(AssertUnwindSafe(cycle)) {
        Ok(value) => Some(value),
        Err(panic) => {
            eprintln!(
                "[SUPERVISION] {name} : cycle interrompu par une panique ({}), il sera rejoué",
                panic_message(panic.as_ref())
            );
            None
        }
    }
}

/// Exécute un cycle asynchrone ; une panique est journalisée et donne `None`.
pub(crate) async fn guarded_async<F: Future>(name: &str, cycle: F) -> Option<F::Output> {
    match AssertUnwindSafe(cycle).catch_unwind().await {
        Ok(value) => Some(value),
        Err(panic) => {
            eprintln!(
                "[SUPERVISION] {name} : cycle interrompu par une panique ({}), il sera rejoué",
                panic_message(panic.as_ref())
            );
            None
        }
    }
}

/// Lance une tâche de fond relancée après chaque panique. La tâche se termine
/// seulement quand le futur produit par `start` se termine normalement.
pub(crate) fn spawn_supervised<F, Fut>(name: &'static str, mut start: F) -> tokio::task::JoinHandle<()>
where
    F: FnMut() -> Fut + Send + 'static,
    Fut: Future<Output = ()> + Send + 'static,
{
    tokio::spawn(async move {
        loop {
            match AssertUnwindSafe(start()).catch_unwind().await {
                Ok(()) => return,
                Err(panic) => {
                    eprintln!(
                        "[SUPERVISION] {name} : tâche interrompue par une panique ({}), relance dans {} s",
                        panic_message(panic.as_ref()),
                        RESTART_DELAY.as_secs()
                    );
                    tokio::time::sleep(RESTART_DELAY).await;
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    #[test]
    fn guarded_turns_a_panic_into_none() {
        assert_eq!(guarded("test", || 3), Some(3));
        assert_eq!(guarded("test", || -> i32 { panic!("cycle abandonné") }), None);
    }

    #[tokio::test]
    async fn supervised_task_is_restarted_after_a_panic() {
        let runs = Arc::new(AtomicUsize::new(0));
        let counter = runs.clone();
        let task = spawn_supervised("test", move || {
            let counter = counter.clone();
            async move {
                if counter.fetch_add(1, Ordering::SeqCst) == 0 {
                    panic!("première exécution abandonnée");
                }
            }
        });
        task.await.unwrap();
        assert_eq!(runs.load(Ordering::SeqCst), 2);
    }
}
