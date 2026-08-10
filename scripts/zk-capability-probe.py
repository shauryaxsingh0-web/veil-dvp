#!/usr/bin/env python3
"""Probe whether the ZK ElGamal Proof program is a *registered, invocable* builtin.

Usage:  zk-capability-probe.py <rpc-url> <funded-fee-payer-address>

Read-only: simulation only. Nothing is signed, nothing is sent, no funds move.

Why invocation and not inspection
---------------------------------
Three things look like evidence of availability and are not:
  * documentation and issue trackers  (lag, and were wrong for this program)
  * the program account's `executable` flag  (set regardless)
  * feature-gate accounts  (read "never re-enabled" on every cluster, yet it runs)

A registered builtin logs `invoke [1]` and rejects bad input itself. An
unregistered one returns UnsupportedProgramId with no invoke line.

Commitment matters
------------------
`simulateTransaction` defaults to `finalized`. On a freshly started local
validator a just-airdropped fee payer is not finalized yet, and the call fails
with `AccountNotFound` — which looks exactly like "the program is missing" but
is nothing of the kind. This script pins `processed` and pre-checks the payer.
"""
import base64, json, sys, urllib.request

ZK = "ZkE1Gama1Proof11111111111111111111111111111"
B58 = '123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz'


def cu16(n):
    out = bytearray()
    while True:
        b = n & 0x7F
        n >>= 7
        out.append(b | 0x80 if n else b)
        if not n:
            return bytes(out)


def b58d(s):
    n = 0
    for c in s:
        n = n * 58 + B58.index(c)
    return n.to_bytes(32, 'big')


def rpc(url, method, params):
    req = {"jsonrpc": "2.0", "id": 1, "method": method, "params": params}
    r = urllib.request.urlopen(
        urllib.request.Request(url, data=json.dumps(req).encode(),
                               headers={"Content-Type": "application/json"}),
        timeout=45)
    return json.load(r)


def main(url, payer, program=ZK):
    # Pre-check: a missing fee payer produces AccountNotFound, which is
    # indistinguishable from a missing program in the simulation result.
    info = rpc(url, "getAccountInfo", [payer, {"commitment": "processed"}])
    if info.get("result", {}).get("value") is None:
        print(f"  FATAL: fee payer {payer} not visible at `processed`.")
        print("         Fund it and wait for confirmation before probing.")
        return 2

    msg = bytes([1, 0, 1]) + cu16(2) + b58d(payer) + b58d(program)
    msg += b'\0' * 32 + cu16(1)
    msg += bytes([1]) + cu16(0) + cu16(1) + bytes([0xFF])   # invalid ix data
    tx = cu16(1) + b'\0' * 64 + msg

    v = rpc(url, "simulateTransaction", [
        base64.b64encode(tx).decode(),
        {"encoding": "base64", "sigVerify": False,
         "replaceRecentBlockhash": True, "commitment": "processed"},
    ])["result"]["value"]

    logs = v.get("logs") or []
    invoked = any(f"Program {program} invoke" in l for l in logs)
    print(f"  err  : {json.dumps(v.get('err'))}")
    print(f"  logs : {json.dumps(logs)[:400]}")
    print(f"  VERDICT: {'REGISTERED and invocable' if invoked else 'NOT registered'}")
    return 0 if invoked else 1


if __name__ == "__main__":
    if len(sys.argv) < 3:
        print(__doc__)
        sys.exit(2)
    sys.exit(main(sys.argv[1], sys.argv[2]))
