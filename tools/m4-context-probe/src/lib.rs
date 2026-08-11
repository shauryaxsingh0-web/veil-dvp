//! Shared plumbing for the M4 Phase A probes.
//!
//! Instruction construction and proof generation use the dependency set
//! `spl-token-cli 5.6.1` declares. Transport is a thin JSON-RPC layer (see
//! [`rpc`]) rather than `solana-rpc-client`, which cannot be resolved alongside
//! the `solana-transaction 3.x` family those crates require.
//!
//! ## Secrets
//!
//! Nothing here prints or serialises key material. Output is public addresses,
//! plaintext amounts, sizes, counts and error strings.

pub mod rpc;

use std::str::FromStr;

use rpc::Rpc;
use solana_hash::Hash;
use solana_instruction::Instruction;
use solana_keypair::Keypair;
use solana_message::Message;
use solana_signer::Signer;
use solana_transaction::Transaction;

/// The public seed `spl-token-cli 5.6.1` hardcodes
/// (`src/command.rs:4193,4866,4952,4994`). A constant, not a candidate.
pub const CLI_PUBLIC_SEED: &[u8] = b"";
/// Legacy transactions cap at this many serialised bytes.
pub const PACKET_LIMIT: usize = 1232;

pub fn fatal(msg: &str) -> ! {
    eprintln!("FATAL: {msg}");
    std::process::exit(2)
}

/// Read a Solana CLI keypair file (JSON array of 64 bytes).
///
/// Hand-parsed to avoid a serde dependency on the key path. The bytes never
/// leave this function except as a `Keypair`, and are never formatted or logged.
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

/// Serialised size of a signed transaction, measured the way the runtime does.
pub fn tx_size(tx: &Transaction) -> usize {
    bincode::serialize(tx).map(|v| v.len()).unwrap_or(0)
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

pub struct Probe {
    pub rpc: Rpc,
}

impl Probe {
    /// Account/writable/signer counts, using the runtime's own privilege rule.
    pub fn stats(msg: &Message) -> (usize, usize, usize) {
        let h = msg.header;
        let n = msg.account_keys.len();
        let sig = h.num_required_signatures as usize;
        let writable = (0..n)
            .filter(|&i| {
                (i < sig - h.num_readonly_signed_accounts as usize)
                    || (i >= sig && i < n - h.num_readonly_unsigned_accounts as usize)
            })
            .count();
        (n, writable, sig)
    }

    /// Build, sign and measure without submitting.
    pub fn build(&self, ixs: &[Instruction], payer: &Keypair, signers: &[&Keypair]) -> Transaction {
        let bh = Hash::from_str(&self.rpc.latest_blockhash()).expect("blockhash");
        let msg = Message::new(ixs, Some(&payer.pubkey()));
        let mut tx = Transaction::new_unsigned(msg);
        tx.sign(signers, bh);
        tx
    }

    /// Send and confirm, capturing size, accounts, compute and any error.
    /// Never panics on a failed transaction — recording the failure IS the
    /// result for the replay and CPI steps.
    pub fn send(&self, ixs: &[Instruction], payer: &Keypair, signers: &[&Keypair]) -> Sent {
        let tx = self.build(ixs, payer, signers);
        let (accounts, writable, nsig) = Self::stats(&tx.message);
        let size = tx_size(&tx);

        let r = self.rpc.send_and_confirm(&tx);
        match (&r.signature, &r.error) {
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
        }
    }
}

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
