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
//! Essai réel, explicite et isolé : ne modifie jamais historian_data.
//! QUESTDB_TEST_PG_ADDRESS=127.0.0.1:8812 cargo test questdb_csv_import_roundtrip -- --ignored
use super::HistorianClient;
use crate::{
    energy::readings,
    historian::{DataPoint, DataValue, Quality},
};
use chrono::DateTime;
use futures::FutureExt;
use std::panic::AssertUnwindSafe;

#[tokio::test]
#[ignore = "Nécessite QUESTDB_TEST_PG_ADDRESS ; table unique supprimée après le test"]
async fn questdb_energy_period_delete() {
    let address = std::env::var("QUESTDB_TEST_PG_ADDRESS").unwrap();
    let (host, port) = address.rsplit_once(':').unwrap();
    let client = HistorianClient::connect(host, port.parse().unwrap())
        .await
        .unwrap();
    let table = format!("energy_delete_test_{}", uuid::Uuid::new_v4().simple());
    client.client.batch_execute(&format!("CREATE TABLE {table} (timestamp TIMESTAMP,path SYMBOL,value_type STRING,value DOUBLE,value_str STRING,quality LONG) TIMESTAMP(timestamp) PARTITION BY DAY WAL")).await.unwrap();
    let result = AssertUnwindSafe(async {
        for _ in 0..2 {
            client.ensure_energy_source_column(&table).await.unwrap();
        }
        // Deux points manuels dans la période, une collecte à la même date,
        // un point à la borne de fin et un point d'une autre série.
        client.insert_statement(&format!("INSERT INTO {table} (timestamp,path,value_type,value,quality,energy_source) VALUES (1000,'meter','float',1,0,'energy-data:batch'),(1500,'meter','float',2,0,'energy-data:batch'),(1500,'meter','float',3,0,null),(2000,'meter','float',4,0,'energy-data:batch'),(1500,'other','float',5,0,'energy-data:batch'),(1600,'meter','float',6,0,'energy-data:new-batch')")).await.unwrap();
        wait_wal(&client, &table).await;
        let sql = crate::historian::archive::statement("meter", 1000, 2000, "archive", &["energy-data:batch".into()]).unwrap().replacen("UPDATE historian_data", &format!("UPDATE {table}"), 1);
        client.insert_statement(&sql).await.unwrap();
        wait_wal(&client, &table).await;
        let rows = client.client.query(&format!("SELECT path,value FROM {table} ORDER BY value"), &[]).await.unwrap();
        let paths: Vec<String> = rows.iter().map(|row| row.get(0)).collect();
        assert_eq!(paths, ["archive", "archive", "meter", "meter", "other", "meter"]);
    }).catch_unwind().await;
    client.drop_import_table(&table).await.unwrap();
    if let Err(error) = result {
        std::panic::resume_unwind(error);
    }
}

#[tokio::test]
#[ignore = "Nécessite une instance QuestDB et QUESTDB_TEST_PG_ADDRESS ; crée puis supprime une table de test unique"]
async fn questdb_csv_import_roundtrip() {
    let address = std::env::var("QUESTDB_TEST_PG_ADDRESS").expect("QUESTDB_TEST_PG_ADDRESS requis");
    let (host, port) = address.rsplit_once(':').expect("Adresse host:port requise");
    let port: u16 = port.parse().unwrap();
    let client = HistorianClient::connect(host, port).await.unwrap();
    let table = format!("energy_import_test_{}", uuid::Uuid::new_v4().simple());
    client.client.batch_execute(&format!(
        "CREATE TABLE {table} (timestamp TIMESTAMP, path SYMBOL, value_type STRING, value DOUBLE, value_str STRING, quality LONG) TIMESTAMP(timestamp) PARTITION BY DAY WAL"
    )).await.unwrap();

    // Nettoyer la table même si une assertion échoue ; ne supprimer aucune table existante.
    let result = AssertUnwindSafe(async {
        let csv = "timestamp;value;quality;value_type\n\
2026-11-01T00:00:00.000001Z;123.45;Good;float\n\
2026-11-01T00:00:01.000002Z;42;Bad;int\n\
2026-11-01T00:00:02.000003Z;true;Uncertain;bool\n\
2026-11-01T00:00:03.000004Z;\"été; l'index \"\"corrigé\"\"\nligne suivante\";Good;string\n";
        let preview = readings::import::prepare(csv);
        assert!(preview.valid, "CSV de test invalide");
        let points: Vec<_> = preview.rows.iter().map(|row| {
            let mut point = DataPoint::from_path_value("test.'meter.value".into(), row.value.clone(), row.quality);
            point.timestamp = row.timestamp_us;
            point
        }).collect();
        let sql = crate::historian::insert::statement(&points).unwrap()
            .replacen("INTO historian_data (", &format!("INTO {table} ("), 1);
        assert_eq!(client.insert_statement(&sql).await.unwrap(), 4, "Nombre de lignes annoncé par QuestDB");

        // Attendre l'application WAL réelle, sans réémettre l'insertion.
        wait_wal(&client, &table).await;
        let rows = client.client.query(&format!(
            "SELECT timestamp, path, value_type, value, value_str, quality FROM {table} ORDER BY timestamp"
        ), &[]).await.unwrap();
        assert_eq!(rows.len(), points.len());
        let mut exported = String::from(readings::export::HEADER);
        for (row, expected) in rows.iter().zip(&points) {
            let point = HistorianClient::row_to_datapoint(row).unwrap();
            assert_eq!(point.timestamp, expected.timestamp);
            assert_eq!(point.path, expected.path);
            assert_eq!(point.quality, expected.quality);
            assert_eq!(serde_json::to_value(&point.value).unwrap(), serde_json::to_value(&expected.value).unwrap());
            exported.push_str(&readings::export::row(&readings::Reading {
                timestamp_us: point.timestamp, value: point.value, quality: point.quality,
            }));
        }
        assert!(readings::import::prepare(&exported).valid, "Export réel non réimportable");

        // Une correction conditionnelle conserve le type et la date, puis refuse
        // silencieusement une ancienne version : vérifier la valeur réellement relue.
        let correction = crate::historian::update::statement(&points[0].path, points[0].timestamp,
            &points[0].value, points[0].quality, &DataValue::Float(150.5)).unwrap()
            .replacen("UPDATE historian_data ", &format!("UPDATE {table} "), 1);
        client.insert_statement(&correction).await.unwrap();
        wait_wal(&client, &table).await;
        let stale = crate::historian::update::statement(&points[0].path, points[0].timestamp,
            &points[0].value, points[0].quality, &DataValue::Float(999.)).unwrap()
            .replacen("UPDATE historian_data ", &format!("UPDATE {table} "), 1);
        client.insert_statement(&stale).await.unwrap();
        wait_wal(&client, &table).await;
        let corrected = client.client.query(&format!("SELECT timestamp, path, value_type, value, value_str, quality FROM {table} ORDER BY timestamp LIMIT 1"), &[]).await.unwrap();
        let corrected = HistorianClient::row_to_datapoint(&corrected[0]).unwrap();
        assert!(matches!(corrected.value, DataValue::Float(value) if value == 150.5));
        assert_eq!(corrected.timestamp, points[0].timestamp);
        assert_eq!(corrected.quality, points[0].quality);

        // Valider un volume indépendant des pages de 250 lignes de l'interface.
        let bulk_start = DateTime::parse_from_rfc3339("2026-11-03T00:00:00Z").unwrap().timestamp_micros();
        let bulk: Vec<_> = (0..100_000).map(|index| {
            let mut point = DataPoint::from_path_value("test.bulk.value".into(), DataValue::Float(index as f64 + 0.5), Quality::Good);
            point.timestamp = bulk_start + index * 1_000_000;
            point
        }).collect();
        let staging = format!("{}_stage", table);
        let batches = crate::historian::insert::batches(&bulk).unwrap();
        client.stage_import(&staging, &batches).await.unwrap();
        assert_eq!(client.commit_import(&table, &staging).await.unwrap(), 100_000);
        client.drop_import_table(&staging).await.unwrap();
        wait_wal(&client, &table).await;
        let rows = client.client.query(&format!("SELECT count() FROM {table}"), &[]).await.unwrap();
        assert_eq!(rows[0].get::<_, i64>(0), 100_004);

        // Un lot contenant une ligne impossible à convertir doit laisser le compte inchangé.
        let mut extra = DataPoint::from_path_value("test.atomic.value".into(), DataValue::Float(9.), Quality::Good);
        extra.timestamp = DateTime::parse_from_rfc3339("2026-11-02T00:00:00Z").unwrap().timestamp_micros();
        let valid = crate::historian::insert::statement(&[extra]).unwrap()
            .replacen("INTO historian_data (", &format!("INTO {table} ("), 1);
        let invalid = format!("{valid},('2026-11-02T00:00:01Z','test.atomic.value','float','invalid_number','',0)");
        assert!(client.insert_statement(&invalid).await.is_err());
        wait_wal(&client, &table).await;
        let rows = client.client.query(&format!("SELECT count() FROM {table}"), &[]).await.unwrap();
        assert_eq!(rows[0].get::<_, i64>(0), 100_004, "Le lot invalide a écrit des données partielles");
    }).catch_unwind().await;
    // Reprendre une connexion valide si le scénario a détecté une rupture PG.
    let cleanup = HistorianClient::connect(host, port).await.unwrap();
    cleanup
        .drop_import_table(&format!("{}_stage", table))
        .await
        .expect("Nettoyage de la table de préparation");
    cleanup
        .drop_import_table(&table)
        .await
        .expect("Nettoyage de la table de test");
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}

/// Attendre la visibilité aussi après un refus : un comptage immédiat pourrait
/// masquer une insertion partielle encore en attente dans le WAL.
async fn wait_wal(client: &HistorianClient, table: &str) {
    tokio::time::timeout(std::time::Duration::from_secs(15), async {
        loop {
            let rows = client
                .client
                .query(
                    &format!(
                "SELECT suspended, writerTxn, sequencerTxn FROM wal_tables() WHERE name = '{table}'"
            ),
                    &[],
                )
                .await
                .unwrap();
            assert!(!rows[0].get::<_, bool>(0), "WAL suspendu");
            if rows[0].get::<_, i64>(1) >= rows[0].get::<_, i64>(2) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("Application WAL trop longue");
}
