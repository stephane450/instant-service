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
/// Module pour la gestion des erreurs avec informations de position

/// Information de base d'une erreur (message et ligne)
#[derive(Debug, Clone)]
pub struct ErrorInfo {
    pub message: String,
    pub line: usize,
}

impl ErrorInfo {
    pub fn new(message: String, line: usize) -> Self {
        Self { message, line }
    }
}

/// Types d'erreurs du compilateur
#[derive(Debug, Clone)]
pub enum CompilerError {
    Semantic(ErrorInfo),
    Runtime(ErrorInfo),
}

impl CompilerError {
    pub fn semantic(message: String, line: usize) -> Self {
        CompilerError::Semantic(ErrorInfo::new(message, line))
    }

    pub fn runtime(message: String, line: usize) -> Self {
        CompilerError::Runtime(ErrorInfo::new(message, line))
    }

    pub fn message(&self) -> &str {
        match self {
            CompilerError::Semantic(info) => &info.message,
            CompilerError::Runtime(info) => &info.message,
        }
    }

    pub fn line(&self) -> usize {
        match self {
            CompilerError::Semantic(info) => info.line,
            CompilerError::Runtime(info) => info.line,
        }
    }

    pub fn error_type(&self) -> &str {
        match self {
            CompilerError::Semantic(_) => "Erreur",
            CompilerError::Runtime(_) => "Erreur d'exécution",
        }
    }
}

impl std::fmt::Display for CompilerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} ligne {}: {}",
            self.error_type(),
            self.line(),
            self.message()
        )
    }
}

impl std::error::Error for CompilerError {}

// Alias pour compatibilité avec le code existant
pub type RuntimeError = CompilerError;
pub type SemanticError = CompilerError;

/// Helper pour créer une erreur avec le numéro de ligne depuis une position de byte
pub fn get_line_number(source: &str, byte_pos: usize) -> usize {
    source[..byte_pos.min(source.len())]
        .chars()
        .filter(|&c| c == '\n')
        .count()
        + 1
}

/// Extrait une ligne du code source pour l'afficher dans l'erreur
pub fn get_source_line(source: &str, line_number: usize) -> Option<String> {
    source
        .lines()
        .nth(line_number.saturating_sub(1))
        .map(|s| s.to_string())
}
