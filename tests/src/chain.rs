//! Talking to a real validator, from inside the workspace.
//!
//! The LiteSVM suite in the rest of this crate cannot reach the ZK ElGamal Proof
//! program — LiteSVM has no such native program — so anything that depends on a
//! verified proof has to run against an actual validator. This module is the
//! transport for that.
//!
//! ## Why a hand-rolled JSON-RPC client
//!
//! Not `solana-rpc-client`: it pulls `solana-transaction-status-client-types`,
//! which cannot be resolved alongside the crate family the Anchor 1.1.2 programs
//! are pinned to. Transport has no bearing on what an instruction *contains*, so
//! the important crates stay correct and the HTTP is plain `curl`.
//!
//! This is the same reasoning, and largely the same code, as
//! `tools/m4-context-probe/src/rpc.rs`. That probe lives outside the workspace on
//! the `solana-zk-sdk 7.0.1` family because it had to reproduce what
//! `spl-token-cli` writes. This one is inside, on `4.0.0`, because it has to
//! reproduce what `veil-settlement` expects — and `tests/confidential/encoding_parity.rs`
//! is the proof that those two families emit identical bytes.
//!
//! ## Secrets
//!
//! Nothing here prints or serialises key material. Output is public addresses,
//! sizes, counts, compute units and error strings.

use std::process::Command;
use std::str::FromStr;

use anchor_lang::prelude::Pubkey;
use anchor_lang::solana_program::instruction::Instruction;
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde_json::{json, Value};
use solana_hash::Hash;
use solana_keypair::Keypair;
use solana_message::Message;
use solana_signer::Signer;
use solana_transaction::Transaction;

/// Legacy transactions cap at this many serialised bytes.
pub const PACKET_LIMIT: usize = 1232;

/// Abort with a message. The harness is a measuring instrument: a step that
/// cannot be completed must stop the run rather than produce a number nobody
/// can interpret.
pub fn fatal(msg: &str) -> ! {
    eprintln!("\nFATAL: {msg}");
    std::process::exit(2)
}

pub struct Rpc {
    url: String,
}

pub struct Account {
    pub lamports: u64,
    pub owner: Pubkey,
    pub data: Vec<u8>,
}

/// Outcome of submitting a transaction: a confirmed signature, or the error and
/// whatever logs the validator gave back.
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
            .unwrap_or_else(|e| fatal(&format!("curl failed: {e}")));
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
            fatal(&format!(
                "bad JSON-RPC response to {method}: {e}\n{}",
                String::from_utf8_lossy(&out.stdout)
            ))
        })
    }

    pub fn slot(&self) -> u64 {
        self.call("getSlot", json!([{"commitment":"confirmed"}]))["result"]
            .as_u64()
            .unwrap_or(0)
    }

    pub fn latest_blockhash(&self) -> Hash {
        let s = self.call("getLatestBlockhash", json!([{"commitment":"confirmed"}]))["result"]
            ["value"]["blockhash"]
            .as_str()
            .unwrap_or_else(|| fatal("no blockhash in response"))
            .to_string();
        Hash::from_str(&s).unwrap_or_else(|_| fatal("unparsable blockhash"))
    }

    /// The cluster's own clock, which is what `Clock::get()` reports on chain.
    /// Quote expiries are compared against this, not against the host's wall
    /// clock — a local validator's genesis need not match either.
    pub fn block_time(&self) -> i64 {
        let slot = self.slot();
        self.call("getBlockTime", json!([slot]))["result"]
            .as_i64()
            .unwrap_or_else(|| fatal("validator returned no block time"))
    }

    pub fn balance(&self, address: &Pubkey) -> u64 {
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
            .unwrap_or_else(|| fatal("no rent figure in response"))
    }

    pub fn account(&self, address: &Pubkey) -> Option<Account> {
        let v = self.call(
            "getAccountInfo",
            json!([address.to_string(), {"encoding":"base64","commitment":"confirmed"}]),
        );
        let val = v["result"]["value"].clone();
        if val.is_null() {
            return None;
        }
        let data = val["data"][0].as_str()?;
        Some(Account {
            lamports: val["lamports"].as_u64()?,
            owner: val["owner"].as_str()?.parse().ok()?,
            data: B64.decode(data).ok()?,
        })
    }

    pub fn account_data(&self, address: &Pubkey) -> Option<Vec<u8>> {
        self.account(address).map(|a| a.data)
    }

    /// Request an airdrop and wait for it to land.
    pub fn airdrop(&self, address: &Pubkey, lamports: u64) {
        let before = self.balance(address);
        let v = self.call("requestAirdrop", json!([address.to_string(), lamports]));
        if v.get("error").is_some() {
            fatal(&format!("airdrop failed: {v}"));
        }
        for _ in 0..60 {
            if self.balance(address) > before {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
        fatal("airdrop did not land");
    }

    /// Submit and wait for `confirmed`. Preflight stays ON so a rejected
    /// transaction comes back with its logs attached.
    pub fn send_and_confirm(&self, tx: &Transaction) -> SendResult {
        let wire = B64.encode(bincode::serialize(tx).unwrap_or_else(|_| fatal("serialize")));
        let v = self.call(
            "sendTransaction",
            json!([wire, {"encoding":"base64","preflightCommitment":"confirmed"}]),
        );

        if let Some(err) = v.get("error") {
            return SendResult {
                signature: None,
                error: Some(
                    err["message"]
                        .as_str()
                        .unwrap_or(&err.to_string())
                        .to_string(),
                ),
                logs: string_array(&err["data"]["logs"]),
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

        // A transaction can pass preflight and still fail on chain, so the
        // status is what decides success — not the fact that it was accepted.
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
        string_array(&self.transaction(signature)["result"]["meta"]["logMessages"])
    }

    pub fn compute_units(&self, signature: &str) -> Option<u64> {
        self.transaction(signature)["result"]["meta"]["computeUnitsConsumed"].as_u64()
    }

    /// Simulate without submitting. Recovers logs for a transaction the node
    /// refused before execution.
    pub fn simulate(&self, tx: &Transaction) -> (Option<String>, Vec<String>) {
        let wire = B64.encode(bincode::serialize(tx).unwrap_or_else(|_| fatal("serialize")));
        let v = self.call(
            "simulateTransaction",
            json!([wire, {"encoding":"base64","commitment":"confirmed","sigVerify":false,"replaceRecentBlockhash":true}]),
        );
        let val = &v["result"]["value"];
        let err = if val["err"].is_null() {
            None
        } else {
            Some(val["err"].to_string())
        };
        (err, string_array(&val["logs"]))
    }
}

fn string_array(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|l| l.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// One submitted transaction and everything measurable about it.
pub struct Sent {
    pub signature: String,
    pub size: usize,
    pub accounts: usize,
    pub writable: usize,
    pub signers: usize,
    pub compute_units: Option<u64>,
    pub error: Option<String>,
    pub logs: Vec<String>,
}

impl Sent {
    pub fn ok(&self) -> bool {
        self.error.is_none()
    }

    /// The first log line mentioning an Anchor error, for a readable report.
    pub fn error_summary(&self) -> String {
        match &self.error {
            None => "OK".into(),
            Some(e) => {
                let named = self
                    .logs
                    .iter()
                    .find(|l| l.contains("Error Code:") || l.contains("Error:"));
                match named {
                    Some(l) => l.trim().to_string(),
                    None => e.lines().next().unwrap_or(e).to_string(),
                }
            }
        }
    }
}

/// A validator connection plus the bookkeeping the harness needs.
pub struct Chain {
    pub rpc: Rpc,
    /// Every step, in order, for the artifact.
    pub events: Vec<String>,
}

impl Chain {
    pub fn new(url: &str) -> Self {
        Self {
            rpc: Rpc::new(url),
            events: Vec::new(),
        }
    }

    /// Account, writable and signer counts, using the runtime's privilege rule.
    fn stats(msg: &Message) -> (usize, usize, usize) {
        let h = msg.header;
        let n = msg.account_keys.len();
        let sig = h.num_required_signatures as usize;
        let writable = (0..n)
            .filter(|&i| {
                (i < sig.saturating_sub(h.num_readonly_signed_accounts as usize))
                    || (i >= sig && i < n.saturating_sub(h.num_readonly_unsigned_accounts as usize))
            })
            .count();
        (n, writable, sig)
    }

    /// Build and sign without submitting, so the size can be measured first.
    pub fn build(&self, ixs: &[Instruction], payer: &Pubkey, signers: &[&Keypair]) -> Transaction {
        let bh = self.rpc.latest_blockhash();
        let msg = Message::new(ixs, Some(payer));
        let mut tx = Transaction::new_unsigned(msg);
        tx.sign(signers, bh);
        tx
    }

    pub fn tx_size(tx: &Transaction) -> usize {
        bincode::serialize(tx).map(|v| v.len()).unwrap_or(0)
    }

    /// Send, confirm, and record. Never panics on a failed transaction:
    /// several steps expect failure, and recording it *is* the result.
    pub fn send(&mut self, label: &str, ixs: &[Instruction], signers: &[&Keypair]) -> Sent {
        let payer = signers
            .first()
            .unwrap_or_else(|| fatal("send with no signers"))
            .pubkey();
        let tx = self.build(ixs, &payer, signers);
        let (accounts, writable, nsig) = Self::stats(&tx.message);
        let size = Self::tx_size(&tx);

        let r = self.rpc.send_and_confirm(&tx);
        let sent = match (&r.signature, &r.error) {
            (Some(sig), None) => Sent {
                signature: sig.clone(),
                size,
                accounts,
                writable,
                signers: nsig,
                compute_units: self.rpc.compute_units(sig),
                error: None,
                logs: Vec::new(),
            },
            _ => {
                let mut logs = r.logs.clone();
                if logs.is_empty() {
                    logs = self.rpc.simulate(&tx).1;
                }
                Sent {
                    signature: r.signature.clone().unwrap_or_default(),
                    size,
                    accounts,
                    writable,
                    signers: nsig,
                    compute_units: None,
                    error: Some(r.error.clone().unwrap_or_else(|| "unknown".into())),
                    logs,
                }
            }
        };
        self.record(label, &sent);
        sent
    }

    /// As [`Chain::send`], but a failure stops the run. For steps whose success
    /// every later step depends on.
    pub fn must(&mut self, label: &str, ixs: &[Instruction], signers: &[&Keypair]) -> Sent {
        let s = self.send(label, ixs, signers);
        if !s.ok() {
            for l in &s.logs {
                eprintln!("      | {l}");
            }
            fatal(&format!("{label} failed: {}", s.error_summary()));
        }
        s
    }

    fn record(&mut self, label: &str, s: &Sent) {
        println!(
            "  {:<40} {:>5}B acct={:<3} w={:<2} cu={:<8} {}",
            label,
            s.size,
            s.accounts,
            s.writable,
            s.compute_units
                .map(|c| c.to_string())
                .unwrap_or_else(|| "-".into()),
            s.error_summary()
        );
        self.events.push(sent_json(label, s));
    }
}

// ------------------------------------------------------------ JSON output --

pub fn json_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn sent_json(label: &str, s: &Sent) -> String {
    format!(
        "{{\"step\":{},\"signature\":{},\"serialized_bytes\":{},\"accounts\":{},\
         \"writable\":{},\"signers\":{},\"compute_units\":{},\"error\":{},\"logs\":[{}]}}",
        json_str(label),
        json_str(&s.signature),
        s.size,
        s.accounts,
        s.writable,
        s.signers,
        s.compute_units
            .map(|c| c.to_string())
            .unwrap_or_else(|| "null".into()),
        s.error
            .as_deref()
            .map(json_str)
            .unwrap_or_else(|| "null".into()),
        s.logs
            .iter()
            .map(|l| json_str(l))
            .collect::<Vec<_>>()
            .join(",")
    )
}

/// Read a Solana CLI keypair file (a JSON array of 64 bytes).
///
/// Hand-parsed so no serde derive touches the key path. The bytes never leave
/// this function except as a `Keypair`, and are never formatted or logged.
pub fn load_keypair(path: &str) -> Keypair {
    let raw = std::fs::read_to_string(path).unwrap_or_else(|e| fatal(&format!("read {path}: {e}")));
    let bytes: Vec<u8> = raw
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .filter(|s| !s.trim().is_empty())
        .map(|s| {
            s.trim()
                .parse::<u8>()
                .unwrap_or_else(|_| fatal("bad keypair byte"))
        })
        .collect();
    Keypair::try_from(&bytes[..]).unwrap_or_else(|_| fatal("invalid keypair"))
}
