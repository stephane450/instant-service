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

//! Regroupe l’état de l’assistant pour une session InstantService.
//! Le même verrou protège l’historique, les propositions à confirmer et les
//! instances récemment déployées. La réinitialisation efface ces trois états.

use super::conversation::Conversation;
use crate::ai::skills::{
    acquisition::proposal,
    designer::{context::DesignerContext, template_review},
};

#[derive(Default)]
pub(crate) struct AssistantSession {
    pub(crate) conversation: Conversation,
    pub(crate) designer: DesignerContext,
    pub(crate) combined: Option<template_review::Pending>,
    pub(crate) acquisition: Option<proposal::Pending>,
}

impl std::fmt::Debug for AssistantSession {
    /// Affiche le type de session sans révéler l’historique ni les propositions.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AssistantSession")
            .finish_non_exhaustive()
    }
}
