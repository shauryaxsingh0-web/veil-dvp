#!/usr/bin/env python3
"""Turn a lifecycle run's signatures into a machine-readable measurement artifact.

Usage: m4_collect.py <rpc-url> <logdir> <out.json> <mint> <sender_ata> <recip_ata>
                     <validator_version> <spl_version>

Contains no secrets: only public addresses, signatures, sizes and counts.
Local-validator signatures are ephemeral and explicitly labelled as such.
"""
import base64, json, re, sys, urllib.request


def rpc(url, method, params):
    req = {"jsonrpc": "2.0", "id": 1, "method": method, "params": params}
    r = urllib.request.urlopen(
        urllib.request.Request(url, data=json.dumps(req).encode(),
                               headers={"Content-Type": "application/json"}),
        timeout=60)
    return json.load(r)


CU = re.compile(r"consumed (\d+) of \d+ compute units")


def fetch(url, sig):
    for _ in range(30):
        d = rpc(url, "getTransaction", [sig, {
            "encoding": "base64", "commitment": "confirmed",
            "maxSupportedTransactionVersion": 0}])
        if d.get("result"):
            return d["result"]
    return None


def main():
    url, logdir, out, mint, s_ata, r_ata, val_ver, spl_ver = sys.argv[1:9]

    steps = []
    with open(f"{logdir}/steps.tsv") as fh:
        for line in fh:
            p = line.rstrip("\n").split("\t")
            if len(p) == 5:
                steps.append(dict(step=int(p[0]), stage=p[1], description=p[2],
                                  signature=(None if p[3] == "none" else p[3]),
                                  ok=(p[4] == "ok")))

    txs = []
    for st in steps:
        rec = dict(st)
        rec.update(bytes=None, version=None, compute_units=None, fee=None,
                   accounts=None, writable=None, programs=[], proof_contexts=[],
                   lamports_delta=None, logs=[])
        if st["signature"]:
            t = fetch(url, st["signature"])
            if t:
                raw = base64.b64decode(t["transaction"][0])
                rec["bytes"] = len(raw)
                rec["version"] = ("legacy" if t.get("version") in ("legacy", None)
                                  else f"v{t['version']}")
                meta = t.get("meta") or {}
                rec["fee"] = meta.get("fee")
                rec["compute_units"] = meta.get("computeUnitsConsumed")
                logs = meta.get("logMessages") or []
                rec["logs"] = [l for l in logs if "invoke [1]" in l or "Error" in l][:8]
                if rec["compute_units"] is None:
                    tot = sum(int(m.group(1)) for m in (CU.search(l) for l in logs) if m)
                    rec["compute_units"] = tot or None
                progs = []
                for l in logs:
                    m = re.match(r"Program (\S+) invoke \[1\]", l)
                    if m and m.group(1) not in progs:
                        progs.append(m.group(1))
                rec["programs"] = progs
                keys = meta.get("loadedAddresses") or {}
                msg_keys = t["transaction"][0]
                pre, post = meta.get("preBalances") or [], meta.get("postBalances") or []
                rec["accounts"] = len(pre) or None
                if pre and post:
                    rec["lamports_delta"] = sum(post) - sum(pre)
                rec["writable"] = (len(keys.get("writable", [])) or None)
        txs.append(rec)

    def read(p):
        try:
            return open(f"{logdir}/{p}").read().strip()
        except OSError:
            return ""

    artifact = {
        "schema": "veil-dvp/m4-local-lifecycle/1",
        "evidence_tier": "LOCAL VALIDATOR (ephemeral). NOT devnet evidence. "
                         "Signatures below exist only in a throwaway ledger.",
        "environment": {
            "solana_test_validator": val_ver,
            "spl_token_cli": spl_ver,
            "rpc": url,
            "token_2022": "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb",
            "zk_elgamal_proof_program": "ZkE1Gama1Proof11111111111111111111111111111",
        },
        "accounts": {"mint": mint, "sender_token_account": s_ata,
                     "recipient_token_account": r_ata},
        "expected": {
            "minted_public": "1000.000000",
            "deposited_confidential": "600.000000",
            "confidential_transfer": "125.250000",
            "sender_public_final": "400.000000",
            "sender_confidential_final": "474.750000",
            "recipient_confidential_final": "125.250000",
        },
        "observed_raw": {
            "sender_display": read("sender-final.txt"),
            "recipient_display": read("recipient-final.txt"),
            "supply": read("supply.txt"),
            "sender_balance": read("sender-balance.txt"),
            "recipient_balance": read("recipient-balance.txt"),
            "zk_probe": read("zk-probe.txt"),
        },
        "transactions": txs,
        "totals": {
            "count": len(txs),
            "all_ok": all(t["ok"] for t in txs),
            "total_fee_lamports": sum(t["fee"] or 0 for t in txs),
            "total_compute_units": sum(t["compute_units"] or 0 for t in txs),
            "max_tx_bytes": max([t["bytes"] or 0 for t in txs] or [0]),
        },
    }
    with open(out, "w") as fh:
        json.dump(artifact, fh, indent=2)
    print(f"wrote {out}: {len(txs)} transactions")


if __name__ == "__main__":
    main()
