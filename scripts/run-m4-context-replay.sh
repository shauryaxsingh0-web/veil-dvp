#!/usr/bin/env bash
# M4 Phase A — proof-context survival, independent transfer construction, replay.
#
# Sets up exactly the same confidential state the main lifecycle does (mint, two
# configured accounts, a 600.000000 deposit applied), then hands over to
# `tools/m4-context-probe`, which does what `spl-token` cannot: prepare the three
# proof contexts, STOP, let slots pass, then build and submit the final transfer
# itself and try to replay it before and after closing the contexts.
#
# Everything is ephemeral and project-local:
#   ledger  .localnet/m4-ctx-ledger   (gitignored)
#   keys    .keys/m4-ctx/             (gitignored)
#   config  .localnet/m4-ctx-cli.yml  (never touches ~/.config/solana)
#
# Distinct ports and ledger from run-m4-confidential-lifecycle.sh so the two can
# never fight over state. No devnet, no mainnet, no real funds. Only the
# validator this script starts is ever stopped. No secret material is printed.
set -uo pipefail

REL="${VEIL_SOLANA_RELEASE:-4.1.2}"
BIN="$HOME/.local/share/solana/install/releases/${REL}/solana-release/bin"
SOLANA="$BIN/solana"; KEYGEN="$BIN/solana-keygen"
VALIDATOR="$BIN/solana-test-validator"; SPL="$BIN/spl-token"

RPC_PORT="${VEIL_CTX_RPC_PORT:-8973}"; GOSSIP_PORT="${VEIL_CTX_GOSSIP_PORT:-8403}"
FAUCET_PORT="${VEIL_CTX_FAUCET_PORT:-9933}"; DYN_LO=8450; DYN_HI=8480
URL="http://127.0.0.1:${RPC_PORT}"

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT" || exit 1
LEDGER=".localnet/m4-ctx-ledger"; LOGDIR=".localnet/m4-ctx-logs"
KEYDIR=".keys/m4-ctx";            CFG=".localnet/m4-ctx-cli.yml"
ART="artifacts/m4-context-replay.json"

TOKEN_2022="TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb"
TRANSFER_AMOUNT="${VEIL_TRANSFER_AMOUNT:-125250000}"   # 125.250000, 6 dp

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

# ---------------------------------------------------------------- preflight --
for f in "$SOLANA" "$KEYGEN" "$VALIDATOR" "$SPL"; do
  [ -x "$f" ] || die "missing pinned binary: $f"
done
VAL_VER="$("$VALIDATOR" --version 2>&1 | awk '{print $2}')"
SPL_VER="$("$SPL" --version 2>&1 | awk '{print $2}')"
echo "validator $VAL_VER · spl-token $SPL_VER"
[ "$VAL_VER" = "$REL" ] || die "expected validator $REL, got $VAL_VER"
for P in "$RPC_PORT" "$GOSSIP_PORT" "$FAUCET_PORT"; do
  lsof -nP -iTCP:"$P" -sTCP:LISTEN >/dev/null 2>&1 && die "port $P already in use"
done

rm -rf "$LEDGER" "$LOGDIR"; mkdir -p "$LOGDIR" "$KEYDIR" artifacts
chmod 700 "$KEYDIR"

echo "→ building the context probe (own manifest + lockfile)"
cargo build --release --locked --manifest-path tools/m4-context-probe/Cargo.toml \
  >"$LOGDIR/probe-build.log" 2>&1 || { tail -25 "$LOGDIR/probe-build.log"; die "probe build failed"; }
PROBE="tools/m4-context-probe/target/release/m4-context-probe"
[ -x "$PROBE" ] || die "probe binary missing"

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
echo "   up at slot $("$SOLANA" --url "$URL" slot)"

# --------------------------------------------------------------- ephemeral ids --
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

"$SOLANA" --url "$URL" airdrop 100 "$SENDER"    >/dev/null 2>&1 || die "airdrop sender"
"$SOLANA" --url "$URL" airdrop 100 "$RECIPIENT" >/dev/null 2>&1 || die "airdrop recipient"

T() { "$SPL" --config "$CFG" --program-id "$TOKEN_2022" "$@"; }

# --------------------------------------------------------------------- setup --
# Identical to the main lifecycle's steps 1–8. The CLI is used ONLY to reach a
# realistic starting state; every step the probe measures is built by the probe.
echo "→ setup: mint, accounts, configure, mint 1000, deposit 600, apply"
T create-token --decimals 6 --enable-confidential-transfers auto "$KEYDIR/mint.json" \
  >"$LOGDIR/s1.log" 2>&1 || { tail -5 "$LOGDIR/s1.log"; die "create-token"; }
T create-account "$MINT" --owner "$SENDER"    --fee-payer "$KEYDIR/sender.json" >"$LOGDIR/s2.log" 2>&1 || die "sender ata"
T create-account "$MINT" --owner "$RECIPIENT" --fee-payer "$KEYDIR/sender.json" >"$LOGDIR/s3.log" 2>&1 || die "recipient ata"
SENDER_ATA="$(T address --token "$MINT" --owner "$SENDER"    --verbose 2>/dev/null | grep -oE '[1-9A-HJ-NP-Za-km-z]{32,44}' | tail -1)"
RECIP_ATA="$( T address --token "$MINT" --owner "$RECIPIENT" --verbose 2>/dev/null | grep -oE '[1-9A-HJ-NP-Za-km-z]{32,44}' | tail -1)"
echo "   mint=$MINT sender_ata=$SENDER_ATA recipient_ata=$RECIP_ATA"

T configure-confidential-transfer-account --address "$SENDER_ATA" --owner "$KEYDIR/sender.json" \
  >"$LOGDIR/s4.log" 2>&1 || die "configure sender"
T configure-confidential-transfer-account --address "$RECIP_ATA" --owner "$KEYDIR/recipient.json" \
  --fee-payer "$KEYDIR/recipient.json" >"$LOGDIR/s5.log" 2>&1 || die "configure recipient"
T mint "$MINT" 1000 "$SENDER_ATA" >"$LOGDIR/s6.log" 2>&1 || die "mint"
T deposit-confidential-tokens "$MINT" 600 --address "$SENDER_ATA" --owner "$KEYDIR/sender.json" \
  >"$LOGDIR/s7.log" 2>&1 || die "deposit"
T apply-pending-balance --address "$SENDER_ATA" --owner "$KEYDIR/sender.json" \
  >"$LOGDIR/s8.log" 2>&1 || die "apply sender"
echo "   sender public balance: $(T balance --address "$SENDER_ATA" 2>/dev/null)"

# ---------------------------------------------------------------------- probe --
echo
echo "════════ context-survival / replay probe ════════"
"$PROBE" "$URL" "$MINT" \
  "$KEYDIR/sender.json"    "$SENDER_ATA" \
  "$KEYDIR/recipient.json" "$RECIP_ATA" \
  "$TRANSFER_AMOUNT" "$ART" 2>&1 | tee "$LOGDIR/probe.txt"
PROBE_RC=${PIPESTATUS[0]}

grep -q "CONTEXT/REPLAY PROBE: ALL PASS" "$LOGDIR/probe.txt" \
  || die "context/replay probe FAILED (rc=$PROBE_RC)"
[ "$PROBE_RC" -eq 0 ] || die "context/replay probe returned rc=$PROBE_RC"

echo
echo "artifact: $ART"
echo "DONE"
