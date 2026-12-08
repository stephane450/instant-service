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
//! Limitation des tentatives de connexion échouées (anti force brute), par adresse IP client.
//!
//! Volontairement pas par nom d'utilisateur : n'importe qui pourrait sinon verrouiller le
//! compte d'un autre (ex. "admin") en échouant exprès.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Arc;
use crate::lock::Mutex;
use std::time::{Duration, Instant};

/// Paramètres (section `security.login_rate_limit` de `server_config.json`)
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LoginRateLimitConfig {
    pub enabled: bool,
    /// Nombre d'échecs tolérés dans la fenêtre avant verrouillage
    pub max_attempts: u32,
    /// Fenêtre de comptage des échecs, en secondes
    pub window_seconds: u64,
    /// Durée du verrouillage une fois le seuil atteint, en secondes
    pub lockout_seconds: u64,
}

impl Default for LoginRateLimitConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            max_attempts: 5,
            window_seconds: 300,
            lockout_seconds: 900,
        }
    }
}

#[derive(Debug)]
struct Entry {
    failures: u32,
    window_start: Instant,
    locked_until: Option<Instant>,
}

/// Au-delà, les entrées inactives sont purgées à chaque échec (borne mémoire)
const PURGE_THRESHOLD: usize = 10_000;

#[derive(Clone)]
pub struct LoginRateLimiter {
    config: LoginRateLimitConfig,
    entries: Arc<Mutex<HashMap<IpAddr, Entry>>>,
}

impl LoginRateLimiter {
    pub fn new(config: LoginRateLimitConfig) -> Self {
        Self {
            config,
            entries: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// `Err(durée restante)` si l'adresse est actuellement verrouillée.
    pub fn check(&self, ip: IpAddr) -> Result<(), Duration> {
        self.check_at(ip, Instant::now())
    }

    pub fn record_failure(&self, ip: IpAddr) {
        self.record_failure_at(ip, Instant::now());
    }

    pub fn record_success(&self, ip: IpAddr) {
        if self.config.enabled {
            self.entries
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&ip);
        }
    }

    fn check_at(&self, ip: IpAddr, now: Instant) -> Result<(), Duration> {
        if !self.config.enabled {
            return Ok(());
        }
        let entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        match entries.get(&ip).and_then(|e| e.locked_until) {
            Some(until) if until > now => Err(until - now),
            _ => Ok(()),
        }
    }

    fn record_failure_at(&self, ip: IpAddr, now: Instant) {
        if !self.config.enabled {
            return;
        }
        let window = Duration::from_secs(self.config.window_seconds);
        let lockout = Duration::from_secs(self.config.lockout_seconds);
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());

        if entries.len() > PURGE_THRESHOLD {
            entries.retain(|_, e| {
                e.locked_until.is_some_and(|u| u > now)
                    || now.duration_since(e.window_start) < window
            });
        }

        let entry = entries.entry(ip).or_insert(Entry {
            failures: 0,
            window_start: now,
            locked_until: None,
        });
        let lock_expired = entry.locked_until.is_some_and(|u| u <= now);
        if lock_expired || now.duration_since(entry.window_start) >= window {
            *entry = Entry {
                failures: 0,
                window_start: now,
                locked_until: None,
            };
        }
        entry.failures += 1;
        if entry.failures >= self.config.max_attempts.max(1) {
            entry.locked_until = Some(now + lockout);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limiter(max_attempts: u32) -> LoginRateLimiter {
        LoginRateLimiter::new(LoginRateLimitConfig {
            enabled: true,
            max_attempts,
            window_seconds: 60,
            lockout_seconds: 120,
        })
    }

    fn ip() -> IpAddr {
        "192.168.1.10".parse().unwrap()
    }

    #[test]
    fn locks_after_max_attempts() {
        let l = limiter(3);
        let t0 = Instant::now();
        l.record_failure_at(ip(), t0);
        l.record_failure_at(ip(), t0);
        assert!(l.check_at(ip(), t0).is_ok());
        l.record_failure_at(ip(), t0);
        assert!(l.check_at(ip(), t0).is_err());
    }

    #[test]
    fn lock_expires_after_lockout() {
        let l = limiter(1);
        let t0 = Instant::now();
        l.record_failure_at(ip(), t0);
        assert!(l.check_at(ip(), t0 + Duration::from_secs(119)).is_err());
        assert!(l.check_at(ip(), t0 + Duration::from_secs(121)).is_ok());
    }

    #[test]
    fn failures_outside_window_are_forgotten() {
        let l = limiter(2);
        let t0 = Instant::now();
        l.record_failure_at(ip(), t0);
        l.record_failure_at(ip(), t0 + Duration::from_secs(61));
        assert!(l.check_at(ip(), t0 + Duration::from_secs(61)).is_ok());
    }

    #[test]
    fn success_resets_counter() {
        let l = limiter(2);
        let t0 = Instant::now();
        l.record_failure_at(ip(), t0);
        l.record_success(ip());
        l.record_failure_at(ip(), t0);
        assert!(l.check_at(ip(), t0).is_ok());
    }

    #[test]
    fn disabled_never_locks() {
        let l = LoginRateLimiter::new(LoginRateLimitConfig {
            enabled: false,
            ..LoginRateLimitConfig::default()
        });
        let t0 = Instant::now();
        for _ in 0..20 {
            l.record_failure_at(ip(), t0);
        }
        assert!(l.check_at(ip(), t0).is_ok());
    }
}
