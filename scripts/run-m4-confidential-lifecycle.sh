#!/usr/bin/env bash
# M4 Phase A — full confidential-transfer lifecycle on an isolated local validator.
#
# Everything is ephemeral and project-local:
#   ledger  .localnet/m4-ledger        (gitignored)
#   keys    .keys/m4-local/            (gitignored)
#   config  .localnet/m4-cli.yml       (never touches ~/.config/solana)
#
# Binaries are addressed by ABSOLUTE PATH from the pinned 4.1.2 release. Ambient
# PATH is deliberately not consulted, because `active_release` points at 3.1.10
# on this machine and that ships spl-token-cli 5.5.0.
#
# No devnet, no mainnet, no real funds. Only the validator this script starts is
# ever stopped. No secret material is printed.
set -uo pipefail

REL="${VEIL_SOLANA_RELEASE:-4.1.2}"
BIN="$HOME/.local/share/solana/install/releases/${REL}/solana-release/bin"
SOLANA="$BIN/solana"; KEYGEN="$BIN/solana-keygen"
VALIDATOR="$BIN/solana-test-validator"; SPL="$BIN/spl-token"

RPC_PORT="${VEIL_RPC_PORT:-8971}"; GOSSIP_PORT="${VEIL_GOSSIP_PORT:-8401}"
FAUCET_PORT="${VEIL_FAUCET_PORT:-9931}"; DYN_LO=8410; DYN_HI=8440
URL="http://127.0.0.1:${RPC_PORT}"

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT" || exit 1
LEDGER=".localnet/m4-ledger"; LOGDIR=".localnet/m4-logs"
KEYDIR=".keys/m4-local";           CFG=".localnet/m4-cli.yml"
# `VEIL_RUN_LABEL` names the committed artifacts so two clean runs can be kept
# side by side without one clobbering the other.
LABEL="${VEIL_RUN_LABEL:-local-lifecycle}"
ART="artifacts/m4-${LABEL}.json"
CONF_ART="artifacts/m4-${LABEL}-confidential.json"

TOKEN_2022="TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb"
ZK_PROGRAM="ZkE1Gama1Proof11111111111111111111111111111"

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
echo "validator $VAL_VER · spl-token $SPL_VER · $BIN"
[ "$VAL_VER" = "$REL" ] || die "expected validator $REL, got $VAL_VER"

for P in "$RPC_PORT" "$GOSSIP_PORT" "$FAUCET_PORT"; do
  if lsof -nP -iTCP:"$P" -sTCP:LISTEN >/dev/null 2>&1; then die "port $P already in use"; fi
done

rm -rf "$LEDGER" "$LOGDIR"; mkdir -p "$LOGDIR" "$KEYDIR" "$(dirname "$ART")"
chmod 700 "$KEYDIR"

# ------------------------------------------------------------ start validator --
echo "→ starting validator on $URL"
# Clone devnet's ACTUAL Token-2022 rather than trusting whatever the validator
# bundles. The bundled build rejected `ConfidentialTransferInstruction::Deposit`
# with InvalidInstructionData against spl-token-cli 5.6.1 — an older on-chain
# program than the client speaks. Cloning also makes this local evidence
# directly relevant to devnet, since it is byte-identical to what devnet runs.
# Read-only fetch from devnet at genesis; no transaction is sent there.
"$VALIDATOR" --ledger "$LEDGER" --reset --quiet \
  --rpc-port "$RPC_PORT" --gossip-port "$GOSSIP_PORT" --faucet-port "$FAUCET_PORT" \
  --dynamic-port-range "${DYN_LO}-${DYN_HI}" \
  --url "${VEIL_CLONE_URL:-https://api.devnet.solana.com}" \
  --clone-upgradeable-program "$TOKEN_2022" > "$LOGDIR/validator.out" 2>&1 &
VALIDATOR_PID=$!
for i in $(seq 1 90); do "$SOLANA" --url "$URL" slot >/dev/null 2>&1 && break; sleep 1; done
"$SOLANA" --url "$URL" slot >/dev/null 2>&1 || {
  grep -iE "panic|in use" "$LOGDIR/validator.out" | head -5; die "validator did not start"; }
echo "   up: $("$SOLANA" --url "$URL" cluster-version 2>&1) at slot $("$SOLANA" --url "$URL" slot)"

# --------------------------------------------- confirm programs are invocable --
"$SOLANA" --url "$URL" account "$TOKEN_2022" >/dev/null 2>&1 || die "Token-2022 absent"
python3 scripts/zk-capability-probe.py "$URL" \
  "$("$SOLANA" --url "$URL" address 2>/dev/null || echo 11111111111111111111111111111111)" \
  >/dev/null 2>&1 || true   # payer checked properly below

# --------------------------------------------------------------- ephemeral ids --
mk() { "$KEYGEN" new --no-bip39-passphrase --silent --force -o "$KEYDIR/$1.json" >/dev/null 2>&1
       "$SOLANA" address -k "$KEYDIR/$1.json"; }
SENDER="$(mk sender)"; RECIPIENT="$(mk recipient)"; MINT_KP="$KEYDIR/mint.json"
"$KEYGEN" new --no-bip39-passphrase --silent --force -o "$MINT_KP" >/dev/null 2>&1
MINT="$("$SOLANA" address -k "$MINT_KP")"
echo "   sender=$SENDER recipient=$RECIPIENT mint=$MINT"

cat > "$CFG" <<YAML
json_rpc_url: "$URL"
websocket_url: ""
keypair_path: $KEYDIR/sender.json
commitment: confirmed
YAML

"$SOLANA" --url "$URL" airdrop 100 "$SENDER"    >/dev/null 2>&1 || die "airdrop sender"
"$SOLANA" --url "$URL" airdrop 100 "$RECIPIENT" >/dev/null 2>&1 || die "airdrop recipient"

# Wait for the slot to advance strictly past the airdrops before any logical
# step opens its capture window. Without this the first step's window can
# swallow a faucet transfer: a previous run pair reported 20 transactions and 19
# for the same lifecycle, the extra one being a System-only airdrop to `sender`.
# `sender` is in the collector's "interesting" set, so no account filter can
# distinguish it after the fact — the fix has to be the window boundary.
AIRDROP_SLOT="$("$SOLANA" --url "$URL" slot 2>/dev/null || echo 0)"
for _ in $(seq 1 60); do
  NOW="$("$SOLANA" --url "$URL" slot 2>/dev/null || echo 0)"
  [ "$NOW" -gt "$AIRDROP_SLOT" ] && break
  sleep 0.5
done

# now the ZK probe with a genuinely funded, visible payer
python3 scripts/zk-capability-probe.py "$URL" "$SENDER" | tee "$LOGDIR/zk-probe.txt"
grep -q "REGISTERED and invocable" "$LOGDIR/zk-probe.txt" || die "ZK ElGamal not invocable"

# ------------------------------------------------------------------- helpers --
STEP_IDX=0
# Record the slot window around each logical CLI command.
#
# The CLI prints only the LAST signature it sent. A single logical command may
# submit several transactions (proof verification, then the transfer itself), so
# stdout is not a sound source. The slot window lets the collector enumerate
# every block in range and recover all of them.
run() { # run <stage> <description> <cmd...>
  local stage="$1" desc="$2"; shift 2
  STEP_IDX=$((STEP_IDX+1))
  local out="$LOGDIR/step-$(printf %02d $STEP_IDX).log"
  local slot_before slot_after
  slot_before="$("$SOLANA" --url "$URL" slot 2>/dev/null || echo 0)"
  echo "→ [$stage] $desc"
  if "$@" > "$out" 2>&1; then
    sleep 2   # let the last transaction reach `confirmed` before closing the window
    slot_after="$("$SOLANA" --url "$URL" slot 2>/dev/null || echo 0)"
    local sig; sig="$(grep -oE 'Signature: [1-9A-HJ-NP-Za-km-z]{60,}' "$out" | tail -1 | awk '{print $2}')"
    printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
      "$STEP_IDX" "$stage" "$desc" "${sig:-none}" "ok" "$slot_before" "$slot_after" >> "$LOGDIR/steps.tsv"
    echo "   slots ${slot_before}..${slot_after}  printed-sig ${sig:0:20}…"
    return 0
  else
    slot_after="$("$SOLANA" --url "$URL" slot 2>/dev/null || echo 0)"
    printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
      "$STEP_IDX" "$stage" "$desc" "none" "FAILED" "$slot_before" "$slot_after" >> "$LOGDIR/steps.tsv"
    echo "   FAILED — see $out"; tail -15 "$out"; return 1
  fi
}
T() { "$SPL" --config "$CFG" --program-id "$TOKEN_2022" "$@"; }

# Snapshot an account's raw data so the verifier can decrypt offline.
dump_account() { # dump_account <pubkey> <outfile>
  "$SOLANA" --url "$URL" account "$1" --output json 2>/dev/null \
    | python3 -c "
import base64,json,sys
d=json.load(sys.stdin)
open(sys.argv[1],'wb').write(base64.b64decode(d['account']['data'][0]))
" "$2"
}

: > "$LOGDIR/steps.tsv"

# ------------------------------------------------------------------ lifecycle --
run setup "create mock VUSD mint (6dp, confidential auto-approve)" \
  T create-token --decimals 6 --enable-confidential-transfers auto "$MINT_KP" || die "create-token"

run setup "create sender token account" \
  T create-account "$MINT" --owner "$SENDER" --fee-payer "$KEYDIR/sender.json" || die "sender ata"
SENDER_ATA="$(T address --token "$MINT" --owner "$SENDER" --verbose 2>/dev/null | grep -oE '[1-9A-HJ-NP-Za-km-z]{32,44}' | tail -1)"

run setup "create recipient token account" \
  T create-account "$MINT" --owner "$RECIPIENT" --fee-payer "$KEYDIR/sender.json" || die "recipient ata"
RECIP_ATA="$(T address --token "$MINT" --owner "$RECIPIENT" --verbose 2>/dev/null | grep -oE '[1-9A-HJ-NP-Za-km-z]{32,44}' | tail -1)"
echo "   sender_ata=$SENDER_ATA recipient_ata=$RECIP_ATA"

run setup "configure sender confidential account" \
  T configure-confidential-transfer-account --address "$SENDER_ATA" --owner "$KEYDIR/sender.json" || die "configure sender"

run setup "configure recipient confidential account" \
  T configure-confidential-transfer-account --address "$RECIP_ATA" --owner "$KEYDIR/recipient.json" \
    --fee-payer "$KEYDIR/recipient.json" || die "configure recipient"

run setup "mint 1000.000000 public VUSD to sender" \
  T mint "$MINT" 1000 "$SENDER_ATA" || die "mint"

run deposit "deposit 600.000000 into sender confidential pending" \
  T deposit-confidential-tokens "$MINT" 600 --address "$SENDER_ATA" --owner "$KEYDIR/sender.json" || die "deposit"

run apply "apply sender pending balance" \
  T apply-pending-balance --address "$SENDER_ATA" --owner "$KEYDIR/sender.json" || die "apply sender"

echo "→ mid-flight balances"; T balance --address "$SENDER_ATA" | tee "$LOGDIR/sender-mid.txt"
dump_account "$SENDER_ATA" "$LOGDIR/sender-after-deposit.bin"

run transfer "CONFIDENTIAL transfer 125.250000 to recipient" \
  T transfer "$MINT" 125.25 "$RECIP_ATA" --confidential \
    --from "$SENDER_ATA" --owner "$KEYDIR/sender.json" || die "confidential transfer"

run apply "apply recipient pending balance" \
  T apply-pending-balance --address "$RECIP_ATA" --owner "$KEYDIR/recipient.json" \
    --fee-payer "$KEYDIR/recipient.json" || die "apply recipient"

# ------------------------------------------------------------------ evidence --
echo "→ capturing final state"
T display "$SENDER_ATA" > "$LOGDIR/sender-final.txt" 2>&1
T display "$RECIP_ATA"  > "$LOGDIR/recipient-final.txt" 2>&1
T display "$MINT"       > "$LOGDIR/mint-final.txt" 2>&1
T supply "$MINT"        > "$LOGDIR/supply.txt" 2>&1
T balance --address "$SENDER_ATA" > "$LOGDIR/sender-balance.txt" 2>&1
T balance --address "$RECIP_ATA"  > "$LOGDIR/recipient-balance.txt" 2>&1

dump_account "$SENDER_ATA" "$LOGDIR/sender-final.bin"
dump_account "$RECIP_ATA"  "$LOGDIR/recipient-final.bin"
dump_account "$MINT"       "$LOGDIR/mint-final.bin"

# ------------------------------------------- independent confidential proof --
#
# Every confidential amount below is DECRYPTED, not inferred from the public
# side. The verifier lives outside the workspace because it must pin the exact
# dependency family `spl-token-cli 5.6.1` uses — see tools/m4-balance-verifier.
# It is built with its OWN lockfile (`--locked`) for the same reason.
#
# Expected amounts, in base units (6 dp):
#   sender after deposit   600.000000 confidential ·  400.000000 public
#   sender final           474.750000 confidential ·  400.000000 public
#   recipient final        125.250000 confidential ·    0.000000 public
#   total supply          1000.000000
echo "→ building the confidential-balance verifier (own manifest + lockfile)"
cargo build --release --locked --manifest-path tools/m4-balance-verifier/Cargo.toml \
  >"$LOGDIR/verifier-build.log" 2>&1 || {
    tail -20 "$LOGDIR/verifier-build.log"; die "verifier build failed"; }
VERIFY_BIN="tools/m4-balance-verifier/target/release/m4-balance-verifier"
[ -x "$VERIFY_BIN" ] || die "verifier binary missing at $VERIFY_BIN"

MANIFEST="$LOGDIR/verify-manifest.tsv"
{
  printf 'MINT\t%s\t%s\n' "$LOGDIR/mint-final.bin" 1000000000
  printf 'ACCOUNT\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    sender-after-deposit "$KEYDIR/sender.json"    "$SENDER_ATA" "$LOGDIR/sender-after-deposit.bin" 600000000 400000000
  printf 'ACCOUNT\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    recipient-final      "$KEYDIR/recipient.json" "$RECIP_ATA"  "$LOGDIR/recipient-final.bin"      125250000 0
  printf 'ACCOUNT\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    sender-final         "$KEYDIR/sender.json"    "$SENDER_ATA" "$LOGDIR/sender-final.bin"         474750000 400000000
} > "$MANIFEST"

echo "→ decrypting and reconciling every confidential balance"
"$VERIFY_BIN" "$MANIFEST" --json "$LOGDIR/confidential-verify.json" \
  | tee "$LOGDIR/confidential-verify.txt"
VERIFY_RC=${PIPESTATUS[0]}
[ "$VERIFY_RC" -eq 0 ] || die "confidential balance verification FAILED (rc=$VERIFY_RC)"
grep -q "ALL PASS" "$LOGDIR/confidential-verify.txt" || die "confidential balance verification FAILED"
grep -q "FAIL" "$LOGDIR/confidential-verify.txt" && die "a confidential check reported FAIL"

# Cross-check the decrypted amounts against the public ledger. The confidential
# legs must sum to the deposit, and the public legs must account for the rest.
python3 - "$LOGDIR/confidential-verify.json" <<'PY' || die "reconciliation FAILED"
import json, sys
d = json.load(open(sys.argv[1]))
acc = {a["label"]: a for a in d["accounts"]}
dep  = acc["sender-after-deposit"]["confidential_available_aes"]
snd  = acc["sender-final"]["confidential_available_aes"]
rcp  = acc["recipient-final"]["confidential_available_aes"]
pub  = acc["sender-final"]["public_balance"] + acc["recipient-final"]["public_balance"]
assert d["total_supply"] == 1_000_000_000, d["total_supply"]
assert dep == 600_000_000, dep
assert snd + rcp == dep, (snd, rcp, dep)          # confidential side is conserved
assert rcp == 125_250_000, rcp                    # the transferred amount
assert pub + dep == d["total_supply"], (pub, dep) # public + confidential == supply
for a in d["accounts"]:
    assert a["confidential_available_aes"] == a["confidential_available_elgamal"]
    assert a["elgamal_pubkey_matches_stored"] and not a["legacy_kdf_would_match"]
    assert a["pending_lo_zero"] and a["pending_hi_zero"] and a["pending_counters_match"]
print("RECONCILIATION OK: 600.000000 = 474.750000 + 125.250000; supply 1000.000000")
PY

# Sanitized public results only: labels, public addresses, plaintext amounts and
# booleans. No key material of any kind reaches artifacts/.
cp "$LOGDIR/confidential-verify.json" "$CONF_ART"

python3 scripts/m4_collect.py "$URL" "$LOGDIR" "$ART" \
  "$MINT" "$SENDER_ATA" "$RECIP_ATA" "$VAL_VER" "$SPL_VER" "$SENDER" "$RECIPIENT" || die "measurement collection"

# ---------------------------------------------- classification is a HARD gate --
#
# The measured shape of `spl-token transfer --confidential` is what the whole
# Veil feasibility argument rests on, so it is asserted, not merely printed. If
# the CLI's plan changes under us, this run fails rather than quietly reporting
# different numbers.
echo "→ asserting the measured transaction classification"
python3 - "$ART" <<'PY' || die "transaction classification FAILED"
import json, sys
d = json.load(open(sys.argv[1]))
t = d["totals"]
assert t["transactions"] == 19, f"expected 19 lifecycle transactions, got {t['transactions']}"
assert t["zk_invoking"] == 8, t["zk_invoking"]
assert t["total_fee_lamports"] == 115_000, t["total_fee_lamports"]

step9 = [x for x in d["transactions"] if x["logical_step"] == 9]
assert len(step9) == 8, f"the confidential transfer is 8 transactions, got {len(step9)}"

def agg(g):
    return dict(
        txs=len(g),
        b=sum(x["serialized_bytes"] for x in g),
        cu=sum(x["compute_units"] or 0 for x in g),
        fee=sum(x["fee"] for x in g),
        funded=sum(c["lamports"] for x in g for c in (x.get("accounts_created") or [])),
        recovered=sum(c["lamports_reclaimed"] for x in g for c in (x.get("accounts_closed") or [])),
        created=sum(len(x.get("accounts_created") or []) for x in g),
        closed=sum(len(x.get("accounts_closed") or []) for x in g),
    )

# Ordered by slot: four preparation transactions, the transfer, three closes.
# Cleanup runs AFTER the transfer and must never be charged to preparation.
pre, final, post = agg(step9[:4]), agg(step9[4:5]), agg(step9[5:])
assert pre     == dict(txs=4, b=3104, cu=223_250, fee=35_000, funded=8_539_920, recovered=0, created=3, closed=0), pre
assert final   == dict(txs=1, b=538,  cu=14_708,  fee=5_000,  funded=0, recovered=0, created=0, closed=0), final
assert post    == dict(txs=3, b=711,  cu=9_900,   fee=15_000, funded=0, recovered=8_539_920, created=0, closed=3), post
assert pre["funded"] == post["recovered"], "proof-context rent is not fully recovered"

f = step9[4]
assert f["account_count"] == 8 and f["writable_count"] == 3, (f["account_count"], f["writable_count"])
assert "ZkE1Gama1Proof11111111111111111111111111111" not in f["top_level_programs"]
print("CLASSIFICATION OK: pre 4/3104B/223250CU · transfer 1/538B/14708CU · cleanup 3/711B/9900CU · rent 8539920 fully recovered")
PY

echo
echo "════════ artifact: $ART ════════"
python3 -c "
import json;d=json.load(open('$ART'))
print('captured', d['totals']['transactions'], 'transactions; CLI printed', d['totals']['printed_by_cli'])
cur=None
for t in d['transactions']:
    if t['logical_step']!=cur:
        cur=t['logical_step']; print(f\"  step {cur} [{t['logical_stage']}] {t['logical_description'][:50]}\")
    zk='ZK' if t['invokes_zk'] else '  '
    print(f\"      {zk} {str(t['serialized_bytes']):>5}B cu={str(t['compute_units']):>7} fee={t['fee']} progs={[p[:4] for p in t['top_level_programs']]}\")
"
echo "DONE"
