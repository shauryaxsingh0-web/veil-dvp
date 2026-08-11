#!/usr/bin/env bash
# M4 Phase 2 — the REAL integrated confidential settlement.
#
# Every earlier M4 script proved a piece against a stand-in: LiteSVM (which has
# no ZK ElGamal Proof program) or `tools/m4-cpi-spike` (a throwaway passthrough
# standing in for veil-settlement). This one has no stand-ins. It deploys the
# two real Veil programs and drives a whole confidential delivery-versus-payment
# through them:
#
#   initialize_config -> registry + ELAM -> approvals -> mock assets
#   -> create_quote_confidential   (seller escrows the bond, hook runs)
#   -> accept_quote                (the buyer's cash vault is created)
#   -> prepare_confidential_escrow (PDA-signed: realloc, configure, deposit, apply)
#   -> four proof contexts         (buyer generates them, buyer owns them)
#   -> settle_confidential         (public bond leg + confidential cash leg, atomic)
#   -> read back, replay, close
#
# The harness is a workspace binary, so it encodes Veil's instructions from the
# program's own types. Nothing is hand-copied and nothing can drift.
#
# Everything is ephemeral and project-local, on its own ports and ledger. No
# devnet, no mainnet, no real funds. Only the validator this script starts is
# ever stopped. No secret material is printed.
set -uo pipefail

REL="${VEIL_SOLANA_RELEASE:-4.1.2}"
BIN="$HOME/.local/share/solana/install/releases/${REL}/solana-release/bin"
SOLANA="$BIN/solana"; KEYGEN="$BIN/solana-keygen"; VALIDATOR="$BIN/solana-test-validator"

RPC_PORT="${VEIL_IS_RPC_PORT:-8981}"; GOSSIP_PORT="${VEIL_IS_GOSSIP_PORT:-8411}"
FAUCET_PORT="${VEIL_IS_FAUCET_PORT:-9941}"; DYN_LO=8610; DYN_HI=8640
URL="http://127.0.0.1:${RPC_PORT}"

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT" || exit 1
LEDGER=".localnet/m4-is-ledger"; LOGDIR=".localnet/m4-is-logs"; KEYDIR=".keys/m4-is"
ART="artifacts/m4-integrated-settlement.json"

TOKEN_2022="TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb"
DECLARED_SETTLEMENT="Bc5EE7Ctgi6xL3y4xTUwaDCBWsBTHKCJmaJx3c2jj6Jd"
DECLARED_HOOK="Bn2RkCrgNpEQMavpvk8CwXw7NRX4wEgccUtQDJxAYHFV"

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

for f in "$SOLANA" "$KEYGEN" "$VALIDATOR"; do
  [ -x "$f" ] || die "missing pinned binary: $f"
done
for P in "$RPC_PORT" "$GOSSIP_PORT" "$FAUCET_PORT"; do
  lsof -nP -iTCP:"$P" -sTCP:LISTEN >/dev/null 2>&1 && die "port $P already in use"
done

rm -rf "$LEDGER" "$LOGDIR"; mkdir -p "$LOGDIR" "$KEYDIR" artifacts
chmod 700 "$KEYDIR"

# ------------------------------------------------------------ v3 artifacts --
#
# Agave 4.1.2 refuses an sbpf v0 program outright. The v3 build goes to its own
# directory: target/deploy must keep the v0 artifacts the LiteSVM suite loads,
# or `cargo test --workspace` collapses.
echo "→ building both Veil programs as sbpf v3 into target/deploy-v3"
( export PATH="$BIN:$PATH"
  cargo build-sbf --arch v3 --sbf-out-dir target/deploy-v3 \
    --manifest-path programs/veil-settlement/Cargo.toml &&
  cargo build-sbf --arch v3 --sbf-out-dir target/deploy-v3 \
    --manifest-path programs/eligibility-hook/Cargo.toml
) >"$LOGDIR/build.log" 2>&1 || { tail -25 "$LOGDIR/build.log"; die "v3 build failed"; }

# `--sbf-out-dir` mints fresh decoy keypairs whose addresses do not match
# `declare_id!`. Deploying under one would break every PDA derivation.
rm -f target/deploy-v3/*-keypair.json

for p in veil_settlement eligibility_hook; do
  [ -f "target/deploy-v3/$p.so" ] || die "missing target/deploy-v3/$p.so"
  FLAGS=$(python3 -c "print(int.from_bytes(open('target/deploy-v3/$p.so','rb').read()[0x30:0x34],'little'))")
  [ "$FLAGS" = "3" ] || die "$p is sbpf v$FLAGS, expected v3"
  FLAGS0=$(python3 -c "print(int.from_bytes(open('target/deploy/$p.so','rb').read()[0x30:0x34],'little'))")
  [ "$FLAGS0" = "0" ] || die "target/deploy/$p.so is v$FLAGS0 — the LiteSVM suite would break"
done
echo "   v3 built; v0 artifacts intact"

echo "→ building the integrated harness"
cargo build --release -p veil-tests --bin veil-integrated \
  >"$LOGDIR/harness-build.log" 2>&1 \
  || { tail -30 "$LOGDIR/harness-build.log"; die "harness build failed"; }
HARNESS="target/release/veil-integrated"
[ -x "$HARNESS" ] || die "missing $HARNESS"

# -------------------------------------------------------------- validator ---
echo "→ starting isolated validator on $URL"
"$VALIDATOR" --ledger "$LEDGER" --reset --quiet \
  --rpc-port "$RPC_PORT" --gossip-port "$GOSSIP_PORT" --faucet-port "$FAUCET_PORT" \
  --dynamic-port-range "${DYN_LO}-${DYN_HI}" \
  --url "${VEIL_CLONE_URL:-https://api.devnet.solana.com}" \
  --clone-upgradeable-program "$TOKEN_2022" > "$LOGDIR/validator.out" 2>&1 &
VALIDATOR_PID=$!
for _ in $(seq 1 90); do "$SOLANA" --url "$URL" slot >/dev/null 2>&1 && break; sleep 1; done
"$SOLANA" --url "$URL" slot >/dev/null 2>&1 || {
  grep -iE "panic|in use" "$LOGDIR/validator.out" | head -5; die "validator did not start"; }

"$KEYGEN" new --no-bip39-passphrase --silent --force -o "$KEYDIR/payer.json" >/dev/null 2>&1
PAYER="$("$SOLANA" address -k "$KEYDIR/payer.json")"
"$SOLANA" --url "$URL" airdrop 500 "$PAYER" >/dev/null 2>&1 || die "airdrop"

# ----------------------------------------------------------------- deploy ---
deploy() { # deploy <program> <declared-id>
  local p="$1" declared="$2"
  local kp="target/deploy/${p}-keypair.json"
  [ -f "$kp" ] || die "missing canonical keypair $kp"
  local id; id="$("$SOLANA" address -k "$kp")"
  [ "$id" = "$declared" ] || die "canonical keypair $id != declare_id! $declared"
  echo "→ deploying $p as $id"
  "$SOLANA" --url "$URL" --keypair "$KEYDIR/payer.json" program deploy \
    --program-id "$kp" "target/deploy-v3/${p}.so" >"$LOGDIR/deploy-$p.log" 2>&1 \
    || { tail -20 "$LOGDIR/deploy-$p.log"; die "deploy $p failed"; }
}
deploy veil_settlement "$DECLARED_SETTLEMENT"
deploy eligibility_hook "$DECLARED_HOOK"

if grep -qiE "sbpf_version|not enabled|failed to load" "$LOGDIR/validator.out"; then
  grep -iE "sbpf_version|not enabled|failed to load" "$LOGDIR/validator.out" | head -5
  die "a program failed to LOAD"
fi

# ------------------------------------------------------------------- run ----
echo
echo "════════ integrated confidential settlement ════════"
"$HARNESS" "$URL" "$KEYDIR/payer.json" "$ART" 2>&1 | tee "$LOGDIR/harness.txt"
RC=${PIPESTATUS[0]}

grep -q "INTEGRATED CONFIDENTIAL SETTLEMENT: PASS" "$LOGDIR/harness.txt" \
  || die "integrated settlement did NOT pass (rc=$RC)"
[ "$RC" -eq 0 ] || die "harness returned rc=$RC"

echo
echo "artifact: $ART"
echo "DONE"
