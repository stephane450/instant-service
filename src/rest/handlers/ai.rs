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

//! Regroupe les adaptateurs HTTP de l’assistant et leur état partagé.

use crate::{ai::AiState, context::Context};
use axum::http::{header, StatusCode};
use std::sync::Arc;
use crate::lock::Mutex;

pub(crate) mod acquisition;
pub(crate) mod chatgpt;
pub(crate) mod designer;
pub(crate) mod documents;
pub mod editor;
pub(crate) mod knowledge;
pub(crate) mod rag;
mod request;
pub(crate) mod session;

type ApiError = (StatusCode, String);
const NO_STORE: [(header::HeaderName, &str); 1] = [(header::CACHE_CONTROL, "no-store")];

type AppState = (Arc<Mutex<Context>>, Arc<AiState>);
