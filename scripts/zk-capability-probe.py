import base64, json, urllib.request, sys

def cu16(n):
    out=bytearray()
    while True:
        b=n&0x7f; n>>=7
        out.append(b|0x80 if n else b)
        if not n: break
    return bytes(out)

def b58d(s):
    A='123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz'
    n=0
    for c in s: n=n*58+A.index(c)
    raw=n.to_bytes(32,'big') if n else b'\0'*32
    pad=len(s)-len(s.lstrip('1'))
    return (b'\0'*pad+raw)[-32:]

FEE_PAYER = sys.argv[2]
ZK = "ZkE1Gama1Proof11111111111111111111111111111"
msg  = bytes([1,0,1])
msg += cu16(2) + b58d(FEE_PAYER) + b58d(ZK)
msg += b'\0'*32                      # blockhash (replaced by RPC)
msg += cu16(1)
msg += bytes([1]) + cu16(0) + cu16(1) + bytes([0xFF])   # invalid ix data
tx = cu16(1) + b'\0'*64 + msg

req = {"jsonrpc":"2.0","id":1,"method":"simulateTransaction",
       "params":[base64.b64encode(tx).decode(),
                 {"encoding":"base64","sigVerify":False,"replaceRecentBlockhash":True}]}
r = urllib.request.urlopen(urllib.request.Request(sys.argv[1],
        data=json.dumps(req).encode(), headers={"Content-Type":"application/json"}), timeout=45)
res = json.load(r)
v = res.get("result",{}).get("value", res)
print("  err  :", json.dumps(v.get("err")))
print("  logs :", json.dumps(v.get("logs"))[:400])
