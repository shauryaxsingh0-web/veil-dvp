#!/usr/bin/env bash
# Veil DvP — secret scan.
#
# A committed keypair is the one mistake a follow-up commit cannot undo: the key
# is in the history, and the history is what gets pushed. `.gitignore` is a
# convenience, not a control — this is the control.
#
# Runs identically locally (`bash scripts/secret-scan.sh`) and in CI, so a
# secret is caught before the commit rather than after the push.
#
# This checks what is *tracked by git*, never the working tree: an ignored
# `.keys/deployer.json` is expected and fine.
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT" || exit 1

FAIL=0
report() { echo "SECRET SCAN: $*" >&2; FAIL=1; }

# ---- 1. Secret-shaped paths -------------------------------------------------
#
# `.env.example` is deliberately allowed: it documents variable names and must
# contain no values.
TRACKED_SECRETS="$(git ls-files \
  | grep -EI '(^|/)\.keys/|(^|/)id\.json$|\.pem$|(^|/)\.env$|(^|/)\.env\.[a-z]+$|-wallet\.json$|(^|/)elgamal-.*\.json$' \
  | grep -v '\.env\.example$' || true)"
if [ -n "$TRACKED_SECRETS" ]; then
  report "secret-shaped file(s) are tracked:"
  echo "$TRACKED_SECRETS" >&2
fi

# ---- 2. Raw ed25519 keypairs ------------------------------------------------
#
# A Solana CLI keypair serialises as a 64-element JSON array of bytes. Matching
# the shape catches one pasted into a test fixture, a doc, or a frontend file.
if git grep -nIE '\[[0-9]{1,3},[[:space:]]*([0-9]{1,3},[[:space:]]*){62}[0-9]{1,3}\]' \
     -- '*.json' '*.ts' '*.tsx' '*.js' '*.rs' '*.md' >/dev/null 2>&1; then
  report "something shaped like a raw keypair byte array is committed:"
  git grep -nIE '\[[0-9]{1,3},[[:space:]]*([0-9]{1,3},[[:space:]]*){62}[0-9]{1,3}\]' \
     -- '*.json' '*.ts' '*.tsx' '*.js' '*.rs' '*.md' >&2
fi

# ---- 3. Private RPC endpoints ----------------------------------------------
#
# A paid endpoint usually carries its API key in the path. Public hosts are
# fine; a key-bearing URL is not.
if git grep -nIE 'https?://[^"'"'"' ]*(helius|quicknode|alchemy|triton|ankr)[^"'"'"' ]*/[A-Za-z0-9_-]{16,}' \
     -- . >/dev/null 2>&1; then
  report "an RPC URL containing what looks like an API key is committed:"
  git grep -nIE 'https?://[^"'"'"' ]*(helius|quicknode|alchemy|triton|ankr)[^"'"'"' ]*/[A-Za-z0-9_-]{16,}' -- . >&2
fi

# ---- 4. Generic credential assignments -------------------------------------
#
# Deliberately narrow: it must look like a real value, not a variable name, a
# type, or prose. Documentation and test fixtures using obvious placeholders
# (REPLACE_ME, <your-key>, xxx) are allowed on purpose.
if git grep -nIE '(api[_-]?key|secret[_-]?key|private[_-]?key|mnemonic|seed[_-]?phrase)[[:space:]]*[:=][[:space:]]*["'"'"'][A-Za-z0-9/+_-]{24,}["'"'"']' \
     -- . ':!docs/**' ':!*.md' >/dev/null 2>&1; then
  report "a hardcoded credential assignment is committed:"
  git grep -nIE '(api[_-]?key|secret[_-]?key|private[_-]?key|mnemonic|seed[_-]?phrase)[[:space:]]*[:=][[:space:]]*["'"'"'][A-Za-z0-9/+_-]{24,}["'"'"']' \
     -- . ':!docs/**' ':!*.md' >&2
fi

# ---- 5. Decrypted confidential balances ------------------------------------
#
# Specific to this project. The artifacts record ciphertexts, sizes and compute
# units; a *decrypted* balance keyed to a party must never be persisted, because
# the whole product claim is that the amount is not public.
if git ls-files 'artifacts/*.json' >/dev/null 2>&1; then
  if git grep -nIE '"(elgamal|aes)_secret|"secret_key"|"decrypted_(price|amount|balance)"' \
       -- 'artifacts/*.json' >/dev/null 2>&1; then
    report "an artifact contains secret key material or a decrypted balance:"
    git grep -nIE '"(elgamal|aes)_secret|"secret_key"|"decrypted_(price|amount|balance)"' \
       -- 'artifacts/*.json' >&2
  fi
fi

if [ "$FAIL" -eq 0 ]; then
  echo "SECRET SCAN: clean — $(git ls-files | wc -l | tr -d ' ') tracked files, no secrets found."
  exit 0
fi
echo "SECRET SCAN: FAILED" >&2
exit 1
