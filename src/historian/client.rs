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

#[path = "energy_readings.rs"]
mod energy_readings;

use crate::historian::config::PoolConfig;
use crate::historian::types::{AggregatePoint, DataPoint, DataValue, Quality, ValueType};
use chrono::{DateTime, NaiveDateTime};
use deadpool_postgres::{
    Manager, ManagerConfig, Object, Pool, PoolError, RecyclingMethod, Runtime,
};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};
use crate::lock::Mutex;
use std::time::Duration;
use tokio_postgres::{Error, NoTls};

#[derive(Default)]
struct PoolStatus {
    unavailable: bool,
}

impl PoolStatus {
    fn update(&mut self, available: bool) -> bool {
        let unavailable = !available;
        let changed = self.unavailable != unavailable;
        self.unavailable = unavailable;
        changed
    }
}

#[derive(Clone)]
struct SharedPool {
    pool: Pool,
    status: Arc<Mutex<PoolStatus>>,
}

fn connection_pool(host: &str, port: u16, settings: &PoolConfig) -> SharedPool {
    static POOLS: OnceLock<Mutex<HashMap<(String, u16, PoolConfig), SharedPool>>> = OnceLock::new();
    let mut pools = POOLS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap();
    pools
        .entry((host.to_string(), port, settings.clone()))
        .or_insert_with(|| {
            let mut config = tokio_postgres::Config::new();
            config
                .host(host)
                .port(port)
                .user("admin")
                .password("quest")
                .dbname("qdb")
                .connect_timeout(Duration::from_millis(settings.connect_timeout_ms));
            let manager = Manager::from_config(
                config,
                NoTls,
                ManagerConfig {
                    recycling_method: RecyclingMethod::Fast,
                },
            );
            let pool = Pool::builder(manager)
                .max_size(settings.max_size)
                .runtime(Runtime::Tokio1)
                .wait_timeout(Some(Duration::from_millis(settings.wait_timeout_ms)))
                .create_timeout(Some(Duration::from_millis(settings.create_timeout_ms)))
                .recycle_timeout(Some(Duration::from_millis(settings.recycle_timeout_ms)))
                .build()
                .expect("Invalid Historian pool configuration");
            SharedPool {
                pool,
                status: Arc::new(Mutex::new(PoolStatus::default())),
            }
        })
        .clone()
}

/// Client pour interroger QuestDB via le protocole PostgreSQL
///
/// Ce client permet de lire les données historiques stockées dans QuestDB
/// en utilisant des requêtes SQL via le wire protocol PostgreSQL.
pub struct HistorianClient {
    client: Object,
}

// Normalisation identique à DataValue::as_f64 avant le calcul des paires.
// Une baisse d'index est une remise à zéro ; la première mesure ne contribue pas.
const CONSUMPTION_TOTALS_SQL: &str = r#"
    WITH numeric_samples AS (
        SELECT timestamp,
            CASE value_type
                WHEN 'int' THEN cast(cast(value AS LONG) AS DOUBLE)
                WHEN 'bool' THEN CASE WHEN value IS NULL OR value = 0 THEN 0.0 ELSE 1.0 END
                ELSE value
            END AS reading
        FROM historian_data
        WHERE path = $1 AND timestamp BETWEEN $2 AND $3
          AND (value_type = 'bool' OR (value_type IN ('int', 'float') AND value IS NOT NULL))
    ), pairs AS (
        SELECT timestamp, reading,
            lag(reading) OVER (ORDER BY timestamp) AS previous_reading,
            lag(cast(timestamp AS LONG)) OVER (ORDER BY timestamp) AS previous_timestamp
        FROM numeric_samples
    )
    SELECT
        sum(CASE WHEN previous_reading IS NULL THEN 0.0
            WHEN reading >= previous_reading THEN reading - previous_reading
            ELSE reading END) AS cumulative,
        sum(CASE WHEN previous_reading IS NULL THEN 0.0
            ELSE (reading + previous_reading) / 2.0
                * (cast(timestamp AS LONG) - previous_timestamp) / 3600000000.0 END) AS integrated
    FROM pairs
"#;

impl HistorianClient {
    /// Se connecte à QuestDB via PostgreSQL
    ///
    /// # Arguments
    ///
    /// * `host` - Adresse du serveur QuestDB (ex: "127.0.0.1")
    /// * `port` - Port PostgreSQL de QuestDB (généralement 8812)
    pub async fn connect(host: &str, port: u16) -> Result<Self, PoolError> {
        Self::connect_with_config(host, port, &PoolConfig::default()).await
    }

    pub async fn connect_with_config(
        host: &str,
        port: u16,
        settings: &PoolConfig,
    ) -> Result<Self, PoolError> {
        let shared = connection_pool(host, port, settings);
        let result = async {
            let client = Self { client: shared.pool.get().await? };
            client.ensure_historian_table().await.map_err(PoolError::Backend)?;
            Ok(client)
        }.await;
        if shared.status.lock().unwrap().update(result.is_ok()) {
            match &result {
                Ok(_) => println!(
                    "[Historian] Accès PostgreSQL à QuestDB rétabli ({}:{})",
                    host, port
                ),
                Err(error) => eprintln!(
                    "[Historian] Accès PostgreSQL à QuestDB indisponible ({}:{}): {}",
                    host, port, error
                ),
            }
        }
        result
    }

    /// Requête les données brutes pour un chemin donné
    ///
    /// # Arguments
    ///
    /// * `path` - Chemin de la variable (ex: "section1.temp1.value")
    /// * `start` - Timestamp de début (microsecondes depuis epoch)
    /// * `end` - Timestamp de fin (microsecondes depuis epoch)
    /// * `limit` - Nombre maximum de points à retourner
    pub async fn query_raw(
        &self,
        path: &str,
        start: i64,
        end: i64,
        limit: i64,
    ) -> Result<Vec<DataPoint>, Error> {
        let query = r#"
            SELECT timestamp, path, value_type,
                   value, value_str, quality
            FROM historian_data
            WHERE path = $1 
              AND timestamp BETWEEN $2 AND $3
            ORDER BY timestamp DESC
            LIMIT $4
        "#;

        let start_dt = Self::micros_to_datetime(start);
        let end_dt = Self::micros_to_datetime(end);

        let rows = self
            .client
            .query(query, &[&path, &start_dt, &end_dt, &limit])
            .await?;

        let mut points = Vec::new();
        for row in rows {
            if let Some(point) = Self::row_to_datapoint(&row) {
                points.push(point);
            }
        }

        Ok(points)
    }

    /// Calcule les deux totaux dans QuestDB et ne transfère qu'une ligne.
    /// Toute la période est couverte, sans plafond arbitraire de relevés.
    pub async fn query_consumption_totals(
        &self,
        path: &str,
        start: i64,
        end: i64,
    ) -> Result<(f64, f64), Error> {
        let start_dt = Self::micros_to_datetime(start);
        let end_dt = Self::micros_to_datetime(end);
        let row = self.client.query_one(CONSUMPTION_TOTALS_SQL, &[&path, &start_dt, &end_dt]).await?;
        let cumulative: Option<f64> = row.get(0);
        let integrated: Option<f64> = row.get(1);
        Ok((cumulative.unwrap_or(0.0), integrated.unwrap_or(0.0)))
    }

    /// Parcourt une période complète sans plafond ni matérialisation de toutes les lignes.
    /// Le consommateur doit conserver ce client vivant jusqu'à la fin du flux.
    pub async fn stream_raw(
        &self,
        path: &str,
        start: i64,
        end: i64,
    ) -> Result<impl futures::Stream<Item = Result<DataPoint, Error>> + Send + 'static, Error> {
        use futures::StreamExt;
        let start_dt = Self::micros_to_datetime(start);
        let end_dt = Self::micros_to_datetime(end);
        let parameters: [&(dyn tokio_postgres::types::ToSql + Sync); 3] =
            [&path, &start_dt, &end_dt];
        let rows = self.client.query_raw(
            "SELECT timestamp, path, value_type, value, value_str, quality FROM historian_data \
             WHERE path = $1 AND timestamp BETWEEN $2 AND $3 ORDER BY timestamp DESC",
            parameters,
        ).await?;
        Ok(rows.filter_map(|row| {
            futures::future::ready(match row {
                Ok(row) => Self::row_to_datapoint(&row).map(Ok),
                Err(error) => Some(Err(error)),
            })
        }))
    }

    /// Initialise le schéma dès la connexion, sans attendre la première collecte.
    pub async fn ensure_historian_table(&self) -> Result<(), Error> {
        self.client.batch_execute(
            "CREATE TABLE IF NOT EXISTS historian_data \
             (timestamp TIMESTAMP, path SYMBOL, value_type STRING, value DOUBLE, value_str STRING, quality LONG) \
             TIMESTAMP(timestamp) PARTITION BY DAY WAL"
        ).await
    }

    /// Vérifie que les transactions déjà acceptées sont visibles avant de rechercher
    /// les doublons. Sans ce contrôle, deux imports rapprochés pourraient se doubler.
    pub async fn historian_wal_ready(&self) -> Result<bool, Error> {
        let rows = self.client.query(
            "SELECT suspended, writerTxn, sequencerTxn FROM wal_tables() WHERE name = 'historian_data'", &[],
        ).await?;
        Ok(rows
            .first()
            .map(|row| {
                let suspended: bool = row.get(0);
                let writer: i64 = row.get(1);
                let sequencer: i64 = row.get(2);
                !suspended && writer >= sequencer
            })
            .unwrap_or(true))
    }

    /// Exécute une seule insertion déjà encodée par `historian::insert`.
    /// Ne pas réessayer automatiquement : une rupture réseau après commit est ambiguë.
    pub async fn insert_statement(&self, sql: &str) -> Result<u64, Error> {
        let messages = self.client.simple_query(sql).await?;
        Ok(messages
            .into_iter()
            .filter_map(|message| match message {
                tokio_postgres::SimpleQueryMessage::CommandComplete(count) => Some(count),
                _ => None,
            })
            .sum())
    }

    /// Préparer un gros import hors de la table cible. BYPASS WAL garantit que
    /// chaque lot est lisible par le SELECT final dès son acquittement.
    /// `table` est un nom interne généré par UUID, jamais fourni par une requête HTTP.
    pub async fn stage_import(&self, table: &str, batches: &[String]) -> Result<(), Error> {
        let table = format!("\"{}\"", table.replace('"', "\"\""));
        self.client.batch_execute(&format!(
            "CREATE TABLE {table} (timestamp TIMESTAMP, path SYMBOL, value_type STRING, value DOUBLE, value_str STRING, quality LONG) TIMESTAMP(timestamp) PARTITION BY DAY BYPASS WAL"
        )).await?;
        for batch in batches {
            let sql = batch.replacen("INTO historian_data (", &format!("INTO {table} ("), 1);
            self.insert_statement(&sql).await?;
        }
        Ok(())
    }

    /// Le seul commit dans la table cible est une requête ATOMIC ... SELECT,
    /// compatible avec QuestDB 10 et indépendante de la taille du fichier CSV.
    pub async fn commit_import(&self, target: &str, staging: &str) -> Result<u64, Error> {
        let target = target.replace('"', "\"\"");
        let staging = staging.replace('"', "\"\"");
        self.insert_statement(&format!(
            "INSERT ATOMIC INTO \"{target}\" (timestamp,path,value_type,value,value_str,quality) SELECT timestamp,path,value_type,value,value_str,quality FROM \"{staging}\""
        )).await
    }

    /// Supprimer uniquement une table interne connue de l'appelant.
    pub async fn drop_import_table(&self, table: &str) -> Result<(), Error> {
        let table = table.replace('"', "\"\"");
        self.client
            .batch_execute(&format!("DROP TABLE IF EXISTS \"{table}\""))
            .await
    }

    /// Requête agrégée sur une période avec intervalles
    ///
    /// # Arguments
    ///
    /// * `path` - Chemin de la variable
    /// * `start` - Timestamp de début (microsecondes)
    /// * `end` - Timestamp de fin (microsecondes)
    /// * `interval` - Intervalle d'agrégation (ex: "1h", "5m", "1d")
    /// * `agg` - Fonction d'agrégation ("avg", "min", "max", "sum", "count")
    pub async fn query_aggregate(
        &self,
        path: &str,
        start: i64,
        end: i64,
        interval: &str,
        agg: &str,
    ) -> Result<Vec<AggregatePoint>, Error> {
        // QuestDB utilise SAMPLE BY pour les agrégations temporelles
        let query = format!(
            r#"
            SELECT timestamp, path, {}(value) as agg_value, count(*) as count
            FROM historian_data
            WHERE path = $1 
              AND timestamp BETWEEN $2 AND $3
            SAMPLE BY {}
            ALIGN TO CALENDAR
            "#,
            agg, interval
        );

        let start_dt = Self::micros_to_datetime(start);
        let end_dt = Self::micros_to_datetime(end);

        let rows = self
            .client
            .query(&query, &[&path, &start_dt, &end_dt])
            .await?;

        let mut points = Vec::new();
        for row in rows {
            // Colonne Postgres TIMESTAMP (sans fuseau) : lire en NaiveDateTime, pas
            // DateTime<Utc> (qui attend TIMESTAMPTZ et panique à la désérialisation sinon).
            let timestamp: NaiveDateTime = row.get(0);
            let path: String = row.get(1);
            let agg_value: Option<f64> = row.get(2);
            let count: i64 = row.get(3);

            points.push(AggregatePoint {
                timestamp: timestamp.and_utc().timestamp_micros(),
                path,
                agg_value: agg_value.unwrap_or(0.0),
                count,
            });
        }

        Ok(points)
    }

    /// Récupère la dernière valeur pour un chemin donné
    ///
    /// Utilise la clause LATEST ON de QuestDB pour une performance optimale
    pub async fn query_latest(&self, path: &str) -> Result<Option<DataPoint>, Error> {
        let query = r#"
            SELECT timestamp, path, value_type,
                   value, value_str, quality
            FROM historian_data
            WHERE path = $1
            LATEST ON timestamp PARTITION BY path
        "#;

        let rows = self.client.query(query, &[&path]).await?;

        if let Some(row) = rows.first() {
            Ok(Self::row_to_datapoint(row))
        } else {
            Ok(None)
        }
    }

    /// Récupère toutes les dernières valeurs pour une section donnée
    pub async fn query_latest_by_section(&self, section: &str) -> Result<Vec<DataPoint>, Error> {
        let query = r#"
            SELECT timestamp, path, value_type,
                   value, value_str, quality
            FROM historian_data
            WHERE starts_with(path, $1 || '.')
            LATEST ON timestamp PARTITION BY path
        "#;

        let rows = self.client.query(query, &[&section]).await?;

        let mut points = Vec::new();
        for row in rows {
            if let Some(point) = Self::row_to_datapoint(&row) {
                points.push(point);
            }
        }

        Ok(points)
    }

    /// Liste tous les chemins disponibles dans l'historian
    pub async fn list_paths(&self) -> Result<Vec<String>, Error> {
        let query = r#"
            SELECT DISTINCT path 
            FROM historian_data
            ORDER BY path
        "#;

        let rows = self.client.query(query, &[]).await?;

        let paths = rows.iter().map(|row| row.get::<_, String>(0)).collect();

        Ok(paths)
    }

    /// Convertit une ligne PostgreSQL en DataPoint
    fn row_to_datapoint(row: &tokio_postgres::Row) -> Option<DataPoint> {
        // Colonne Postgres TIMESTAMP (sans fuseau) : lire en NaiveDateTime, pas
        // DateTime<Utc> (qui attend TIMESTAMPTZ et panique à la désérialisation sinon — vu
        // en conditions réelles : "error deserializing column 0").
        let timestamp: NaiveDateTime = row.get(0);
        let path: String = row.get(1);
        let value_type_str: String = row.get(2);
        let value_numeric: Option<f64> = row.get(3);
        let value_str: Option<String> = row.get(4);
        // Écrit en ILP avec le suffixe entier 'i' (QuestDB LONG / Postgres BIGINT) : lire en
        // i64, pas i16, pour conserver les codes de qualité OPC UA sur 32 bits.
        let quality_i64: i64 = row.get(5);

        // Parse value_type
        let value_type = match value_type_str.as_str() {
            "int" => ValueType::Int,
            "float" => ValueType::Float,
            "bool" => ValueType::Bool,
            "string" => ValueType::String,
            _ => return None,
        };

        // Parse value
        let value = match value_type {
            ValueType::Int => DataValue::Int(value_numeric? as i64),
            ValueType::Float => DataValue::Float(value_numeric?),
            ValueType::Bool => DataValue::Bool(value_numeric.unwrap_or(0.0) != 0.0),
            ValueType::String => DataValue::String(value_str.unwrap_or_default()),
        };

        // Parse quality
        let quality = Quality::from_status_code(quality_i64);

        let mut point = DataPoint::from_path_value(path, value, quality);
        point.timestamp = timestamp.and_utc().timestamp_micros();
        Some(point)
    }

    /// Convertit un timestamp microsecondes en `NaiveDateTime` (lié directement en paramètre
    /// de requête). QuestDB expose son type `timestamp` comme un Postgres `TIMESTAMP` SANS
    /// fuseau horaire : binder un `DateTime<Utc>` cible `TIMESTAMPTZ` côté tokio-postgres et
    /// échoue avec `WrongType` (vu en conditions réelles) — il faut un `NaiveDateTime`.
    fn micros_to_datetime(micros: i64) -> NaiveDateTime {
        DateTime::from_timestamp(micros / 1_000_000, ((micros % 1_000_000) * 1000) as u32)
            .unwrap_or_default()
            .naive_utc()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn test_pool_status_reports_only_failure_and_recovery_transitions() {
        let mut status = PoolStatus::default();
        assert!(!status.update(true));
        assert!(status.update(false));
        for _ in 0..5 {
            assert!(!status.update(false));
        }
        assert!(status.update(true));
        assert!(!status.update(true));
        assert!(status.update(false));
    }

    #[test]
    fn test_pool_status_is_shared_by_destination_and_settings() {
        let settings = PoolConfig::default();
        let first = connection_pool("status-test", 8812, &settings);
        let second = connection_pool("status-test", 8812, &settings);
        assert!(Arc::ptr_eq(&first.status, &second.status));
        assert!(first.status.lock().unwrap().update(false));
        assert!(!second.status.lock().unwrap().update(false));
        let other = connection_pool("other-status-test", 8812, &settings);
        assert!(other.status.lock().unwrap().update(false));
    }

    async fn mock_postgres() -> (
        u16,
        Arc<AtomicUsize>,
        tokio::sync::oneshot::Sender<()>,
        tokio::task::JoinHandle<()>,
    ) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let count = Arc::new(AtomicUsize::new(0));
        let accepted = Arc::clone(&count);
        let (close, closed) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(async move {
            let mut first_closed = Some(closed);
            loop {
                let (mut stream, _) = listener.accept().await.unwrap();
                accepted.fetch_add(1, Ordering::SeqCst);
                let close_signal = first_closed.take();
                tokio::spawn(async move {
                    let length = stream.read_u32().await.unwrap();
                    let mut startup = vec![0; length as usize - 4];
                    stream.read_exact(&mut startup).await.unwrap();
                    stream
                        .write_all(b"R\0\0\0\x08\0\0\0\0Z\0\0\0\x05I")
                        .await
                        .unwrap();
                    let queries = async {
                        while let Ok(tag) = stream.read_u8().await {
                            let length = stream.read_u32().await.unwrap();
                            let mut payload = vec![0; length as usize - 4];
                            stream.read_exact(&mut payload).await.unwrap();
                            if tag == b'X' {
                                break;
                            }
                            assert_eq!(tag, b'Q');
                            let sql = std::str::from_utf8(&payload).unwrap();
                            assert!(sql.starts_with("CREATE TABLE IF NOT EXISTS historian_data "));
                            assert!(sql.contains("TIMESTAMP(timestamp) PARTITION BY DAY WAL"));
                            stream.write_all(b"C\0\0\0\x11CREATE TABLE\0Z\0\0\0\x05I").await.unwrap();
                        }
                    };
                    if let Some(closed) = close_signal {
                        tokio::select! {
                            _ = closed => {}
                            _ = queries => {}
                        }
                    } else {
                        queries.await;
                    }
                });
            }
        });
        (port, count, close, server)
    }

    #[tokio::test]
    async fn test_pool_reuses_connections_and_limits_concurrency() {
        let (port, count, _close, server) = mock_postgres().await;
        let first = HistorianClient::connect("127.0.0.1", port).await.unwrap();
        drop(first);
        let second = HistorianClient::connect("127.0.0.1", port).await.unwrap();
        assert_eq!(count.load(Ordering::SeqCst), 1);
        let mut held = vec![second];
        for _ in 0..3 {
            held.push(HistorianClient::connect("127.0.0.1", port).await.unwrap());
        }
        assert_eq!(count.load(Ordering::SeqCst), 4);
        assert!(tokio::time::timeout(
            Duration::from_millis(50),
            HistorianClient::connect("127.0.0.1", port)
        )
        .await
        .is_err());
        held.pop();
        let reused = HistorianClient::connect("127.0.0.1", port).await.unwrap();
        assert_eq!(count.load(Ordering::SeqCst), 4);
        drop(reused);
        drop(held);
        server.abort();
    }

    #[tokio::test]
    async fn test_pool_respects_configured_size_and_wait_timeout() {
        let (port, count, _close, server) = mock_postgres().await;
        let settings = PoolConfig {
            max_size: 2,
            wait_timeout_ms: 25,
            ..PoolConfig::default()
        };
        let first = HistorianClient::connect_with_config("127.0.0.1", port, &settings)
            .await
            .unwrap();
        let second = HistorianClient::connect_with_config("127.0.0.1", port, &settings)
            .await
            .unwrap();
        assert_eq!(count.load(Ordering::SeqCst), 2);
        let result = tokio::time::timeout(
            Duration::from_secs(1),
            HistorianClient::connect_with_config("127.0.0.1", port, &settings),
        )
        .await
        .unwrap();
        assert!(matches!(result, Err(PoolError::Timeout(_))));
        drop(first);
        let reused = HistorianClient::connect_with_config("127.0.0.1", port, &settings)
            .await
            .unwrap();
        assert_eq!(count.load(Ordering::SeqCst), 2);
        drop(reused);
        drop(second);
        server.abort();
    }

    #[tokio::test]
    async fn test_pool_replaces_a_closed_connection() {
        let (port, count, close, server) = mock_postgres().await;
        let first = HistorianClient::connect("127.0.0.1", port).await.unwrap();
        close.send(()).unwrap();
        tokio::time::timeout(Duration::from_secs(2), async {
            while !first.client.is_closed() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        drop(first);
        let second = HistorianClient::connect("127.0.0.1", port).await.unwrap();
        assert!(!second.client.is_closed());
        assert_eq!(count.load(Ordering::SeqCst), 2);
        drop(second);
        server.abort();
    }

    #[test]
    fn test_micros_to_datetime() {
        let micros = 1609459200000000i64; // 2021-01-01 00:00:00 UTC
        let dt = HistorianClient::micros_to_datetime(micros);
        assert_eq!(
            dt.format("%Y-%m-%dT%H:%M:%S").to_string(),
            "2021-01-01T00:00:00"
        );
    }
}

#[cfg(test)]
#[path = "integration_tests.rs"]
mod integration_tests;
