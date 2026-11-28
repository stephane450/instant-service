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
//! Accès QuestDB propre aux relevés Energy : migration de provenance, commit
//! atomique d'un lot et sélection des relevés éligibles au retrait.
//! Sous-module du client pour conserver sa connexion PostgreSQL privée.
//! Les droits, la confirmation et le journal restent à la charge des appelants.
use super::{DataPoint, HistorianClient};
use std::time::Duration;
use tokio_postgres::Error;

impl HistorianClient {
    /// Provenance des écritures Energy, absente sur les anciennes données et la collecte.
    pub async fn ensure_energy_readings_source(&self) -> Result<(), Error> {
        self.ensure_historian_table().await?;
        self.ensure_energy_source_column("historian_data").await
    }

    /// Le nom de table provient du serveur ou du test d'intégration isolé.
    /// Éviter ALTER IF NOT EXISTS : son no-op est refusé sur certaines tables WAL.
    pub(super) async fn ensure_energy_source_column(&self, table: &str) -> Result<(), Error> {
        let columns = format!(
            "SELECT * FROM table_columns('{}') WHERE \"column\"='energy_source'",
            table.replace('\'', "''")
        );
        if !self.client.query(&columns, &[]).await?.is_empty() {
            return Ok(());
        }
        let alter = format!(
            "ALTER TABLE \"{}\" ADD COLUMN energy_source STRING",
            table.replace('"', "\"\"")
        );
        match self.client.batch_execute(&alter).await {
            Ok(()) => Ok(()),
            // Une autre instance peut avoir ajouté la colonne entre les deux requêtes.
            Err(error) => {
                for _ in 0..20 {
                    if self
                        .client
                        .query(&columns, &[])
                        .await
                        .map(|rows| !rows.is_empty())
                        .unwrap_or(false)
                    {
                        return Ok(());
                    }
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
                Err(error)
            }
        }
    }

    /// Affecter un UUID immuable au lot lors du commit unique. La collecte
    /// automatique ne passe pas ici et conserve une provenance absente.
    pub async fn commit_energy_import(&self, staging: &str) -> Result<u64, Error> {
        let staging = staging.replace('"', "\"\"");
        let source = format!("energy-data:{}", uuid::Uuid::new_v4());
        self.insert_statement(&format!(
            "INSERT ATOMIC INTO historian_data (timestamp,path,value_type,value,value_str,quality,energy_source) SELECT timestamp,path,value_type,value,value_str,quality,'{source}' FROM \"{staging}\""
        )).await
    }

    /// Lecture semi-ouverte ordonnée pour une empreinte stable. La ligne en
    /// supplément permet au service de refuser une sélection dépassant sa limite.
    pub async fn energy_manual_points(
        &self,
        path: &str,
        from: i64,
        to: i64,
    ) -> Result<Vec<(DataPoint, String)>, Error> {
        let rows = self.client.query(
            "SELECT timestamp,path,value_type,value,value_str,quality,energy_source FROM historian_data WHERE path=$1 AND timestamp >= $2 AND timestamp < $3 AND energy_source LIKE 'energy-data:%' ORDER BY timestamp, energy_source, value_type, value, value_str, quality LIMIT 100001",
            &[&path, &Self::micros_to_datetime(from), &Self::micros_to_datetime(to)],
        ).await?;
        Ok(rows
            .iter()
            .filter_map(|row| Self::row_to_datapoint(row).map(|point| (point, row.get(6))))
            .collect())
    }
}
