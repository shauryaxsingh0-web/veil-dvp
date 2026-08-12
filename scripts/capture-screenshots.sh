#!/usr/bin/env bash
# Veil DvP — capture the README screenshots from the running application.
#
#   cd apps/web && npm run dev        # in another terminal
#   bash scripts/capture-screenshots.sh
#
# Headless Chrome against the dev server. No plugin, no service, nothing that
# could alter the page. The images this writes are evidence, so two things are
# enforced rather than trusted:
#
#   1. the dev server must actually be up, and
#   2. a page that rendered a not-found body is REFUSED, not filed.
#
# The second exists because an earlier capture silently produced a "Settlement
# not found" page — the URL used a settlement's *reference* rather than its
# *id* — and a screenshot of an error page filed as evidence of a feature is
# precisely what this project exists not to do.
#
# Nothing here touches a cluster, a wallet or a key. The application runs in
# demo mode, which is the only mode that works end to end today.
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT" || exit 1

BASE="${VEIL_WEB_URL:-http://localhost:3000}"
OUT="docs/screenshots"
CHROME="${VEIL_CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}"

die() { echo "FATAL: $*" >&2; exit 1; }

[ -x "$CHROME" ] || die "no headless Chrome at '$CHROME' — set VEIL_CHROME to a Chrome/Chromium binary"

curl -fsS -o /dev/null --max-time 10 "$BASE" \
  || die "the dev server is not answering at $BASE — run 'cd apps/web && npm run dev' first"

mkdir -p "$OUT"
FAIL=0

capture() { # capture <name> <path> <height> <expected-substring>
  local name="$1" path="$2" height="$3" expect="$4"
  local url="$BASE$path"
  local body; body="$(curl -fsS --max-time 20 "$url" 2>/dev/null)"

  # Refuse anything that is not demonstrably the page we asked for.
  #
  # The check is a POSITIVE one — a marker that only the real page renders —
  # rather than scanning for "not found". Scanning for the error text does not
  # work: Next.js ships the not-found route's strings inside every bundle, so a
  # negative check matches on every page including the good ones. And in dev,
  # a not-found page still answers 200, so the status code proves nothing
  # either. Both of those were tried and both were wrong.
  case "$body" in
    *"$expect"*) : ;;
    *) echo "  ✗ $name — $path did not render '$expect'; not written"
       echo "      (a missing marker means the route errored or the id is stale —"
       echo "       a screenshot of an error page must never be filed as evidence)"
       FAIL=1; return ;;
  esac

  rm -f "$OUT/$name.png"
  "$CHROME" --headless --disable-gpu --hide-scrollbars --force-color-profile=srgb \
    --virtual-time-budget=6000 --window-size=1440,"$height" \
    --screenshot="$OUT/$name.png" "$url" >/dev/null 2>&1

  if [ -f "$OUT/$name.png" ]; then
    echo "  ✓ $name.png  ($(du -h "$OUT/$name.png" | cut -f1))  $path"
  else
    echo "  ✗ $name — Chrome wrote no file"; FAIL=1
  fi
}

echo "Capturing from $BASE"

capture 01-dashboard         "/"                              1500 "Needs your attention"
capture 02-market            "/market"                        1600 "Demo data"
capture 03-settlements       "/settlements"                   1500 "<h1 class=\"title\">Settlements</h1>"
capture 04-settlement-detail "/settlements/s-2190"            2200 "Progress"
capture 05-how-it-works      "/how-it-works"                  1900 "How it works"
capture 06-demo              "/demo"                          1500 "Guided demo"
capture 07-create-flow       "/settlements/new"               1400 "Create settlement"
capture 08-assets            "/assets"                        1400 "My assets"
capture 09-receipt           "/settlements/s-2190/receipt"    1600 "Receipt"
capture 10-market-listing    "/market/sell/l-102"             1500 "Request terms"

echo
if [ "$FAIL" -eq 0 ]; then
  echo "SCREENSHOTS: all captured — $(du -sh "$OUT" | cut -f1) in $OUT"
  exit 0
fi
echo "SCREENSHOTS: at least one page did not render what was expected" >&2
exit 1
