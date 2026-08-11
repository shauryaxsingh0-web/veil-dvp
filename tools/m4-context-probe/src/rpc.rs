//! Minimal JSON-RPC transport over `curl`.
//!
//! Deliberately not `solana-rpc-client`: that crate pulls
//! `solana-transaction-status-client-types`, which cannot be resolved alongside
//! the `solana-transaction 3.x` family the confidential-transfer instruction
//! crates require. Transport has no bearing on what an instruction *contains*,
//! so the probe keeps the official crates where they matter — proof generation
//! and instruction construction — and talks to the validator over plain HTTP.
//!
//! Localnet only. No credentials, no secrets, nothing printed.

use std::process::Command;

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde_json::{json, Value};
use solana_address::Address;
use solana_transaction::Transaction;

pub struct Rpc {
    url: String,
}

pub struct AccountInfo {
    pub lamports: u64,
    pub owner: Address,
    pub data: Vec<u8>,
}

/// Outcome of submitting a transaction: either a confirmed signature, or the
/// error plus whatever logs the validator returned.
pub struct SendResult {
    pub signature: Option<String>,
    pub error: Option<String>,
    pub logs: Vec<String>,
}

impl Rpc {
    pub fn new(url: &str) -> Self {
        Self {
            url: url.to_string(),
        }
    }

    fn call(&self, method: &str, params: Value) -> Value {
        let body = json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}).to_string();
        let out = Command::new("curl")
            .args([
                "-s",
                "--max-time",
                "120",
                "-X",
                "POST",
                "-H",
                "Content-Type: application/json",
                "-d",
                &body,
                &self.url,
            ])
            .output()
            .unwrap_or_else(|e| panic!("curl failed: {e}"));
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
            panic!(
                "bad JSON-RPC response to {method}: {e}\n{}",
                String::from_utf8_lossy(&out.stdout)
            )
        })
    }

    pub fn slot(&self) -> u64 {
        self.call("getSlot", json!([{"commitment":"confirmed"}]))["result"]
            .as_u64()
            .unwrap_or(0)
    }

    pub fn latest_blockhash(&self) -> String {
        self.call("getLatestBlockhash", json!([{"commitment":"confirmed"}]))["result"]["value"]
            ["blockhash"]
            .as_str()
            .expect("blockhash")
            .to_string()
    }

    pub fn balance(&self, address: &Address) -> u64 {
        self.call(
            "getBalance",
            json!([address.to_string(), {"commitment":"confirmed"}]),
        )["result"]["value"]
            .as_u64()
            .unwrap_or(0)
    }

    pub fn rent_exempt(&self, space: usize) -> u64 {
        self.call(
            "getMinimumBalanceForRentExemption",
            json!([space, {"commitment":"confirmed"}]),
        )["result"]
            .as_u64()
            .expect("rent")
    }

    pub fn account(&self, address: &Address) -> Option<AccountInfo> {
        let v = self.call(
            "getAccountInfo",
            json!([address.to_string(), {"encoding":"base64","commitment":"confirmed"}]),
        );
        let val = v["result"]["value"].clone();
        if val.is_null() {
            return None;
        }
        let data = val["data"][0].as_str()?;
        Some(AccountInfo {
            lamports: val["lamports"].as_u64()?,
            owner: val["owner"].as_str()?.parse().ok()?,
            data: B64.decode(data).ok()?,
        })
    }

    pub fn account_data(&self, address: &Address) -> Option<Vec<u8>> {
        self.account(address).map(|a| a.data)
    }

    /// Submit and wait for `confirmed`. Preflight is left ON so a rejected
    /// transaction returns its logs.
    pub fn send_and_confirm(&self, tx: &Transaction) -> SendResult {
        let wire = B64.encode(bincode::serialize(tx).expect("serialize"));
        let v = self.call(
            "sendTransaction",
            json!([wire, {"encoding":"base64","preflightCommitment":"confirmed"}]),
        );

        if let Some(err) = v.get("error") {
            let logs = err["data"]["logs"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|l| l.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            return SendResult {
                signature: None,
                error: Some(
                    err["message"]
                        .as_str()
                        .unwrap_or(&err.to_string())
                        .to_string(),
                ),
                logs,
            };
        }

        let sig = match v["result"].as_str() {
            Some(s) => s.to_string(),
            None => {
                return SendResult {
                    signature: None,
                    error: Some(format!("no signature in response: {v}")),
                    logs: Vec::new(),
                }
            }
        };

        // Poll to `confirmed`. A transaction can pass preflight and still fail
        // on chain, so the status is what decides success.
        for _ in 0..60 {
            let s = self.call(
                "getSignatureStatuses",
                json!([[sig.clone()], {"searchTransactionHistory": true}]),
            );
            let st = s["result"]["value"][0].clone();
            if !st.is_null() {
                let conf = st["confirmationStatus"].as_str().unwrap_or("");
                if conf == "confirmed" || conf == "finalized" {
                    if !st["err"].is_null() {
                        return SendResult {
                            signature: Some(sig.clone()),
                            error: Some(format!("on-chain error: {}", st["err"])),
                            logs: self.logs_for(&sig),
                        };
                    }
                    return SendResult {
                        signature: Some(sig),
                        error: None,
                        logs: Vec::new(),
                    };
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
        SendResult {
            signature: Some(sig),
            error: Some("timed out waiting for confirmation".into()),
            logs: Vec::new(),
        }
    }

    fn transaction(&self, signature: &str) -> Value {
        self.call(
            "getTransaction",
            json!([signature, {"encoding":"json","commitment":"confirmed","maxSupportedTransactionVersion":0}]),
        )
    }

    pub fn logs_for(&self, signature: &str) -> Vec<String> {
        self.transaction(signature)["result"]["meta"]["logMessages"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|l| l.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn compute_units(&self, signature: &str) -> Option<u64> {
        self.transaction(signature)["result"]["meta"]["computeUnitsConsumed"].as_u64()
    }

    /// Simulate without submitting. Used to recover logs for a transaction the
    /// node refused before execution.
    pub fn simulate(&self, tx: &Transaction) -> (Option<String>, Vec<String>) {
        let wire = B64.encode(bincode::serialize(tx).expect("serialize"));
        let v = self.call(
            "simulateTransaction",
            json!([wire, {"encoding":"base64","commitment":"confirmed","sigVerify":false,"replaceRecentBlockhash":true}]),
        );
        let val = &v["result"]["value"];
        let logs = val["logs"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|l| l.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let err = if val["err"].is_null() {
            None
        } else {
            Some(val["err"].to_string())
        };
        (err, logs)
    }
}
