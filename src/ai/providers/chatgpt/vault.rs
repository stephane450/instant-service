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

//! Conserve les données de renouvellement ChatGPT sous le compte Windows du service.
//!
//! DPAPI chiffre le coffre en utilisant l’identifiant du propriétaire comme
//! entropie supplémentaire. Le coffre contient l’inscription, le jeton de
//! renouvellement, sa portée et les modèles autorisés. La restauration marque
//! le jeton d’accès comme expiré pour forcer son renouvellement.
//!
//! # Limites
//!
//! La lecture refuse les fichiers de plus de 1 Mio. L’écriture remplace le
//! coffre après synchronisation d’un fichier temporaire. DPAPI est appelé
//! sans interface.
use super::{Account, Model, Registration, SessionData, Tokens};
use serde::{Deserialize, Serialize};
use std::{
    ffi::c_void,
    fs,
    io::{self, Write},
    path::PathBuf,
    ptr, slice,
    time::Instant,
};

#[derive(Deserialize, Serialize)]
struct SavedConnection {
    registration: Registration,
    refresh_token: String,
    scope: String,
    models: Vec<Model>,
}

pub(super) struct Vault {
    file: PathBuf,
    owner: String,
}

impl Vault {
    /// Détermine le fichier du coffre pour le propriétaire dans le répertoire fourni.
    pub(super) fn new(directory: PathBuf, owner: String) -> Self {
        Self {
            file: directory.join(format!("{owner}.dpapi")),
            owner,
        }
    }

    /// Restaure les données persistantes et prépare le prochain renouvellement.
    pub(super) fn load(&self) -> io::Result<SessionData> {
        let bytes = match fs::read(&self.file) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(SessionData::default())
            }
            Err(error) => return Err(error),
        };
        if bytes.len() > 1024 * 1024 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let plaintext = transform(&bytes, self.owner.as_bytes(), false)?;
        let saved: SavedConnection = serde_json::from_slice(&plaintext)?;
        Ok(SessionData {
            registration: Some(saved.registration),
            account: Some(Account {
                tokens: Tokens {
                    access_token: String::new(),
                    refresh_token: saved.refresh_token,
                    scope: saved.scope,
                    expires_in: 0,
                    id_token: String::new(),
                },
                expires_at: Instant::now(),
                models: saved.models,
            }),
            ..SessionData::default()
        })
    }

    /// Chiffre et remplace les données persistantes de la connexion.
    pub(super) fn save(&self, data: &SessionData) -> io::Result<()> {
        let (Some(registration), Some(account)) = (&data.registration, &data.account) else {
            return self.clear();
        };
        let plaintext = serde_json::to_vec(&SavedConnection {
            registration: registration.clone(),
            refresh_token: account.tokens.refresh_token.clone(),
            scope: account.tokens.scope.clone(),
            models: account.models.clone(),
        })?;
        let bytes = transform(&plaintext, self.owner.as_bytes(), true)?;
        let directory = self.file.parent().expect("vault directory");
        fs::create_dir_all(directory)?;
        let temporary = directory.join(format!("{}.tmp", uuid::Uuid::new_v4()));
        let result = (|| {
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temporary)?;
            file.write_all(&bytes)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temporary, &self.file)
        })();
        if result.is_err() {
            let _ = fs::remove_file(temporary);
        }
        result
    }

    /// Efface le coffre et accepte qu’il soit déjà absent.
    pub(super) fn clear(&self) -> io::Result<()> {
        match fs::remove_file(&self.file) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }
}

#[repr(C)]
struct Blob {
    size: u32,
    data: *mut u8,
}

#[link(name = "crypt32")]
extern "system" {
    /// Déclare l’appel Windows de chiffrement DPAPI.
    fn CryptProtectData(
        input: *const Blob,
        description: *const u16,
        entropy: *const Blob,
        reserved: *mut c_void,
        prompt: *const c_void,
        flags: u32,
        output: *mut Blob,
    ) -> i32;
    /// Déclare l’appel Windows de déchiffrement DPAPI.
    fn CryptUnprotectData(
        input: *const Blob,
        description: *mut *mut u16,
        entropy: *const Blob,
        reserved: *mut c_void,
        prompt: *const c_void,
        flags: u32,
        output: *mut Blob,
    ) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    /// Déclare la libération de la mémoire rendue par DPAPI.
    fn LocalFree(memory: *mut c_void) -> *mut c_void;
}

/// Exécute la transformation DPAPI et restitue le résultat dans une allocation Rust.
fn transform(input: &[u8], entropy: &[u8], protect: bool) -> io::Result<Vec<u8>> {
    /// Adapte une tranche Rust au descripteur mémoire attendu par DPAPI.
    fn blob(bytes: &[u8]) -> io::Result<Blob> {
        Ok(Blob {
            size: u32::try_from(bytes.len()).map_err(|_| io::ErrorKind::InvalidInput)?,
            data: bytes.as_ptr().cast_mut(),
        })
    }
    let input = blob(input)?;
    let entropy = blob(entropy)?;
    let mut output = Blob {
        size: 0,
        data: ptr::null_mut(),
    };
    const UI_FORBIDDEN: u32 = 1;
    // Les entrées restent empruntées pendant l'appel. DPAPI alloue la sortie avec LocalAlloc.
    // La portée utilisateur lie le coffre au compte Windows du processus.
    let success = unsafe {
        if protect {
            CryptProtectData(
                &input,
                ptr::null(),
                &entropy,
                ptr::null_mut(),
                ptr::null(),
                UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                ptr::null_mut(),
                &entropy,
                ptr::null_mut(),
                ptr::null(),
                UI_FORBIDDEN,
                &mut output,
            )
        }
    };
    if success == 0 {
        return Err(io::Error::last_os_error());
    }
    if output.data.is_null() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    // Copie le tampon renvoyé par DPAPI avant de le libérer avec LocalFree.
    Ok(unsafe {
        let bytes = slice::from_raw_parts(output.data, output.size as usize).to_vec();
        LocalFree(output.data.cast());
        bytes
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    /// Vérifie que le coffre chiffre et restaure le dernier jeton de renouvellement.
    fn editor_proposal_chatgpt_vault_encrypts_and_restores_rotated_tokens() {
        let directory = tempfile::tempdir().unwrap();
        let vault = Vault::new(directory.path().to_path_buf(), "alice".into());
        let other = Vault::new(directory.path().to_path_buf(), "bob".into());
        let mut data = SessionData {
            registration: Some(Registration {
                client_id: "client".into(),
                subject: "subject".into(),
                email: None,
            }),
            account: Some(Account {
                tokens: Tokens {
                    access_token: "access-not-to-persist".into(),
                    refresh_token: "refresh-first-value".into(),
                    scope: super::super::PLAN_SCOPE.into(),
                    expires_in: 0,
                    id_token: "id-not-to-persist".into(),
                },
                expires_at: Instant::now(),
                models: vec![Model {
                    slug: "example".into(),
                    display_name: String::new(),
                }],
            }),
            ..SessionData::default()
        };
        vault.save(&data).unwrap();
        let encrypted = fs::read(&vault.file).unwrap();
        let secret = b"refresh-first-value";
        assert!(!encrypted.windows(secret.len()).any(|part| part == secret));
        assert!(other.load().unwrap().account.is_none());
        assert!(transform(&encrypted, other.owner.as_bytes(), false).is_err());
        let restored = vault.load().unwrap().account.unwrap();
        assert_eq!(restored.tokens.refresh_token, "refresh-first-value");
        assert!(restored.tokens.access_token.is_empty());
        assert!(restored.tokens.id_token.is_empty());
        data.account.as_mut().unwrap().tokens.refresh_token = "refresh-rotated".into();
        vault.save(&data).unwrap();
        assert_eq!(
            vault.load().unwrap().account.unwrap().tokens.refresh_token,
            "refresh-rotated"
        );
        vault.clear().unwrap();
        assert!(vault.load().unwrap().account.is_none());
    }
}
