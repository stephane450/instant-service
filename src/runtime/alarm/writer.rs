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
//! Écrivain SQLite unique. Les producteurs ne réalisent aucune entrée-sortie sous les verrous du runtime.
use super::{
    lifecycle::{now, Occurrence},
    store::AlarmStore,
};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};

const BATCH: usize = 128;
const COALESCE: Duration = Duration::from_millis(4);

#[derive(Clone)]
pub(crate) struct AlarmWriter {
    queue: mpsc::UnboundedSender<Command>,
    pub store: AlarmStore,
}

pub(super) enum Command {
    Save(Vec<Occurrence>),
    Acknowledge(
        uuid::Uuid,
        String,
        oneshot::Sender<Result<Occurrence, String>>,
    ),
    Flush(oneshot::Sender<()>),
    Publish(Box<dyn FnOnce() + Send + Sync>),
}

impl AlarmWriter {
    pub fn start(store: AlarmStore) -> Self {
        let (queue, receiver) = mpsc::unbounded_channel();
        tokio::spawn(run(store.clone(), receiver));
        Self { queue, store }
    }

    pub fn save(&self, rows: Vec<Occurrence>) {
        if !rows.is_empty() && self.queue.send(Command::Save(rows)).is_err() {
            eprintln!("Écrivain SQLite des alarmes arrêté");
        }
    }

    pub async fn acknowledge(
        &self,
        id: uuid::Uuid,
        operator: String,
    ) -> Result<Occurrence, String> {
        let (tx, rx) = oneshot::channel();
        self.queue
            .send(Command::Acknowledge(id, operator, tx))
            .map_err(|_| "Stockage des alarmes indisponible")?;
        rx.await.map_err(|_| "Stockage des alarmes indisponible")?
    }

    /// Pose une barrière à l’endroit où le producteur a capturé sa révision.
    pub fn request_flush(&self) -> Option<oneshot::Receiver<()>> {
        let (tx, rx) = oneshot::channel();
        self.queue.send(Command::Flush(tx)).ok()?;
        Some(rx)
    }

    pub async fn flush(&self) {
        if let Some(rx) = self.request_flush() {
            let _ = rx.await;
        }
    }

    pub fn after_commit(&self, publish: impl FnOnce() + Send + Sync + 'static) {
        if self
            .queue
            .send(Command::Publish(Box::new(publish)))
            .is_err()
        {
            eprintln!("Publication des alarmes impossible : écrivain SQLite arrêté");
        }
    }
}

async fn run(store: AlarmStore, mut queue: mpsc::UnboundedReceiver<Command>) {
    while let Some(first) = queue.recv().await {
        let mut batch = vec![first];
        // Une courte fenêtre regroupe les rafales. Les commandes restent dans l’ordre d’arrivée.
        let deadline = tokio::time::Instant::now() + COALESCE;
        while batch.len() < BATCH && !matches!(batch.last(), Some(Command::Flush(_))) {
            match tokio::time::timeout_at(deadline, queue.recv()).await {
                Ok(Some(command)) => batch.push(command),
                _ => break,
            }
        }

        let mut backoff = Duration::from_millis(100);
        let mut results = loop {
            match write_batch(&store, &batch).await {
                Ok(results) => break results.into_iter(),
                Err(error) => {
                    eprintln!("Écriture des alarmes à réessayer : {error}");
                    tokio::time::sleep(backoff).await;
                    backoff = (backoff * 2).min(Duration::from_secs(5));
                }
            }
        };
        for command in batch {
            match command {
                Command::Acknowledge(_, _, reply) => {
                    let result = results
                        .next()
                        .unwrap()
                        .ok_or_else(|| "Occurrence inconnue".to_owned());
                    let _ = reply.send(result);
                }
                Command::Flush(reply) => {
                    let _ = reply.send(());
                }
                Command::Save(_) => {}
                Command::Publish(publish) => {
                    crate::supervision::guarded("Publication des alarmes", publish);
                }
            }
        }
    }
}

pub(super) async fn write_batch(
    store: &AlarmStore,
    commands: &[Command],
) -> Result<Vec<Option<Occurrence>>, sqlx::Error> {
    let mut tx = store.begin().await?;
    let mut replies = Vec::new();
    for command in commands {
        match command {
            Command::Save(rows) => {
                for row in rows {
                    let mut row = row.clone();
                    if let Some(previous) = AlarmStore::find(&mut tx, row.id).await? {
                        // Une transition déjà en file peut précéder la mise à jour en mémoire de l’acquittement.
                        row.merge_acknowledgement(&previous);
                    }
                    AlarmStore::save(&mut tx, &row).await?;
                }
            }
            Command::Acknowledge(id, operator, _) => {
                let mut row = AlarmStore::find(&mut tx, *id).await?;
                if let Some(row) = &mut row {
                    if row.acknowledged_at.is_none() {
                        row.acknowledge(operator, now());
                        AlarmStore::save(&mut tx, row).await?;
                    }
                }
                replies.push(row);
            }
            Command::Flush(_) | Command::Publish(_) => {}
        }
    }
    tx.commit().await?;
    Ok(replies)
}
