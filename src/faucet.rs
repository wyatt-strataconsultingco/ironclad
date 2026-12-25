//! Testnet faucet rate limits and captcha hook.
//!
//! TESTNET ONLY. No real value.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::crypto::Address;
use crate::params::UNIT;

/// Default drip: 10 tICLD.
pub const DEFAULT_DRIP_SPARKS: u128 = 10 * UNIT;
/// Rate-limit window: 24 hours.
pub const DAY_SECS: u64 = 24 * 60 * 60;

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct FaucetLedger {
    pub by_address: HashMap<String, u64>,
    pub by_ip: HashMap<String, u64>,
}

impl FaucetLedger {
    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        fs::rename(tmp, path)?;
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub struct FaucetPolicy {
    pub drip_sparks: u128,
    pub window_secs: u64,
    pub captcha_verify_url: Option<String>,
    pub captcha_secret: Option<String>,
}

impl Default for FaucetPolicy {
    fn default() -> Self {
        Self {
            drip_sparks: DEFAULT_DRIP_SPARKS,
            window_secs: DAY_SECS,
            captcha_verify_url: None,
            captcha_secret: None,
        }
    }
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn check_rate_limit(
    ledger: &FaucetLedger,
    address: &str,
    ip: &str,
    now: u64,
    window_secs: u64,
) -> Result<(), String> {
    if let Some(prev) = ledger.by_address.get(address) {
        if now.saturating_sub(*prev) < window_secs {
            return Err("this address already received a drip in the last 24 hours".into());
        }
    }
    if let Some(prev) = ledger.by_ip.get(ip) {
        if now.saturating_sub(*prev) < window_secs {
            return Err("this IP already received a drip in the last 24 hours".into());
        }
    }
    Ok(())
}

pub fn record_drip(ledger: &mut FaucetLedger, address: &str, ip: &str, now: u64) {
    ledger.by_address.insert(address.to_string(), now);
    ledger.by_ip.insert(ip.to_string(), now);
}

pub fn parse_recipient(address: &str) -> Result<Address, String> {
    Address::parse(address).map_err(|e| e.to_string())
}

/// Captcha hook. If `verify_url` is unset, the check is skipped.
/// When set, POST `secret` and `response` as form fields (Turnstile/hCaptcha style).
pub fn verify_captcha(policy: &FaucetPolicy, token: Option<&str>) -> Result<(), String> {
    let Some(url) = policy.captcha_verify_url.as_deref() else {
        return Ok(());
    };
    let token = token
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "captcha token required".to_string())?;
    let secret = policy.captcha_secret.as_deref().unwrap_or("");
    let resp: serde_json::Value = ureq::post(url)
        .send_form(&[("secret", secret), ("response", token)])
        .map_err(|e| format!("captcha verify failed: {e}"))?
        .into_json()
        .map_err(|e| format!("captcha verify decode: {e}"))?;
    if resp.get("success").and_then(|v| v.as_bool()) == Some(true) {
        Ok(())
    } else {
        Err("captcha rejected".into())
    }
}

pub fn default_ledger_path(data_dir: &Path) -> PathBuf {
    data_dir.join("faucet-limits.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_limit_blocks_repeat_address_and_ip() {
        let mut ledger = FaucetLedger::default();
        let now = 1_000_000;
        check_rate_limit(&ledger, "addr", "1.1.1.1", now, DAY_SECS).unwrap();
        record_drip(&mut ledger, "addr", "1.1.1.1", now);
        assert!(check_rate_limit(&ledger, "addr", "8.8.8.8", now + 10, DAY_SECS).is_err());
        assert!(check_rate_limit(&ledger, "other", "1.1.1.1", now + 10, DAY_SECS).is_err());
        check_rate_limit(&ledger, "addr", "1.1.1.1", now + DAY_SECS, DAY_SECS).unwrap();
    }

    #[test]
    fn captcha_skipped_when_unconfigured() {
        let policy = FaucetPolicy::default();
        verify_captcha(&policy, None).unwrap();
    }
}
