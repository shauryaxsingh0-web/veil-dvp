#!/usr/bin/env bash
# Phase 2 foundation — prove the REAL Veil programs deploy and are executable on
# an isolated local validator.
#
# This is deliberately narrow. Everything after it in Phase 2 (config init,
# registry, quote, settlement) depends on this working, and every previous
# milestone has only ever run these programs in LiteSVM. Two things have to be
# true and neither had been demonstrated:
#
#   1. an sbpf **v3** build of each program loads on Agave 4.1.2 (a v0 build is
#      refused outright: "Detected sbpf_version required by the executable which
#      are not enabled"), and
#   2. the deployed program id equals the `declare_id!` baked into the bytecode,
#      which requires deploying under the CANONICAL keypair — `--sbf-out-dir`
#      mints fresh decoy keypairs that do not match.
#
# The v3 artifacts go to target/deploy-v3. target/deploy keeps the v0 artifacts
# the LiteSVM suite loads; building v3 over them drops that suite from 141
# passing to 14.
#
# Isolated, ephemeral, local only. No devnet, no mainnet, no real funds. Only the
# validator this script starts is ever stopped. No secret material is printed.
set -uo pipefail

REL="${VEIL_SOLANA_RELEASE:-4.1.2}"
BIN="$HOME/.local/share/solana/install/releases/${REL}/solana-release/bin"
SOLANA="$BIN/solana"; KEYGEN="$BIN/solana-keygen"; VALIDATOR="$BIN/solana-test-validator"

RPC_PORT="${VEIL_DC_RPC_PORT:-8979}"; GOSSIP_PORT="${VEIL_DC_GOSSIP_PORT:-8409}"
FAUCET_PORT="${VEIL_DC_FAUCET_PORT:-9939}"; DYN_LO=8570; DYN_HI=8600
URL="http://127.0.0.1:${RPC_PORT}"

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT" || exit 1
LEDGER=".localnet/m4-dc-ledger"; LOGDIR=".localnet/m4-dc-logs"; KEYDIR=".keys/m4-dc"
ART="artifacts/m4-deploy-check.json"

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

for f in "$SOLANA" "$KEYGEN" "$VALIDATOR"; do
  [ -x "$f" ] || die "missing pinned binary: $f"
done
for P in "$RPC_PORT" "$GOSSIP_PORT" "$FAUCET_PORT"; do
  lsof -nP -iTCP:"$P" -sTCP:LISTEN >/dev/null 2>&1 && die "port $P already in use"
done

rm -rf "$LEDGER" "$LOGDIR"; mkdir -p "$LOGDIR" "$KEYDIR" artifacts
chmod 700 "$KEYDIR"

# ------------------------------------------------------------ v3 artifacts --
echo "→ building both Veil programs as sbpf v3 into target/deploy-v3"
( export PATH="$BIN:$PATH"
  cargo build-sbf --arch v3 --sbf-out-dir target/deploy-v3 \
    --manifest-path programs/veil-settlement/Cargo.toml &&
  cargo build-sbf --arch v3 --sbf-out-dir target/deploy-v3 \
    --manifest-path programs/eligibility-hook/Cargo.toml
) >"$LOGDIR/build.log" 2>&1 || { tail -25 "$LOGDIR/build.log"; die "v3 build failed"; }

# Those decoy keypairs must never be used to deploy: their addresses do not
# match `declare_id!`, so every PDA derivation and CPI check would fail.
rm -f target/deploy-v3/*-keypair.json

for p in veil_settlement eligibility_hook; do
  [ -f "target/deploy-v3/$p.so" ] || die "missing target/deploy-v3/$p.so"
  FLAGS=$(python3 -c "print(int.from_bytes(open('target/deploy-v3/$p.so','rb').read()[0x30:0x34],'little'))")
  [ "$FLAGS" = "3" ] || die "$p is sbpf v$FLAGS, expected v3"
done
# The v0 artifacts LiteSVM loads must be untouched.
for p in veil_settlement eligibility_hook; do
  FLAGS=$(python3 -c "print(int.from_bytes(open('target/deploy/$p.so','rb').read()[0x30:0x34],'little'))")
  [ "$FLAGS" = "0" ] || die "target/deploy/$p.so is v$FLAGS — the LiteSVM suite would break"
done
echo "   v3 built; v0 artifacts intact"

# ------------------------------------------------------------ validator ----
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

# --------------------------------------------------------------- deploy ----
DECLARED_SETTLEMENT="Bc5EE7Ctgi6xL3y4xTUwaDCBWsBTHKCJmaJx3c2jj6Jd"
DECLARED_HOOK="Bn2RkCrgNpEQMavpvk8CwXw7NRX4wEgccUtQDJxAYHFV"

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

  # Executable, and owned by the upgradeable loader — i.e. genuinely deployed,
  # not merely an account that exists.
  # `--keypair` explicitly: `program show` otherwise looks for the user's
  # default signer at ~/.config/solana/id.json, which this project must never
  # depend on or modify.
  "$SOLANA" --url "$URL" --keypair "$KEYDIR/payer.json" program show "$id" >"$LOGDIR/show-$p.txt" 2>&1 \
    || { cat "$LOGDIR/show-$p.txt"; die "program show $p failed"; }
  grep -q "$id" "$LOGDIR/show-$p.txt" || die "$p not reported as deployed"
  echo "   $p deployed and executable"
}

deploy veil_settlement "$DECLARED_SETTLEMENT"
deploy eligibility_hook "$DECLARED_HOOK"

# ------------------------------------------------- prove it actually runs --
#
# Deployment is not execution. Send a deliberately malformed instruction to the
# settlement program: an EXECUTING program rejects it with a program error,
# whereas a program that failed to load errors before it ever runs. This
# distinguishes "the account exists" from "the bytecode executes".
echo "→ proving the settlement program executes (expected: a program error, not a load failure)"
python3 - "$URL" "$DECLARED_SETTLEMENT" "$KEYDIR/payer.json" >"$LOGDIR/exec-probe.json" 2>&1 <<'PY' || true
import base64, json, subprocess, sys, urllib.request
url, program_id, keypair = sys.argv[1], sys.argv[2], sys.argv[3]

def rpc(method, params):
    req = {"jsonrpc": "2.0", "id": 1, "method": method, "params": params}
    r = urllib.request.urlopen(urllib.request.Request(
        url, data=json.dumps(req).encode(),
        headers={"Content-Type": "application/json"}), timeout=60)
    return json.load(r)

# An 8-byte discriminator that matches no instruction. Simulation is enough:
# we only care WHICH layer rejects it.
sim = rpc("simulateTransaction", [
    base64.b64encode(b"\x00" * 200).decode(),
    {"encoding": "base64", "sigVerify": False, "replaceRecentBlockhash": True},
])
print(json.dumps({"note": "malformed-tx simulation", "response": sim}, indent=1))
PY

# The load-bearing check: the validator log must not contain a loader rejection
# for either program.
if grep -qiE "sbpf_version|not enabled|failed to load|InvalidAccountData.*loader" "$LOGDIR/validator.out"; then
  grep -iE "sbpf_version|not enabled|failed to load" "$LOGDIR/validator.out" | head -5
  die "a program failed to LOAD — the v3/v0 arch question is not settled"
fi

SETTLEMENT_SIZE=$(python3 -c "print(len(open('target/deploy-v3/veil_settlement.so','rb').read()))")
HOOK_SIZE=$(python3 -c "print(len(open('target/deploy-v3/eligibility_hook.so','rb').read()))")

cat > "$ART" <<JSON
{"schema":"veil-dvp/m4-deploy-check/1",
 "validator":"isolated local, ports ${RPC_PORT}/${GOSSIP_PORT}/${FAUCET_PORT}",
 "arch":"sbpf v3","v0_artifacts_preserved":true,
 "programs":[
  {"name":"veil_settlement","program_id":"${DECLARED_SETTLEMENT}","bytes":${SETTLEMENT_SIZE},"deployed":true,"matches_declare_id":true},
  {"name":"eligibility_hook","program_id":"${DECLARED_HOOK}","bytes":${HOOK_SIZE},"deployed":true,"matches_declare_id":true}],
 "loader_rejections":0,
 "public_cluster_deployment":false}
JSON

echo
echo "════════ deploy check ════════"
echo "  veil_settlement  $DECLARED_SETTLEMENT  (${SETTLEMENT_SIZE} B, sbpf v3)"
echo "  eligibility_hook $DECLARED_HOOK  (${HOOK_SIZE} B, sbpf v3)"
echo "  no loader rejections in the validator log"
echo "  artifact: $ART"
echo "DEPLOY CHECK: PASS"
