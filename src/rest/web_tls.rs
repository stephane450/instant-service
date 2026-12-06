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
//! Génération du certificat HTTPS local au démarrage.

use rcgen::{CertificateParams, DnType, ExtendedKeyUsagePurpose, KeyPair, KeyUsagePurpose};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::net::IpAddr;
use std::path::Path;
use tempfile::NamedTempFile;

pub(super) fn ensure_certificate(
    cert_path: &Path,
    key_path: &Path,
    host: &str,
) -> Result<bool, Box<dyn std::error::Error>> {
    if cert_path.try_exists()? {
        return Ok(false);
    }

    let cert_dir = cert_path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(cert_dir)?;
    let mut lock_path = cert_path.as_os_str().to_os_string();
    lock_path.push(".lock");
    let lock = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(lock_path)?;
    lock.lock()?;
    if cert_path.try_exists()? {
        return Ok(false);
    }

    let existing_key = match fs::read_to_string(key_path) {
        Ok(pem) => Some(pem),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    let key = match &existing_key {
        Some(pem) => KeyPair::from_pem(pem)?,
        None => KeyPair::generate()?,
    };

    let mut names = vec![
        "localhost".to_owned(),
        "127.0.0.1".to_owned(),
        "::1".to_owned(),
    ];
    if let Ok(name) = gethostname::gethostname().into_string() {
        if !name.is_empty() && name.is_ascii() {
            names.push(name.to_ascii_lowercase());
        }
    }
    if host.parse::<IpAddr>().is_ok_and(|ip| !ip.is_unspecified()) {
        names.push(host.to_owned());
    }
    names.sort_unstable();
    names.dedup();

    let mut params = CertificateParams::new(names)?;
    params
        .distinguished_name
        .push(DnType::CommonName, "InstantService Web Server");
    params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
    let now = time::OffsetDateTime::now_utc();
    params.not_before = now - time::Duration::days(1);
    params.not_after = now + time::Duration::days(365);
    let cert = params.self_signed(&key)?;

    // Publier la clé en premier pour permettre une reprise avec la même clé.
    if existing_key.is_none() {
        write_pem(key_path, &key.serialize_pem())?;
    }
    write_pem(cert_path, &cert.pem())?;
    Ok(true)
}

fn write_pem(path: &Path, pem: &str) -> io::Result<()> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(dir)?;
    let mut file = NamedTempFile::new_in(dir)?;
    file.write_all(pem.as_bytes())?;
    file.as_file().sync_all()?;
    file.persist_noclobber(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum_server::tls_rustls::RustlsConfig;

    #[tokio::test]
    async fn web_tls_provisions_and_reuses_the_certificate_and_key() {
        let dir = tempfile::tempdir().unwrap();
        let cert = dir.path().join("own/test.pem");
        let key = dir.path().join("private/test.pem");

        assert!(ensure_certificate(&cert, &key, "127.0.0.1").unwrap());
        RustlsConfig::from_pem_file(&cert, &key).await.unwrap();
        let original_cert = fs::read(&cert).unwrap();
        let original_key = fs::read(&key).unwrap();
        assert!(!ensure_certificate(&cert, &key, "127.0.0.1").unwrap());
        assert_eq!(fs::read(&cert).unwrap(), original_cert);
        assert_eq!(fs::read(&key).unwrap(), original_key);

        fs::remove_file(&cert).unwrap();
        assert!(ensure_certificate(&cert, &key, "127.0.0.1").unwrap());
        assert_eq!(fs::read(&key).unwrap(), original_key);
        RustlsConfig::from_pem_file(&cert, &key).await.unwrap();
    }
}
