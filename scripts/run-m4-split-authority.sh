#!/usr/bin/env bash
# M4 Phase B — formal proof of the split-authority privacy model.
#
# Proves, by execution, that these three roles can be held by three different
# parties, which is what the whole privacy design depends on:
#
#   token authority over the cash vault  ->  a PDA, signed by the program
#   confidential keys for the cash vault ->  the BUYER
#   confidential keys for the destination->  the SELLER
#
# and that the program can therefore MOVE the cash without being able to READ
# it, while the key holder cannot move it alone.
#
# `tools/m4-cpi-spike` stands in for veil-settlement: the model is proven before
# the real program commits to it.
#
# Everything is ephemeral and project-local, on its own ports and ledger. No
# devnet, no mainnet, no real funds. Only the validator this script starts is
# ever stopped. No secret material is printed.
set -uo pipefail

REL="${VEIL_SOLANA_RELEASE:-4.1.2}"
BIN="$HOME/.local/share/solana/install/releases/${REL}/solana-release/bin"
SOLANA="$BIN/solana"; KEYGEN="$BIN/solana-keygen"
VALIDATOR="$BIN/solana-test-validator"; SPL="$BIN/spl-token"

RPC_PORT="${VEIL_SA_RPC_PORT:-8977}"; GOSSIP_PORT="${VEIL_SA_GOSSIP_PORT:-8407}"
FAUCET_PORT="${VEIL_SA_FAUCET_PORT:-9937}"; DYN_LO=8530; DYN_HI=8560
URL="http://127.0.0.1:${RPC_PORT}"

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT" || exit 1
LEDGER=".localnet/m4-sa-ledger"; LOGDIR=".localnet/m4-sa-logs"
KEYDIR=".keys/m4-sa";            CFG=".localnet/m4-sa-cli.yml"
ART="artifacts/m4-split-authority.json"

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

# The spike program is built for sbpf v3 into its OWN target dir. It never
# touches target/deploy, which must keep the v0 artifacts the LiteSVM suite
# loads — building v3 over them drops that suite from 120 passing to 14.
echo "→ building the passthrough program (SBF, arch v3)"
( export PATH="$BIN:$PATH"
  cd tools/m4-cpi-spike && cargo build-sbf --arch v3 ) >"$LOGDIR/spike-build.log" 2>&1 \
  || { tail -25 "$LOGDIR/spike-build.log"; die "spike build failed"; }
SPIKE_SO="tools/m4-cpi-spike/target/deploy/m4_cpi_spike.so"
SPIKE_KP="tools/m4-cpi-spike/target/deploy/m4_cpi_spike-keypair.json"

echo "→ building the split-authority probe"
cargo build --release --locked --manifest-path tools/m4-context-probe/Cargo.toml \
  --bin m4-split-authority >"$LOGDIR/probe-build.log" 2>&1 \
  || { tail -25 "$LOGDIR/probe-build.log"; die "probe build failed"; }
PROBE="tools/m4-context-probe/target/release/m4-split-authority"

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
BUYER="$(mk buyer)"; SELLER="$(mk seller)"
"$KEYGEN" new --no-bip39-passphrase --silent --force -o "$KEYDIR/mint.json" >/dev/null 2>&1
MINT="$("$SOLANA" address -k "$KEYDIR/mint.json")"

cat > "$CFG" <<YAML
json_rpc_url: "$URL"
websocket_url: ""
keypair_path: $KEYDIR/buyer.json
commitment: confirmed
YAML

"$SOLANA" --url "$URL" airdrop 500 "$BUYER"  >/dev/null 2>&1 || die "airdrop buyer"
"$SOLANA" --url "$URL" airdrop 100 "$SELLER" >/dev/null 2>&1 || die "airdrop seller"

echo "→ deploying the passthrough program under its canonical keypair"
"$SOLANA" --url "$URL" --keypair "$KEYDIR/buyer.json" program deploy \
  --program-id "$SPIKE_KP" "$SPIKE_SO" >"$LOGDIR/deploy.log" 2>&1 \
  || { tail -20 "$LOGDIR/deploy.log"; die "deploy failed"; }
SPIKE_ID="$("$SOLANA" address -k "$SPIKE_KP")"

T() { "$SPL" --config "$CFG" --program-id "$TOKEN_2022" "$@"; }

echo "→ setup: confidential mint, seller account, PDA-owned cash vault"
T create-token --decimals 6 --enable-confidential-transfers auto "$KEYDIR/mint.json" \
  >"$LOGDIR/s1.log" 2>&1 || { tail -5 "$LOGDIR/s1.log"; die "create-token"; }

VAULT_PDA="$("$SOLANA" --url "$URL" find-program-derived-address "$SPIKE_ID" \
  string:veil-vault pubkey:"$MINT" 2>/dev/null | awk '{print $1}')"
[ -n "$VAULT_PDA" ] || die "could not derive the vault PDA"

T create-account "$MINT" --owner "$VAULT_PDA" --fee-payer "$KEYDIR/buyer.json" \
  >"$LOGDIR/s2.log" 2>&1 || die "vault ata"
VAULT_ATA="$(T address --token "$MINT" --owner "$VAULT_PDA" --verbose 2>/dev/null | grep -oE '[1-9A-HJ-NP-Za-km-z]{32,44}' | tail -1)"

T create-account "$MINT" --owner "$SELLER" --fee-payer "$KEYDIR/buyer.json" \
  >"$LOGDIR/s3.log" 2>&1 || die "seller ata"
SELLER_ATA="$(T address --token "$MINT" --owner "$SELLER" --verbose 2>/dev/null | grep -oE '[1-9A-HJ-NP-Za-km-z]{32,44}' | tail -1)"

# The SELLER configures their own destination account, so the destination
# confidential keys are the seller's and nobody else's.
T configure-confidential-transfer-account --address "$SELLER_ATA" --owner "$KEYDIR/seller.json" \
  --fee-payer "$KEYDIR/seller.json" >"$LOGDIR/s4.log" 2>&1 || die "configure seller"

# Public tokens into the vault, so it has something to make confidential.
T mint "$MINT" 1000 "$VAULT_ATA" >"$LOGDIR/s5.log" 2>&1 || die "mint to vault"

echo "   spike=$SPIKE_ID vault_pda=$VAULT_PDA"
echo "   vault_ata=$VAULT_ATA seller_ata=$SELLER_ATA"

echo
echo "════════ split-authority proof ════════"
"$PROBE" "$URL" "$SPIKE_ID" "$MINT" \
  "$KEYDIR/buyer.json" "$KEYDIR/seller.json" \
  "$VAULT_ATA" "$SELLER_ATA" "$ART" 2>&1 | tee "$LOGDIR/probe.txt"
RC=${PIPESTATUS[0]}

grep -q "SPLIT AUTHORITY MODEL: PROVEN" "$LOGDIR/probe.txt" \
  || die "split-authority model NOT proven (rc=$RC)"
[ "$RC" -eq 0 ] || die "probe returned rc=$RC"

echo
echo "artifact: $ART"
echo "DONE"
