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

use crate::ai::{AiConfig, AiDatabase, DocumentProcessor};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher as NotifyWatcher};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::time::sleep;
use std::time::Duration;

/// Watcher de documents avec file system notifications
pub struct DocumentWatcher {
    _watcher: RecommendedWatcher,
    _task_handle: tokio::task::JoinHandle<()>,
}

impl DocumentWatcher {
    pub fn new(
        config: Arc<AiConfig>,
        processor: Arc<DocumentProcessor>,
        database: Arc<AiDatabase>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let watch_path = PathBuf::from(&config.to_ingest_path);
        
        // Créer le répertoire s'il n'existe pas
        std::fs::create_dir_all(&watch_path)?;
        
        // Créer un canal pour envoyer les événements au runtime Tokio
        let (tx, rx) = async_channel::unbounded::<PathBuf>();
        
        let mut watcher = notify::recommended_watcher(move |res: Result<Event, notify::Error>| {
            if let Ok(event) = res {
                match event.kind {
                    EventKind::Create(_) | EventKind::Modify(_) => {
                        for path in event.paths {
                            if path.is_file() {
                                // Envoyer le chemin dans le canal (opération synchrone)
                                let _ = tx.try_send(path);
                            }
                        }
                    }
                    _ => {}
                }
            }
        })?;
        
        watcher.watch(&watch_path, RecursiveMode::NonRecursive)?;
        
        println!("Surveillance active: {}", watch_path.display());
        
        // Tâche async pour traiter les fichiers reçus du canal
        let task_handle = tokio::spawn(async move {
            while let Ok(path) = rx.recv().await {
                let proc = processor.clone();
                let db = database.clone();
                
                // Attendre un peu pour s'assurer que le fichier est complètement écrit
                sleep(Duration::from_millis(500)).await;

                // Le fichier a peut-être déjà été déplacé par une ingestion précédente
                if !path.exists() {
                    continue;
                }
                
                let filename = path.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("fichier inconnu");
                
                match proc.process_file(&path, db).await {
                    Ok(_) => {
                        println!("Document indexé: {}", filename);
                    }
                    Err(e) => {
                        eprintln!("ERREUR : Impossible d'indexer {}: {}", filename, e);
                        eprintln!("  -> Le fichier sera déplacé vers documents/failed/");
                        
                        // Déplacer le fichier vers un dossier "failed"
                        if let Some(parent) = path.parent() {
                            if let Some(parent_parent) = parent.parent() {
                                let failed_dir = parent_parent.join("failed");
                                if let Err(e) = std::fs::create_dir_all(&failed_dir) {
                                    eprintln!("  -> Impossible de créer le dossier failed: {}", e);
                                } else {
                                    let dest = failed_dir.join(filename);
                                    if let Err(e) = std::fs::rename(&path, &dest) {
                                        eprintln!("  -> Impossible de déplacer le fichier: {}", e);
                                    } else {
                                        println!("  -> Fichier déplacé vers: {}", dest.display());
                                    }
                                }
                            }
                        }
                    }
                }
            }
        });
        
        Ok(Self {
            _watcher: watcher,
            _task_handle: task_handle,
        })
    }
}
