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
//! Point d'entrée du journal applicatif. Le stockage reste interchangeable.

pub mod events;
pub mod file;
pub mod model;
pub mod storage;

use model::LogEvent;
use std::io;
use std::sync::{Arc, OnceLock};
use storage::LogStorage;

static JOURNAL: OnceLock<Arc<Journal>> = OnceLock::new();

pub struct Journal {
    storage: Box<dyn LogStorage>,
}

impl Journal {
    pub fn new(storage: impl LogStorage + 'static) -> Self {
        Self {
            storage: Box::new(storage),
        }
    }

    pub fn write(&self, event: &LogEvent) -> io::Result<()> {
        self.storage.append(event)
    }

    /// Une erreur du journal reste visible sans interrompre une opération métier.
    pub fn record(&self, event: LogEvent) {
        if let Err(error) = self.write(&event) {
            eprintln!("[ERREUR] Écriture du journal impossible : {}", error);
        }
    }
}

pub fn initialize() -> io::Result<()> {
    let path = crate::config_paths::adapt_relative_path("log/instant-service.log");
    let journal = Journal::new(file::FileLogStorage::open(path)?);
    JOURNAL
        .set(Arc::new(journal))
        .map_err(|_| io::Error::new(io::ErrorKind::AlreadyExists, "Journal déjà initialisé"))
}

pub fn current() -> Option<Arc<Journal>> {
    JOURNAL.get().cloned()
}

pub fn record(event: LogEvent) {
    if let Some(journal) = JOURNAL.get() {
        journal.record(event);
    }
}

#[cfg(test)]
pub(crate) mod tests;
