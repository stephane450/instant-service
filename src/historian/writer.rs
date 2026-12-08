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

use crate::historian::config::WriterConfig;
use crate::historian::types::DataPoint;
use std::collections::VecDeque;
use std::io::Write;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use crate::lock::Mutex;
use std::thread;
use std::time::Duration;

#[derive(Default)]
struct ConnectionStatus {
    disconnected: bool,
}

impl ConnectionStatus {
    fn message(&mut self, error: Option<&std::io::Error>) -> Option<String> {
        match (self.disconnected, error) {
            (false, Some(error)) => {
                self.disconnected = true;
                Some(format!(
                    "[Historian] Échec écriture vers QuestDB: {}",
                    error
                ))
            }
            (true, None) => {
                self.disconnected = false;
                Some("[Historian] Connexion à QuestDB rétablie".to_string())
            }
            _ => None,
        }
    }
}

/// Writer ILP (InfluxDB Line Protocol) pour QuestDB
///
/// Ce writer gère l'écriture asynchrone de DataPoints vers QuestDB en utilisant
/// le protocole ILP sur TCP. Les points sont bufferisés et écrits par batch pour
/// optimiser les performances.
pub struct ILPWriter {
    /// Adresse du serveur QuestDB (ex: "127.0.0.1:9009")
    address: String,
    /// Buffer partagé pour les points en attente d'écriture
    buffer: Arc<Mutex<VecDeque<DataPoint>>>,
    settings: WriterConfig,
    connection_status: Arc<Mutex<ConnectionStatus>>,
    connection: Arc<Mutex<Option<TcpStream>>>,
    /// Handle du thread d'écriture (optionnel)
    writer_thread: Arc<Mutex<Option<thread::JoinHandle<()>>>>,
}

impl ILPWriter {
    /// Crée un nouveau writer ILP
    ///
    /// # Arguments
    ///
    /// * `address` - Adresse du serveur QuestDB (ex: "127.0.0.1:9009")
    /// * `batch_size` - Nombre maximum de points à envoyer par batch
    /// * `flush_interval` - Intervalle de temps entre chaque flush automatique
    pub fn new(address: String, batch_size: usize, flush_interval: Duration) -> Self {
        Self::from_config(
            address,
            &WriterConfig {
                batch_size,
                flush_interval_ms: flush_interval.as_millis().min(u64::MAX as u128) as u64,
                ..WriterConfig::default()
            },
        )
    }

    pub fn from_config(address: String, settings: &WriterConfig) -> Self {
        Self {
            address,
            buffer: Arc::new(Mutex::new(VecDeque::new())),
            settings: settings.clone(),
            connection_status: Arc::new(Mutex::new(ConnectionStatus::default())),
            connection: Arc::new(Mutex::new(None)),
            writer_thread: Arc::new(Mutex::new(None)),
        }
    }

    /// Configure le nombre de tentatives en cas d'erreur
    pub fn with_retry_attempts(mut self, attempts: usize) -> Self {
        self.settings.retry_attempts = attempts;
        self
    }

    /// Démarre le thread d'écriture asynchrone
    ///
    /// Le thread surveille le buffer et écrit les points vers QuestDB
    /// soit quand le batch est plein, soit à intervalle régulier.
    pub fn start(&self) {
        let address = self.address.clone();
        let buffer = Arc::clone(&self.buffer);
        let settings = self.settings.clone();
        let connection_status = Arc::clone(&self.connection_status);
        let connection = Arc::clone(&self.connection);

        let handle = thread::spawn(move || {
            println!("[Historian] ILP Writer démarré ({})", address);

            loop {
                thread::sleep(Duration::from_millis(settings.flush_interval_ms));
                // Un cycle abandonné (verrou anormalement long) est rejoué au suivant.
                crate::supervision::guarded("Historian (écriture)", || {
                    // Extraire un batch du buffer
                    let mut points = Vec::new();
                    {
                        let mut buf = buffer.lock().unwrap();
                        while let Some(point) = buf.pop_front() {
                            points.push(point);
                            if points.len() >= settings.batch_size {
                                break;
                            }
                        }
                    }

                    // Écrire le batch si non vide
                    if !points.is_empty() {
                        match Self::flush_batch_with_retry(
                            &address,
                            &points,
                            &settings,
                            &connection_status,
                            &connection,
                        ) {
                            Ok(_) => {}
                            Err(_) => {
                                // Remettre les points dans le buffer en cas d'échec
                                let mut buf = buffer.lock().unwrap();
                                for point in points.iter().rev() {
                                    buf.push_front(point.clone());
                                }
                            }
                        }
                    }
                });
            }
        });

        let mut writer_thread = self.writer_thread.lock().unwrap();
        *writer_thread = Some(handle);
    }

    /// Ajoute un point au buffer d'écriture
    ///
    /// Le point sera écrit de manière asynchrone lors du prochain flush
    pub fn write(&self, point: DataPoint) {
        let mut buffer = self.buffer.lock().unwrap();
        buffer.push_back(point);
    }

    /// Ajoute plusieurs points au buffer
    pub fn write_batch(&self, points: Vec<DataPoint>) {
        let mut buffer = self.buffer.lock().unwrap();
        for point in points {
            buffer.push_back(point);
        }
    }

    /// Retourne le nombre de points en attente dans le buffer
    pub fn pending_count(&self) -> usize {
        let buffer = self.buffer.lock().unwrap();
        buffer.len()
    }

    /// Force l'écriture immédiate de tous les points du buffer
    pub fn flush(&self) -> Result<usize, std::io::Error> {
        let mut points = Vec::new();
        {
            let mut buffer = self.buffer.lock().unwrap();
            while let Some(point) = buffer.pop_front() {
                points.push(point);
            }
        }

        if points.is_empty() {
            return Ok(0);
        }

        let count = points.len();
        if let Err(error) = Self::flush_batch_with_retry(
            &self.address,
            &points,
            &self.settings,
            &self.connection_status,
            &self.connection,
        ) {
            let mut buffer = self.buffer.lock().unwrap();
            for point in points.into_iter().rev() {
                buffer.push_front(point);
            }
            return Err(error);
        }
        Ok(count)
    }

    /// Écrit un batch de points vers QuestDB avec retry
    fn flush_batch_with_retry(
        address: &str,
        points: &[DataPoint],
        settings: &WriterConfig,
        connection_status: &Mutex<ConnectionStatus>,
        connection: &Mutex<Option<TcpStream>>,
    ) -> Result<(), std::io::Error> {
        let mut last_error = None;
        let mut stream = connection.lock().unwrap();
        let max_attempts = settings.retry_attempts.max(1);

        for attempt in 0..max_attempts {
            let result = Self::flush_batch(address, points, &mut stream, settings);
            if let Some(message) = connection_status
                .lock()
                .unwrap()
                .message(result.as_ref().err())
            {
                if result.is_err() {
                    eprintln!("{}", message);
                } else {
                    println!("{}", message);
                }
            }
            match result {
                Ok(_) => return Ok(()),
                Err(e) => {
                    *stream = None;
                    last_error = Some(e);
                    if attempt + 1 < max_attempts {
                        thread::sleep(Duration::from_millis(
                            settings.retry_delay_ms.saturating_mul(attempt as u64 + 1),
                        ));
                    }
                }
            }
        }

        Err(last_error.unwrap())
    }

    /// Écrit un batch de points vers QuestDB (tentative unique)
    fn flush_batch(
        address: &str,
        points: &[DataPoint],
        connection: &mut Option<TcpStream>,
        settings: &WriterConfig,
    ) -> Result<(), std::io::Error> {
        if connection.is_none() {
            let mut last_error = std::io::Error::new(
                std::io::ErrorKind::AddrNotAvailable,
                "No QuestDB address resolved",
            );
            for destination in address.to_socket_addrs()? {
                match TcpStream::connect_timeout(
                    &destination,
                    Duration::from_millis(settings.connect_timeout_ms),
                ) {
                    Ok(stream) => {
                        stream.set_write_timeout(Some(Duration::from_millis(
                            settings.write_timeout_ms,
                        )))?;
                        *connection = Some(stream);
                        break;
                    }
                    Err(error) => last_error = error,
                }
            }
            if connection.is_none() {
                return Err(last_error);
            }
        }
        let stream = connection.as_mut().unwrap();
        let mut batch = String::new();
        for point in points {
            batch.push_str(&point.to_ilp());
            batch.push('\n');
        }
        stream.write_all(batch.as_bytes())?;
        stream.flush()?;
        Ok(())
    }
}

impl Drop for ILPWriter {
    fn drop(&mut self) {
        // Tenter de flusher les données restantes avant destruction
        let _ = self.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::historian::types::{DataValue, Quality, ValueType};
    use std::io::{BufRead, BufReader};
    use std::net::{Shutdown, TcpListener};

    fn sample_point() -> DataPoint {
        DataPoint::new(
            "test.sensor.temp".to_string(),
            "test".to_string(),
            "sensor".to_string(),
            "temp".to_string(),
            ValueType::Float,
            DataValue::Float(25.5),
            Quality::Good,
        )
    }

    #[test]
    fn test_writer_applies_configured_timeout_and_attempts() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let settings = WriterConfig {
            retry_attempts: 1,
            write_timeout_ms: 25,
            retry_delay_ms: 0,
            ..WriterConfig::default()
        };
        let writer = ILPWriter::from_config(listener.local_addr().unwrap().to_string(), &settings);
        writer.write(sample_point());
        assert_eq!(writer.flush().unwrap(), 1);
        let (server, _) = listener.accept().unwrap();
        {
            let connection = writer.connection.lock().unwrap();
            let stream = connection.as_ref().unwrap();
            assert_eq!(
                stream.write_timeout().unwrap(),
                Some(Duration::from_millis(25))
            );
            stream.shutdown(Shutdown::Write).unwrap();
        }
        writer.write(sample_point());
        assert!(writer.flush().is_err());
        assert_eq!(writer.pending_count(), 1);
        listener.set_nonblocking(true).unwrap();
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        writer.buffer.lock().unwrap().clear();
        drop(server);
    }

    #[test]
    fn test_writer_applies_configured_retry_delay() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        drop(listener);
        let settings = WriterConfig {
            retry_attempts: 2,
            retry_delay_ms: 30,
            ..WriterConfig::default()
        };
        let writer = ILPWriter::from_config(address, &settings);
        writer.write(sample_point());
        let started = std::time::Instant::now();
        assert!(writer.flush().is_err());
        assert!(started.elapsed() >= Duration::from_millis(30));
        writer.buffer.lock().unwrap().clear();
    }

    #[test]
    fn test_batches_reuse_one_connection_for_hundreds_of_points() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let writer = ILPWriter::new(
            listener.local_addr().unwrap().to_string(),
            1000,
            Duration::from_secs(1),
        );
        let point = sample_point();
        writer.write_batch(vec![point.clone(); 100]);
        assert_eq!(writer.flush().unwrap(), 100);
        let (stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut reader = BufReader::new(stream);
        writer.write_batch(vec![point.clone(); 100]);
        assert_eq!(writer.flush().unwrap(), 100);
        for _ in 0..200 {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            assert_eq!(line, format!("{}\n", point.to_ilp()));
        }
        listener.set_nonblocking(true).unwrap();
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
    }

    #[test]
    fn test_writer_reconnects_after_a_socket_write_failure() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let writer = ILPWriter::new(
            listener.local_addr().unwrap().to_string(),
            1000,
            Duration::from_secs(1),
        );
        writer.write(sample_point());
        assert_eq!(writer.flush().unwrap(), 1);
        let (first, _) = listener.accept().unwrap();
        let previous_address = {
            let connection = writer.connection.lock().unwrap();
            let stream = connection.as_ref().unwrap();
            stream.shutdown(Shutdown::Write).unwrap();
            stream.local_addr().unwrap()
        };
        let point = sample_point();
        writer.write(point.clone());
        assert_eq!(writer.flush().unwrap(), 1);
        let (second, _) = listener.accept().unwrap();
        second
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut line = String::new();
        BufReader::new(second).read_line(&mut line).unwrap();
        assert_eq!(line, format!("{}\n", point.to_ilp()));
        assert_ne!(
            writer
                .connection
                .lock()
                .unwrap()
                .as_ref()
                .unwrap()
                .local_addr()
                .unwrap(),
            previous_address
        );
        assert!(!writer.connection_status.lock().unwrap().disconnected);
        drop(first);
    }

    #[test]
    fn test_failed_flush_retains_points_and_invalidates_connection() {
        let writer = ILPWriter::new("127.0.0.1:0".to_string(), 1000, Duration::from_secs(1))
            .with_retry_attempts(0);
        writer.write(sample_point());
        assert!(writer.flush().is_err());
        assert_eq!(writer.pending_count(), 1);
        assert!(writer.connection.lock().unwrap().is_none());
        writer.buffer.lock().unwrap().clear();
    }

    #[test]
    fn test_connection_status_logs_only_transitions() {
        let mut status = ConnectionStatus::default();
        let error =
            std::io::Error::new(std::io::ErrorKind::ConnectionRefused, "Connection refused");

        assert_eq!(status.message(None), None);
        assert_eq!(
            status.message(Some(&error)),
            Some("[Historian] Échec écriture vers QuestDB: Connection refused".to_string())
        );
        for _ in 0..6 {
            assert_eq!(status.message(Some(&error)), None);
        }
        assert_eq!(
            status.message(None),
            Some("[Historian] Connexion à QuestDB rétablie".to_string())
        );
        assert_eq!(status.message(None), None);
        assert!(status.message(Some(&error)).is_some());
    }

    #[test]
    fn test_writer_buffer() {
        // Adresse volontairement bidon (pas le port QuestDB par défaut 9009) : `Drop for
        // ILPWriter` tente un flush réel à la destruction du writer, même si `.start()`
        // n'a jamais été appelé — pointer sur l'adresse par défaut écrirait réellement ce
        // point factice dans une vraie instance QuestDB qui tournerait en local (vu en
        // conditions réelles : "test.sensor.temp" apparaissait dans la base après chaque
        // `cargo test`).
        let writer = ILPWriter::new("127.0.0.1:1".to_string(), 100, Duration::from_secs(1));

        let point = DataPoint::new(
            "test.sensor.temp".to_string(),
            "test".to_string(),
            "sensor".to_string(),
            "temp".to_string(),
            ValueType::Float,
            DataValue::Float(25.5),
            Quality::Good,
        );

        writer.write(point);
        assert_eq!(writer.pending_count(), 1);
    }

    #[test]
    fn test_ilp_format() {
        let point = DataPoint::new(
            "section1.temp1.value".to_string(),
            "section1".to_string(),
            "temp1".to_string(),
            "value".to_string(),
            ValueType::Float,
            DataValue::Float(23.5),
            Quality::Good,
        );

        let ilp = point.to_ilp();

        // Vérifier le format ILP
        assert!(ilp.starts_with("historian_data,"));
        assert!(ilp.contains("path=section1.temp1.value"));
        assert!(!ilp.contains("section="));
        assert!(!ilp.contains("instance="));
        assert!(!ilp.contains("field="));
        assert!(ilp.contains("value=23.5"));
        assert!(ilp.contains("quality=0i"));
    }
}
