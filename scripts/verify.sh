#!/usr/bin/env bash
# Veil DvP — one-command local verification.
#
#   bash scripts/verify.sh          fast gate: everything that needs no validator
#   bash scripts/verify.sh --full   the above, plus the real integrated settlement
#
# The split is deliberate. The fast gate is what you run on every change and
# what CI runs on every push: it needs no network, no validator, and no ZK
# program. `--full` additionally starts an isolated local validator, deploys both
# programs and drives a complete confidential settlement through them — which is
# the only way to exercise anything involving a zero-knowledge proof, because
# LiteSVM has no ZK ElGamal Proof program.
#
# No transaction is sent to a public cluster, no real funds are spent and no
# wallet outside this repository is read. The full gate reads Token-2022 from
# devnet at local-validator genesis.
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT" || exit 1

FULL=0
[ "${1:-}" = "--full" ] && FULL=1

PASS=0; FAIL=0
declare -a FAILED_STEPS=()

bold() { printf '\033[1m%s\033[0m\n' "$*"; }
ok()   { printf '  \033[32m✓\033[0m %s\n' "$*"; PASS=$((PASS+1)); }
bad()  { printf '  \033[31m✗\033[0m %s\n' "$*"; FAIL=$((FAIL+1)); FAILED_STEPS+=("$*"); }

step() { # step <label> <command...>
  local label="$1"; shift
  local log; log="$(mktemp)"
  LAST_STEP_OK=0
  if "$@" >"$log" 2>&1; then ok "$label"; LAST_STEP_OK=1; else
    bad "$label"
    echo "    ── last 20 lines ──"
    tail -20 "$log" | sed 's/^/    /'
  fi
  rm -f "$log"
}

# ---------------------------------------------------------------- preflight --
#
# Every check here fails with the exact command that fixes it. A verification
# script that says "command not found" has wasted the reader's time.

bold "Preflight"

PREFLIGHT_FATAL=0
need() { # need <binary> <fix message>
  if command -v "$1" >/dev/null 2>&1; then ok "$1 found"; else
    bad "$1 is missing — $2"; PREFLIGHT_FATAL=1
  fi
}

need cargo   "install Rust: https://rustup.rs"
need anchor  "install Anchor 1.1.2: cargo install --git https://github.com/solana-foundation/anchor avm --tag v1.1.2 --force && avm install 1.1.2 && avm use 1.1.2"
need python3 "install Python 3 (used only to read ELF headers and JSON artifacts)"

if command -v rustc >/dev/null 2>&1; then
  RUSTC_V="$(rustc --version | awk '{print $2}')"
  # rust-toolchain.toml pins this; a mismatch means the pin is not being honoured.
  if [ "$RUSTC_V" = "1.89.0" ]; then ok "rustc 1.89.0 (pinned)"; else
    bad "rustc is $RUSTC_V, expected 1.89.0 — rust-toolchain.toml is not being honoured"
  fi
fi

if command -v solana >/dev/null 2>&1; then
  SOLANA_V="$(solana --version | awk '{print $2}')"
  if [ "$SOLANA_V" = "3.1.10" ]; then
    ok "solana 3.1.10 (the release anchor build validates against)"
  else
    # Not fatal for the fast gate — only `anchor build` cares.
    printf '  \033[33m!\033[0m solana is %s; anchor build expects 3.1.10\n' "$SOLANA_V"
    printf '      fix: agave-install init 3.1.10\n'
  fi
else
  bad "solana CLI is missing — sh -c \"\$(curl -sSfL https://release.anza.xyz/v3.1.10/install)\""
  PREFLIGHT_FATAL=1
fi

if [ "$FULL" = "1" ]; then
  VALIDATOR="$HOME/.local/share/solana/install/releases/4.1.2/solana-release/bin/solana-test-validator"
  if [ -x "$VALIDATOR" ]; then ok "solana-test-validator 4.1.2 (for --full)"; else
    bad "solana 4.1.2 is required for --full — agave-install init 4.1.2, then agave-install init 3.1.10 to switch back"
    PREFLIGHT_FATAL=1
  fi
fi

# The project path contains spaces (risk R1). Anything that breaks on that
# breaks here first, loudly, rather than three steps later.
case "$ROOT" in
  *" "*) printf '  \033[33m!\033[0m repository path contains spaces — quote every path in new scripts\n' ;;
esac

if [ "$PREFLIGHT_FATAL" = "1" ]; then
  echo
  bold "Preflight failed — fix the above and re-run."
  exit 2
fi

# ------------------------------------------------------------ secret hygiene --
#
# Run locally what CI runs remotely, so a secret is caught before it is
# committed rather than after it is pushed.

echo
bold "Secret hygiene"
step "no secret-shaped file is tracked" bash scripts/secret-scan.sh

# ------------------------------------------------------------- the fast gate --

echo
bold "Rust: format, build, lint, test"

step "cargo fmt --all --check"                 cargo fmt --all -- --check
# Programs must build before the tests: the LiteSVM suite loads the real .so
# artifacts from target/deploy rather than mocking the programs.
# Program keypairs are deliberately untracked. `--ignore-keys` makes this gate
# reproducible in a clean clone while the compiled programs still retain the
# canonical `declare_id!` values committed in source.
step "anchor build (programs + IDLs)"          anchor build --ignore-keys
step "cargo clippy -D warnings"                cargo clippy --workspace --all-targets -- -D warnings
# Incremental artifacts are disposable and can be invalidated by another
# worktree sharing the same repository metadata. Disable their reuse here so
# the release gate depends only on source and locked dependencies.
step "cargo test --workspace"                  env CARGO_INCREMENTAL=0 cargo test --workspace

# The confidential-balance verifier is outside the workspace on its own
# lockfile, because it must pin the family spl-token-cli 5.6.1 uses.
step "balance-verifier tests (out of workspace)" \
  cargo test --locked --manifest-path tools/m4-balance-verifier/Cargo.toml

echo
bold "Artifacts"
for f in target/deploy/veil_settlement.so target/deploy/eligibility_hook.so \
         target/idl/veil_settlement.json target/idl/eligibility_hook.json; do
  if [ -f "$f" ]; then ok "$f"; else bad "$f is missing"; fi
done

# The LiteSVM suite loads target/deploy and LiteSVM 0.10 rejects sbpf v3. If a
# v3 build ever lands here the suite collapses from ~188 passing to ~14, which
# is confusing enough to be worth catching by name.
for p in veil_settlement eligibility_hook; do
  if [ -f "target/deploy/$p.so" ]; then
    ARCH=$(python3 -c "print(int.from_bytes(open('target/deploy/$p.so','rb').read()[0x30:0x34],'little'))" 2>/dev/null)
    if [ "$ARCH" = "0" ]; then ok "$p.so is sbpf v0 (what LiteSVM loads)"; else
      bad "$p.so is sbpf v$ARCH — LiteSVM 0.10 cannot load it; rebuild with anchor build"
    fi
  fi
done

# ---------------------------------------------------------------- full gate --

if [ "$FULL" = "1" ]; then
  echo
  bold "Integrated settlement on an isolated local validator"
  echo "  (isolated validator; reads Token-2022 from devnet, sends no public transaction)"
  # A marker taken BEFORE the run. The claim check below compares the artifact
  # against it, so a *stale committed* artifact can never make this gate look
  # greener than the run that just happened. This mattered: an earlier revision
  # printed "all 20 claims hold" from the committed file while the settlement
  # itself had failed to start.
  FRESHNESS_MARKER="$(mktemp)"

  step "run-m4-integrated-settlement.sh" bash scripts/run-m4-integrated-settlement.sh
  SETTLEMENT_OK="$LAST_STEP_OK"

  if [ "$SETTLEMENT_OK" = "1" ]; then
    if [ artifacts/m4-integrated-settlement.json -nt "$FRESHNESS_MARKER" ]; then
      ok "the settlement artifact was written by THIS run"
    else
      bad "artifacts/m4-integrated-settlement.json is stale — it predates this run"
    fi

    if python3 - <<'PY'
import json, sys
d = json.load(open("artifacts/m4-integrated-settlement.json"))
bad = [k for k, v in d["findings"].items() if not v]
if bad:
    print("claims that did not hold:", bad); sys.exit(1)
if d.get("public_cluster_deployment") is not False:
    print("artifact claims a public-cluster deployment"); sys.exit(1)
print(f"all {len(d['findings'])} claims hold")
PY
    then ok "every settlement claim holds"; else bad "a settlement claim did not hold"; fi
  else
    # Not a silent skip: say plainly that the claims were NOT re-established,
    # and do not read the committed artifact at all.
    bad "settlement claims NOT verified — the run above did not complete"
    echo "    the committed artifact is deliberately NOT consulted here;"
    echo "    a claim is only green when this run re-established it."
  fi
  rm -f "$FRESHNESS_MARKER"
fi

# ------------------------------------------------------------------ verdict --

echo
if [ "$FAIL" -eq 0 ]; then
  bold "VERIFY: PASS  ($PASS checks)"
  [ "$FULL" = "0" ] && echo "  Run with --full to additionally execute a real confidential settlement."
  exit 0
else
  bold "VERIFY: FAIL  ($PASS passed, $FAIL failed)"
  for s in "${FAILED_STEPS[@]}"; do echo "  ✗ $s"; done
  exit 1
fi
