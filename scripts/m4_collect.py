#!/usr/bin/env python3
"""Exhaustively enumerate every transaction a logical CLI command produced.

Usage: m4_collect.py <rpc> <logdir> <out.json> <mint> <sender_ata> <recip_ata>
                     <validator_version> <spl_version> <sender> <recipient>

Why block enumeration and not CLI stdout
----------------------------------------
`spl-token` prints one `Signature:` line per command — the last transaction it
sent. A confidential transfer submits several (proof verification, then the
transfer that consumes those proof contexts). Trusting stdout under-counts, and
the earlier revision of this collector did exactly that, producing a 538-byte
"confidential transfer" with no ZK invocation and an impossible compute figure.

Blocks are the primary, exhaustive source. `getSignaturesForAddress` is kept as
a cross-check.

Contains no secrets: public addresses, signatures, sizes and counts only.
"""
import base64, json, re, sys, urllib.request

SCHEMA = "veil-dvp/m4-local-lifecycle/2"
ZK = "ZkE1Gama1Proof11111111111111111111111111111"
T22 = "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb"
CU_RE = re.compile(r"consumed (\d+) of \d+ compute units")


def rpc(url, method, params):
    req = {"jsonrpc": "2.0", "id": 1, "method": method, "params": params}
    r = urllib.request.urlopen(
        urllib.request.Request(url, data=json.dumps(req).encode(),
                               headers={"Content-Type": "application/json"}),
        timeout=90)
    return json.load(r)


def get_block(url, slot):
    d = rpc(url, "getBlock", [slot, {
        "encoding": "json", "commitment": "confirmed",
        "transactionDetails": "full", "rewards": False,
        "maxSupportedTransactionVersion": 0}])
    if "error" in d:
        return None
    return d.get("result")


def tx_bytes(url, sig):
    d = rpc(url, "getTransaction", [sig, {
        "encoding": "base64", "commitment": "confirmed",
        "maxSupportedTransactionVersion": 0}])
    r = d.get("result")
    return len(base64.b64decode(r["transaction"][0])) if r else None


def describe(url, slot, block_time, tx, interesting):
    """Decode one transaction into the artifact record, or None if unrelated."""
    msg = tx["transaction"]["message"]
    sigs = tx["transaction"]["signatures"]
    keys = list(msg.get("accountKeys", []))
    meta = tx.get("meta") or {}

    loaded = meta.get("loadedAddresses") or {}
    all_keys = keys + list(loaded.get("writable", [])) + list(loaded.get("readonly", []))
    if not (set(all_keys) & interesting):
        return None

    hdr = msg.get("header", {}) or {}
    n_sig = hdr.get("numRequiredSignatures", 0)
    n_ro_signed = hdr.get("numReadonlySignedAccounts", 0)
    n_ro_unsigned = hdr.get("numReadonlyUnsignedAccounts", 0)

    # Legacy/v0 writable rule: signed accounts [0, n_sig) minus the trailing
    # n_ro_signed are writable; unsigned accounts are writable up to
    # len(keys) - n_ro_unsigned. Loaded (LUT) writables add on top.
    writable = [k for i, k in enumerate(keys)
                if (i < n_sig - n_ro_signed) or
                   (n_sig <= i < len(keys) - n_ro_unsigned)]
    writable += list(loaded.get("writable", []))

    top = []
    names = []
    for ix in msg.get("instructions", []):
        pid = keys[ix["programIdIndex"]] if ix["programIdIndex"] < len(keys) else "?"
        top.append(pid)
        names.append(f"{pid[:6]}…:{len(ix.get('data','') or '')}B")

    inner = []
    for grp in (meta.get("innerInstructions") or []):
        for ix in grp.get("instructions", []):
            idx = ix.get("programIdIndex")
            if idx is not None and idx < len(all_keys):
                p = all_keys[idx]
                if p not in inner:
                    inner.append(p)

    logs = meta.get("logMessages") or []
    cu = meta.get("computeUnitsConsumed")
    if cu is None:
        tot = sum(int(m.group(1)) for m in (CU_RE.search(l) for l in logs) if m)
        cu = tot or None

    pre, post = meta.get("preBalances") or [], meta.get("postBalances") or []
    deltas, created, closed = [], [], []
    for i, k in enumerate(all_keys[:min(len(pre), len(post))]):
        d = post[i] - pre[i]
        if d:
            deltas.append({"account": k, "pre": pre[i], "post": post[i], "delta": d})
        if pre[i] == 0 and post[i] > 0:
            created.append({"account": k, "lamports": post[i]})
        if pre[i] > 0 and post[i] == 0:
            closed.append({"account": k, "lamports_reclaimed": pre[i]})

    # Proof contexts: accounts created in a transaction that invokes the ZK
    # program are its context-state accounts.
    zk_here = ZK in top or ZK in inner
    ctx_created = [c["account"] for c in created if zk_here and c["account"] not in (ZK, T22)]
    ctx_closed = [c["account"] for c in closed]

    return {
        "slot": slot,
        "block_time": block_time,
        "signature": sigs[0] if sigs else None,
        "fee_payer": keys[0] if keys else None,
        "signers": keys[:n_sig],
        "top_level_programs": top,
        "inner_programs": inner,
        "instruction_names": names,
        "account_keys": all_keys,
        "writable_accounts": writable,
        "writable_count": len(writable),
        "account_count": len(all_keys),
        "compute_units": cu,
        "fee": meta.get("fee"),
        "err": meta.get("err"),
        "per_account_lamport_deltas": deltas,
        "accounts_created": created,
        "accounts_closed": closed,
        "proof_contexts_created": ctx_created,
        "proof_contexts_consumed": [],   # filled by correlation below
        "proof_contexts_closed": ctx_closed,
        "invokes_zk": zk_here,
        "logs": logs,
    }


def main():
    (url, logdir, out, mint, s_ata, r_ata,
     val_ver, spl_ver, sender, recipient) = sys.argv[1:11]

    interesting = {mint, s_ata, r_ata, sender, recipient, T22, ZK}

    steps = []
    with open(f"{logdir}/steps.tsv") as fh:
        for line in fh:
            p = line.rstrip("\n").split("\t")
            if len(p) == 7:
                steps.append(dict(step=int(p[0]), stage=p[1], description=p[2],
                                  printed_signature=None if p[3] == "none" else p[3],
                                  ok=(p[4] == "ok"),
                                  slot_before=int(p[5]), slot_after=int(p[6])))

    records, seen = [], set()
    for st in steps:
        found = []
        for slot in range(st["slot_before"], st["slot_after"] + 1):
            blk = get_block(url, slot)
            if not blk:
                continue
            bt = blk.get("blockTime")
            for tx in blk.get("transactions", []):
                rec = describe(url, slot, bt, tx, interesting)
                if rec and rec["signature"] not in seen:
                    seen.add(rec["signature"])
                    rec["serialized_bytes"] = tx_bytes(url, rec["signature"])
                    rec["logical_step"] = st["step"]
                    rec["logical_stage"] = st["stage"]
                    rec["logical_description"] = st["description"]
                    found.append(rec)
        for i, rec in enumerate(sorted(found, key=lambda r: (r["slot"], r["signature"]))):
            rec["transaction_index_within_step"] = i
            records.append(rec)

    # Correlate: a context account created by a ZK transaction and later closed
    # was consumed by whichever transaction closed it.
    created_ctx = {c: r["signature"] for r in records for c in r["proof_contexts_created"]}
    for r in records:
        r["proof_contexts_consumed"] = [c for c in r["proof_contexts_closed"] if c in created_ctx]

    def read(p):
        try:
            return open(f"{logdir}/{p}").read().strip()
        except OSError:
            return ""

    # Cross-check via address histories.
    xcheck = {}
    for label, addr in (("fee_payer", sender), ("recipient", recipient),
                        ("sender_ata", s_ata), ("recipient_ata", r_ata),
                        ("mint", mint), ("token_2022", T22), ("zk_program", ZK)):
        try:
            d = rpc(url, "getSignaturesForAddress", [addr, {"limit": 100}])
            xcheck[label] = len(d.get("result") or [])
        except Exception:
            xcheck[label] = None

    art = {
        "schema": SCHEMA,
        "evidence_tier": "LOCAL VALIDATOR (ephemeral). NOT devnet evidence. "
                         "Signatures exist only in a throwaway ledger.",
        "capture_method": "exhaustive block enumeration over each logical step's "
                          "slot window; CLI stdout used only as a cross-check",
        "environment": {"solana_test_validator": val_ver, "spl_token_cli": spl_ver,
                        "rpc": url, "token_2022": T22, "zk_elgamal_proof_program": ZK,
                        "token_2022_source": "cloned from devnet at genesis"},
        "accounts": {"mint": mint, "sender_token_account": s_ata,
                     "recipient_token_account": r_ata,
                     "sender_wallet": sender, "recipient_wallet": recipient},
        "logical_steps": steps,
        "transactions": records,
        "signature_count_cross_check": xcheck,
        "observed_raw": {k: read(v) for k, v in (
            ("sender_display", "sender-final.txt"),
            ("recipient_display", "recipient-final.txt"),
            ("supply", "supply.txt"),
            ("sender_balance", "sender-balance.txt"),
            ("recipient_balance", "recipient-balance.txt"),
            ("zk_probe", "zk-probe.txt"))},
        "totals": {
            "transactions": len(records),
            "printed_by_cli": sum(1 for s in steps if s["printed_signature"]),
            "zk_invoking": sum(1 for r in records if r["invokes_zk"]),
            "total_fee_lamports": sum(r["fee"] or 0 for r in records),
            "max_tx_bytes": max([r["serialized_bytes"] or 0 for r in records] or [0]),
        },
    }
    with open(out, "w") as fh:
        json.dump(art, fh, indent=2)
    print(f"wrote {out}: {len(records)} transactions captured "
          f"({art['totals']['printed_by_cli']} printed by the CLI, "
          f"{art['totals']['zk_invoking']} invoke the ZK program)")


if __name__ == "__main__":
    main()
