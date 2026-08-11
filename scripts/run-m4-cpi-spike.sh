#!/usr/bin/env bash
# M4 Phase A — minimal CPI feasibility spike.
#
# Deploys a throwaway passthrough program (`tools/m4-cpi-spike`) to an isolated
# local validator and asks two questions:
#
#   A. Does Token-2022 accept the final confidential transfer when it arrives by
#      CPI rather than as a top-level instruction?
#   B. Can the source authority be a PDA the calling program signs for — i.e. is
#      a confidential cash leg compatible with INV-14 (escrow vault, no
#      open-ended delegate)?
#
# `veil-settlement` is NOT touched, NOT rebuilt and NOT deployed here. The spike
# is a separate program that exists only to answer the question.
#
# Everything is ephemeral and project-local. No devnet, no mainnet, no real
# funds. Only the validator this script starts is ever stopped.
set -uo pipefail

REL="${VEIL_SOLANA_RELEASE:-4.1.2}"
BIN="$HOME/.local/share/solana/install/releases/${REL}/solana-release/bin"
SOLANA="$BIN/solana"; KEYGEN="$BIN/solana-keygen"
VALIDATOR="$BIN/solana-test-validator"; SPL="$BIN/spl-token"

RPC_PORT="${VEIL_CPI_RPC_PORT:-8975}"; GOSSIP_PORT="${VEIL_CPI_GOSSIP_PORT:-8405}"
FAUCET_PORT="${VEIL_CPI_FAUCET_PORT:-9935}"; DYN_LO=8490; DYN_HI=8520
URL="http://127.0.0.1:${RPC_PORT}"

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT" || exit 1
LEDGER=".localnet/m4-cpi-ledger"; LOGDIR=".localnet/m4-cpi-logs"
KEYDIR=".keys/m4-cpi";            CFG=".localnet/m4-cpi-cli.yml"
ART="artifacts/m4-cpi-spike.json"

TOKEN_2022="TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb"

VALIDATOR_PID=""
cleanup() {
  if [ -n "$VALIDATOR_PID" ] && kill -0 "$VALIDATOR_PID" 2>/dev/null; then
    echo "→ stopping validator pid $VALIDATOR_PID (started by this script only)"
    kill "$VALIDATOR_PID" 2>/dev/null
    for _ in $(seq 1 20); do kill -0 "$VALIDATOR_PID" 2>/dev/null || break; sleep 0.5; done
    kill -9 "$VALIDATOR_PID" 2>/dev/null
  fi
}
trap cleanup EXIT INT TERM
die() { echo "FATAL: $*" >&2; exit 1; }

for f in "$SOLANA" "$KEYGEN" "$VALIDATOR" "$SPL"; do
  [ -x "$f" ] || die "missing pinned binary: $f"
done
for P in "$RPC_PORT" "$GOSSIP_PORT" "$FAUCET_PORT"; do
  lsof -nP -iTCP:"$P" -sTCP:LISTEN >/dev/null 2>&1 && die "port $P already in use"
done

rm -rf "$LEDGER" "$LOGDIR"; mkdir -p "$LOGDIR" "$KEYDIR" artifacts
chmod 700 "$KEYDIR"

# ---------------------------------------------------------------- build both --
# Built with the 4.1.2 toolchain and `--arch v3`, NOT the 3.1.10 one Anchor
# pins. Two reasons, both discovered by trying:
#   * Agave 4.1.2 refuses to load an sbpf **v0** executable —
#     "Detected sbpf_version required by the executable which are not enabled".
#     v0 is what `cargo build-sbf` still defaults to.
#   * The 3.1.10 platform-tools (v1.52) have no `sbpfv3-solana-solana` target,
#     so they cannot produce a v3 executable at all.
# This affects only this throwaway spike. `anchor build` and the two Veil
# programs stay on the 3.1.10 toolchain, untouched. See docs/LIMITATIONS.md —
# the same constraint will apply when the Veil programs are first deployed to a
# 4.x cluster.
echo "→ building the CPI spike program (SBF, arch v3)"
( export PATH="$BIN:$PATH"
  cd tools/m4-cpi-spike && cargo build-sbf --arch v3 ) >"$LOGDIR/spike-build.log" 2>&1 \
  || { tail -25 "$LOGDIR/spike-build.log"; die "spike build failed"; }
SPIKE_SO="tools/m4-cpi-spike/target/deploy/m4_cpi_spike.so"
SPIKE_KP="tools/m4-cpi-spike/target/deploy/m4_cpi_spike-keypair.json"
[ -f "$SPIKE_SO" ] || die "missing $SPIKE_SO"
SPIKE_ID="$("$SOLANA" address -k "$SPIKE_KP")"

echo "→ building the CPI probe"
cargo build --release --locked --manifest-path tools/m4-context-probe/Cargo.toml \
  --bin m4-cpi-probe >"$LOGDIR/probe-build.log" 2>&1 \
  || { tail -25 "$LOGDIR/probe-build.log"; die "probe build failed"; }
PROBE="tools/m4-context-probe/target/release/m4-cpi-probe"

# ------------------------------------------------------------ start validator --
echo "→ starting validator on $URL"
"$VALIDATOR" --ledger "$LEDGER" --reset --quiet \
  --rpc-port "$RPC_PORT" --gossip-port "$GOSSIP_PORT" --faucet-port "$FAUCET_PORT" \
  --dynamic-port-range "${DYN_LO}-${DYN_HI}" \
  --url "${VEIL_CLONE_URL:-https://api.devnet.solana.com}" \
  --clone-upgradeable-program "$TOKEN_2022" > "$LOGDIR/validator.out" 2>&1 &
VALIDATOR_PID=$!
for _ in $(seq 1 90); do "$SOLANA" --url "$URL" slot >/dev/null 2>&1 && break; sleep 1; done
"$SOLANA" --url "$URL" slot >/dev/null 2>&1 || {
  grep -iE "panic|in use" "$LOGDIR/validator.out" | head -5; die "validator did not start"; }

mk() { "$KEYGEN" new --no-bip39-passphrase --silent --force -o "$KEYDIR/$1.json" >/dev/null 2>&1
       "$SOLANA" address -k "$KEYDIR/$1.json"; }
SENDER="$(mk sender)"; RECIPIENT="$(mk recipient)"
"$KEYGEN" new --no-bip39-passphrase --silent --force -o "$KEYDIR/mint.json" >/dev/null 2>&1
MINT="$("$SOLANA" address -k "$KEYDIR/mint.json")"

cat > "$CFG" <<YAML
json_rpc_url: "$URL"
websocket_url: ""
keypair_path: $KEYDIR/sender.json
commitment: confirmed
YAML

"$SOLANA" --url "$URL" airdrop 500 "$SENDER"    >/dev/null 2>&1 || die "airdrop sender"
"$SOLANA" --url "$URL" airdrop 100 "$RECIPIENT" >/dev/null 2>&1 || die "airdrop recipient"

echo "→ deploying the spike program"
"$SOLANA" --url "$URL" --keypair "$KEYDIR/sender.json" program deploy \
  --program-id "$SPIKE_KP" "$SPIKE_SO" >"$LOGDIR/deploy.log" 2>&1 \
  || { tail -20 "$LOGDIR/deploy.log"; die "deploy failed"; }
echo "   spike program: $SPIKE_ID"

T() { "$SPL" --config "$CFG" --program-id "$TOKEN_2022" "$@"; }

# --------------------------------------------------------------------- setup --
echo "→ setup: mint, sender/recipient/vault accounts, deposit, apply"
T create-token --decimals 6 --enable-confidential-transfers auto "$KEYDIR/mint.json" \
  >"$LOGDIR/s1.log" 2>&1 || { tail -5 "$LOGDIR/s1.log"; die "create-token"; }
T create-account "$MINT" --owner "$SENDER"    --fee-payer "$KEYDIR/sender.json" >"$LOGDIR/s2.log" 2>&1 || die "sender ata"
T create-account "$MINT" --owner "$RECIPIENT" --fee-payer "$KEYDIR/sender.json" >"$LOGDIR/s3.log" 2>&1 || die "recipient ata"
SENDER_ATA="$(T address --token "$MINT" --owner "$SENDER"    --verbose 2>/dev/null | grep -oE '[1-9A-HJ-NP-Za-km-z]{32,44}' | tail -1)"
RECIP_ATA="$( T address --token "$MINT" --owner "$RECIPIENT" --verbose 2>/dev/null | grep -oE '[1-9A-HJ-NP-Za-km-z]{32,44}' | tail -1)"

# The vault PDA, seeds ["veil-vault", mint] — the same derivation the spike
# program does on chain. Derived by the CLI here and independently by the probe
# (solana-address + curve25519); if the two ever disagreed, the ATA below would
# belong to a different owner and every PDA-authority step would fail loudly.
VAULT_PDA="$("$SOLANA" --url "$URL" find-program-derived-address "$SPIKE_ID" \
  string:veil-vault pubkey:"$MINT" 2>/dev/null | awk '{print $1}')"
[ -n "$VAULT_PDA" ] || die "could not derive the vault PDA"
echo "   vault PDA: $VAULT_PDA"

T create-account "$MINT" --owner "$VAULT_PDA" --fee-payer "$KEYDIR/sender.json" \
  >"$LOGDIR/s4.log" 2>&1 || die "vault ata"
VAULT_ATA="$(T address --token "$MINT" --owner "$VAULT_PDA" --verbose 2>/dev/null | grep -oE '[1-9A-HJ-NP-Za-km-z]{32,44}' | tail -1)"

T configure-confidential-transfer-account --address "$SENDER_ATA" --owner "$KEYDIR/sender.json" \
  >"$LOGDIR/s5.log" 2>&1 || die "configure sender"
T configure-confidential-transfer-account --address "$RECIP_ATA" --owner "$KEYDIR/recipient.json" \
  --fee-payer "$KEYDIR/recipient.json" >"$LOGDIR/s6.log" 2>&1 || die "configure recipient"

T mint "$MINT" 1000 "$SENDER_ATA" >"$LOGDIR/s7.log" 2>&1 || die "mint to sender"
T mint "$MINT" 1000 "$VAULT_ATA"  >"$LOGDIR/s8.log" 2>&1 || die "mint to vault"
T deposit-confidential-tokens "$MINT" 600 --address "$SENDER_ATA" --owner "$KEYDIR/sender.json" \
  >"$LOGDIR/s9.log" 2>&1 || die "deposit"
T apply-pending-balance --address "$SENDER_ATA" --owner "$KEYDIR/sender.json" \
  >"$LOGDIR/s10.log" 2>&1 || die "apply"

echo "   sender_ata=$SENDER_ATA recipient_ata=$RECIP_ATA vault_ata=$VAULT_ATA"

# ---------------------------------------------------------------------- probe --
echo
echo "════════ CPI feasibility spike ════════"
"$PROBE" "$URL" "$SPIKE_ID" "$MINT" \
  "$KEYDIR/sender.json"    "$SENDER_ATA" \
  "$KEYDIR/recipient.json" "$RECIP_ATA" \
  "$VAULT_ATA" "$ART" 2>&1 | tee "$LOGDIR/probe.txt"
PROBE_RC=${PIPESTATUS[0]}

grep -q "CPI SPIKE:" "$LOGDIR/probe.txt" || die "probe produced no verdict"
[ "$PROBE_RC" -eq 0 ] || die "CPI spike phase A FAILED (rc=$PROBE_RC)"

echo
echo "artifact: $ART"
echo "DONE"
