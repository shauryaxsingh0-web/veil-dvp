"use client";

import { useMemo, useState } from "react";
import { Buffer } from "buffer";
import {
  Connection,
  PublicKey,
  SystemProgram,
  SYSVAR_RENT_PUBKEY,
  Transaction,
  TransactionInstruction,
} from "@solana/web3.js";
import styles from "./LiveDevnetWorkspace.module.css";

const RPC_URL = "https://api.devnet.solana.com";
const PROGRAM_ID = new PublicKey("DDcbHcd32dQVXhtVDLQ4HgGeNWwcuJpUF7ZaXgoWyGmL");
const TOKEN_PROGRAM_ID = new PublicKey("TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA");
const EXPLORER = "https://explorer.solana.com";

interface WalletProvider {
  publicKey?: { toString(): string };
  connect(): Promise<{ publicKey: { toString(): string } }>;
  disconnect?(): Promise<void>;
  signAndSendTransaction?(transaction: Transaction): Promise<{ signature: string }>;
  signTransaction?(transaction: Transaction): Promise<Transaction>;
}

declare global {
  interface Window {
    phantom?: { solana?: WalletProvider };
    solana?: WalletProvider;
  }
}

interface TradeState {
  tradeId: string;
  seller: string;
  buyer: string;
  assetMint: string;
  paymentMint: string;
  assetAmount: string;
  paymentAmount: string;
  expiry: string;
  assetDeposited: boolean;
  paymentDeposited: boolean;
  settled: boolean;
  cancelled: boolean;
  assetVaultBalance: string;
  paymentVaultBalance: string;
}

interface CreateDraft {
  buyer: string;
  assetMint: string;
  paymentMint: string;
  assetAmount: string;
  paymentAmount: string;
  expiryHours: string;
}

interface ManageDraft {
  seller: string;
  tradeId: string;
  sellerAssetAccount: string;
  buyerPaymentAccount: string;
  buyerAssetAccount: string;
  sellerPaymentAccount: string;
}

const EMPTY_CREATE: CreateDraft = {
  buyer: "",
  assetMint: "",
  paymentMint: "",
  assetAmount: "1",
  paymentAmount: "250",
  expiryHours: "1",
};

const EMPTY_MANAGE: ManageDraft = {
  seller: "",
  tradeId: "",
  sellerAssetAccount: "",
  buyerPaymentAccount: "",
  buyerAssetAccount: "",
  sellerPaymentAccount: "",
};

function provider(): WalletProvider | undefined {
  return window.phantom?.solana ?? window.solana;
}

function bytes(...parts: Uint8Array[]): Uint8Array {
  const length = parts.reduce((total, part) => total + part.length, 0);
  const output = new Uint8Array(length);
  let offset = 0;
  for (const part of parts) {
    output.set(part, offset);
    offset += part.length;
  }
  return output;
}

function u64(value: bigint): Uint8Array {
  const output = new Uint8Array(8);
  new DataView(output.buffer).setBigUint64(0, value, true);
  return output;
}

function i64(value: bigint): Uint8Array {
  const output = new Uint8Array(8);
  new DataView(output.buffer).setBigInt64(0, value, true);
  return output;
}

async function discriminator(name: string): Promise<Uint8Array> {
  const digest = await crypto.subtle.digest(
    "SHA-256",
    new TextEncoder().encode(`global:${name}`),
  );
  return new Uint8Array(digest).slice(0, 8);
}

function parsePositiveInteger(value: string, label: string): bigint {
  if (!/^\d+$/.test(value.trim())) throw new Error(`${label} must be a whole number.`);
  const parsed = BigInt(value.trim());
  if (parsed <= 0n) throw new Error(`${label} must be greater than zero.`);
  return parsed;
}

function publicKey(value: string, label: string): PublicKey {
  try {
    return new PublicKey(value.trim());
  } catch {
    throw new Error(`Enter a valid ${label}.`);
  }
}

function deriveTrade(seller: PublicKey, tradeId: bigint) {
  const [trade] = PublicKey.findProgramAddressSync(
    [new TextEncoder().encode("trade"), seller.toBytes(), u64(tradeId)],
    PROGRAM_ID,
  );
  const [assetVault] = PublicKey.findProgramAddressSync(
    [new TextEncoder().encode("asset-vault"), trade.toBytes()],
    PROGRAM_ID,
  );
  const [paymentVault] = PublicKey.findProgramAddressSync(
    [new TextEncoder().encode("payment-vault"), trade.toBytes()],
    PROGRAM_ID,
  );
  return { trade, assetVault, paymentVault };
}

function readU64(data: Uint8Array, offset: number): string {
  return new DataView(data.buffer, data.byteOffset, data.byteLength)
    .getBigUint64(offset, true)
    .toString();
}

function readI64(data: Uint8Array, offset: number): string {
  return new DataView(data.buffer, data.byteOffset, data.byteLength)
    .getBigInt64(offset, true)
    .toString();
}

async function vaultBalance(connection: Connection, vault: PublicKey): Promise<string> {
  try {
    return (await connection.getTokenAccountBalance(vault, "confirmed")).value.amount;
  } catch {
    return "unavailable";
  }
}

export function LiveDevnetWorkspace() {
  const connection = useMemo(() => new Connection(RPC_URL, "confirmed"), []);
  const [wallet, setWallet] = useState<string | null>(null);
  const [create, setCreate] = useState<CreateDraft>(EMPTY_CREATE);
  const [manage, setManage] = useState<ManageDraft>(EMPTY_MANAGE);
  const [state, setState] = useState<TradeState | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<{ label: string; signature: string } | null>(null);

  function setCreateField<K extends keyof CreateDraft>(key: K, value: CreateDraft[K]) {
    setCreate((draft) => ({ ...draft, [key]: value }));
  }

  function setManageField<K extends keyof ManageDraft>(key: K, value: ManageDraft[K]) {
    setManage((draft) => ({ ...draft, [key]: value }));
  }

  async function connectWallet() {
    setError(null);
    const walletProvider = provider();
    if (!walletProvider) {
      setError(
        "No compatible Solana wallet was found. Install Phantom, then reload this page.",
      );
      return;
    }
    try {
      const connected = await walletProvider.connect();
      const address = connected.publicKey.toString();
      setWallet(address);
      setManage((draft) => ({ ...draft, seller: draft.seller || address }));
    } catch {
      setError("The wallet connection was not approved.");
    }
  }

  async function disconnectWallet() {
    await provider()?.disconnect?.();
    setWallet(null);
    setState(null);
  }

  async function send(label: string, instruction: TransactionInstruction) {
    const walletProvider = provider();
    if (!walletProvider || !wallet) throw new Error("Connect your Solana wallet first.");
    const latest = await connection.getLatestBlockhash("confirmed");
    const transaction = new Transaction({
      feePayer: new PublicKey(wallet),
      blockhash: latest.blockhash,
      lastValidBlockHeight: latest.lastValidBlockHeight,
    }).add(instruction);

    let signature: string;
    if (walletProvider.signAndSendTransaction) {
      signature = (await walletProvider.signAndSendTransaction(transaction)).signature;
    } else if (walletProvider.signTransaction) {
      const signed = await walletProvider.signTransaction(transaction);
      signature = await connection.sendRawTransaction(signed.serialize());
    } else {
      throw new Error("This wallet cannot sign Solana transactions from the browser.");
    }

    const confirmation = await connection.confirmTransaction(
      { signature, ...latest },
      "confirmed",
    );
    if (confirmation.value.err) {
      throw new Error(
        `The program rejected this action: ${JSON.stringify(confirmation.value.err)}`,
      );
    }
    setResult({ label, signature });
    return signature;
  }

  async function runAction(label: string, action: () => Promise<void>) {
    if (busy) return;
    setBusy(label);
    setError(null);
    setResult(null);
    try {
      await action();
    } catch (caught) {
      const message =
        caught instanceof Error ? caught.message : "The action could not be completed.";
      setError(
        message.includes("User rejected")
          ? "The wallet transaction was not approved."
          : message,
      );
    } finally {
      setBusy(null);
    }
  }

  async function createTrade() {
    if (!wallet) throw new Error("Connect the seller wallet first.");
    const seller = new PublicKey(wallet);
    const buyer = publicKey(create.buyer, "buyer wallet address");
    const assetMint = publicKey(create.assetMint, "asset mint address");
    const paymentMint = publicKey(create.paymentMint, "payment mint address");
    const assetAmount = parsePositiveInteger(create.assetAmount, "Asset amount");
    const paymentAmount = parsePositiveInteger(create.paymentAmount, "Payment amount");
    const expiryHours = Number(create.expiryHours);
    if (!Number.isFinite(expiryHours) || expiryHours <= 0 || expiryHours > 168) {
      throw new Error("Expiry must be between 0 and 168 hours.");
    }
    const tradeId = BigInt(Date.now());
    const expiry = BigInt(Math.floor(Date.now() / 1000) + Math.round(expiryHours * 3600));
    const derived = deriveTrade(seller, tradeId);
    const instruction = new TransactionInstruction({
      programId: PROGRAM_ID,
      keys: [
        { pubkey: seller, isSigner: true, isWritable: true },
        { pubkey: buyer, isSigner: false, isWritable: false },
        { pubkey: assetMint, isSigner: false, isWritable: false },
        { pubkey: paymentMint, isSigner: false, isWritable: false },
        { pubkey: derived.trade, isSigner: false, isWritable: true },
        { pubkey: derived.assetVault, isSigner: false, isWritable: true },
        { pubkey: derived.paymentVault, isSigner: false, isWritable: true },
        { pubkey: TOKEN_PROGRAM_ID, isSigner: false, isWritable: false },
        { pubkey: SystemProgram.programId, isSigner: false, isWritable: false },
        { pubkey: SYSVAR_RENT_PUBKEY, isSigner: false, isWritable: false },
      ],
      data: Buffer.from(
        bytes(
          await discriminator("create_trade"),
          u64(tradeId),
          u64(assetAmount),
          u64(paymentAmount),
          i64(expiry),
        ),
      ),
    });
    await send("Trade created", instruction);
    setManage((draft) => ({ ...draft, seller: wallet, tradeId: tradeId.toString() }));
    await inspectTrade(wallet, tradeId.toString());
  }

  async function tradeContext() {
    const seller = publicKey(manage.seller, "seller wallet address");
    const tradeId = parsePositiveInteger(manage.tradeId, "Trade ID");
    return { seller, tradeId, ...deriveTrade(seller, tradeId) };
  }

  async function inspectTrade(
    sellerValue = manage.seller,
    tradeIdValue = manage.tradeId,
  ) {
    const seller = publicKey(sellerValue, "seller wallet address");
    const tradeId = parsePositiveInteger(tradeIdValue, "Trade ID");
    const derived = deriveTrade(seller, tradeId);
    const info = await connection.getAccountInfo(derived.trade, "confirmed");
    if (!info || info.data.length < 173)
      throw new Error("No Viel DVP trade was found for this seller and trade ID.");
    const data = new Uint8Array(info.data);
    setState({
      tradeId: readU64(data, 8),
      seller: new PublicKey(data.slice(16, 48)).toBase58(),
      buyer: new PublicKey(data.slice(48, 80)).toBase58(),
      assetMint: new PublicKey(data.slice(80, 112)).toBase58(),
      paymentMint: new PublicKey(data.slice(112, 144)).toBase58(),
      assetAmount: readU64(data, 144),
      paymentAmount: readU64(data, 152),
      expiry: readI64(data, 160),
      assetDeposited: data[168] === 1,
      paymentDeposited: data[169] === 1,
      settled: data[170] === 1,
      cancelled: data[171] === 1,
      assetVaultBalance: await vaultBalance(connection, derived.assetVault),
      paymentVaultBalance: await vaultBalance(connection, derived.paymentVault),
    });
  }

  async function depositAsset() {
    if (!wallet) throw new Error("Connect the seller wallet first.");
    const context = await tradeContext();
    const source = publicKey(manage.sellerAssetAccount, "seller asset token account");
    const instruction = new TransactionInstruction({
      programId: PROGRAM_ID,
      keys: [
        { pubkey: new PublicKey(wallet), isSigner: true, isWritable: true },
        { pubkey: context.trade, isSigner: false, isWritable: true },
        { pubkey: source, isSigner: false, isWritable: true },
        { pubkey: context.assetVault, isSigner: false, isWritable: true },
        { pubkey: TOKEN_PROGRAM_ID, isSigner: false, isWritable: false },
      ],
      data: Buffer.from(await discriminator("deposit_asset")),
    });
    await send("Asset deposited", instruction);
    await inspectTrade();
  }

  async function depositPayment() {
    if (!wallet) throw new Error("Connect the buyer wallet first.");
    const context = await tradeContext();
    const source = publicKey(manage.buyerPaymentAccount, "buyer payment token account");
    const instruction = new TransactionInstruction({
      programId: PROGRAM_ID,
      keys: [
        { pubkey: new PublicKey(wallet), isSigner: true, isWritable: true },
        { pubkey: context.trade, isSigner: false, isWritable: true },
        { pubkey: source, isSigner: false, isWritable: true },
        { pubkey: context.paymentVault, isSigner: false, isWritable: true },
        { pubkey: TOKEN_PROGRAM_ID, isSigner: false, isWritable: false },
      ],
      data: Buffer.from(await discriminator("deposit_payment")),
    });
    await send("Payment deposited", instruction);
    await inspectTrade();
  }

  async function settleTrade() {
    if (!wallet) throw new Error("Connect a wallet to execute settlement.");
    const context = await tradeContext();
    const buyerAsset = publicKey(manage.buyerAssetAccount, "buyer asset token account");
    const sellerPayment = publicKey(
      manage.sellerPaymentAccount,
      "seller payment token account",
    );
    const instruction = new TransactionInstruction({
      programId: PROGRAM_ID,
      keys: [
        { pubkey: new PublicKey(wallet), isSigner: true, isWritable: false },
        { pubkey: context.trade, isSigner: false, isWritable: true },
        { pubkey: context.assetVault, isSigner: false, isWritable: true },
        { pubkey: context.paymentVault, isSigner: false, isWritable: true },
        { pubkey: buyerAsset, isSigner: false, isWritable: true },
        { pubkey: sellerPayment, isSigner: false, isWritable: true },
        { pubkey: TOKEN_PROGRAM_ID, isSigner: false, isWritable: false },
      ],
      data: Buffer.from(await discriminator("settle_trade")),
    });
    await send("Trade settled atomically", instruction);
    await inspectTrade();
  }

  async function cancelTrade() {
    if (!wallet) throw new Error("Connect the seller wallet first.");
    const context = await tradeContext();
    const sellerAsset = publicKey(
      manage.sellerAssetAccount,
      "seller asset token account",
    );
    const buyerPayment = publicKey(
      manage.buyerPaymentAccount,
      "buyer payment token account",
    );
    const instruction = new TransactionInstruction({
      programId: PROGRAM_ID,
      keys: [
        { pubkey: new PublicKey(wallet), isSigner: true, isWritable: true },
        { pubkey: context.trade, isSigner: false, isWritable: true },
        { pubkey: context.assetVault, isSigner: false, isWritable: true },
        { pubkey: context.paymentVault, isSigner: false, isWritable: true },
        { pubkey: sellerAsset, isSigner: false, isWritable: true },
        { pubkey: buyerPayment, isSigner: false, isWritable: true },
        { pubkey: TOKEN_PROGRAM_ID, isSigner: false, isWritable: false },
      ],
      data: Buffer.from(await discriminator("cancel_trade")),
    });
    await send("Trade cancelled and deposits returned", instruction);
    await inspectTrade();
  }

  return (
    <section className={styles.workspace} aria-label="Live devnet workspace">
      <div className={`card card--raised ${styles.statusBar}`}>
        <div className={styles.statusText}>
          <p className="label-caps">Wallet and program</p>
          <p className={wallet ? "address" : "body-secondary"}>
            {wallet ?? "No wallet connected"}
          </p>
          <p className={`address ${styles.program}`}>Program: {PROGRAM_ID.toBase58()}</p>
        </div>
        {wallet ? (
          <button type="button" className="btn btn--secondary" onClick={disconnectWallet}>
            Disconnect
          </button>
        ) : (
          <button type="button" className="btn btn--primary" onClick={connectWallet}>
            Connect Solana wallet
          </button>
        )}
      </div>

      <div className={styles.panelGrid}>
        <section className="card">
          <div className={styles.sectionTitle}>
            <div className="stack">
              <h2 className="heading">1. Create trade</h2>
              <p className="body-secondary">The connected wallet becomes the seller.</p>
            </div>
            <span className="badge badge--neutral">Seller</span>
          </div>
          <div className="form-grid">
            <Field label="Buyer wallet">
              <input
                className="field__control"
                value={create.buyer}
                onChange={(event) => setCreateField("buyer", event.target.value)}
                placeholder="Solana wallet address"
              />
            </Field>
            <Field label="Asset mint">
              <input
                className="field__control"
                value={create.assetMint}
                onChange={(event) => setCreateField("assetMint", event.target.value)}
                placeholder="Token mint address"
              />
            </Field>
            <Field label="Payment mint">
              <input
                className="field__control"
                value={create.paymentMint}
                onChange={(event) => setCreateField("paymentMint", event.target.value)}
                placeholder="Token mint address"
              />
            </Field>
            <Field label="Asset amount (base units)">
              <input
                className="field__control"
                inputMode="numeric"
                value={create.assetAmount}
                onChange={(event) => setCreateField("assetAmount", event.target.value)}
              />
            </Field>
            <Field label="Payment amount (base units)">
              <input
                className="field__control"
                inputMode="numeric"
                value={create.paymentAmount}
                onChange={(event) => setCreateField("paymentAmount", event.target.value)}
              />
            </Field>
            <Field label="Expires in hours">
              <input
                className="field__control"
                inputMode="decimal"
                value={create.expiryHours}
                onChange={(event) => setCreateField("expiryHours", event.target.value)}
              />
            </Field>
          </div>
          <div className="form-actions" style={{ marginTop: "var(--space-5)" }}>
            <button
              type="button"
              className="btn btn--primary"
              disabled={!wallet || Boolean(busy)}
              onClick={() => runAction("Creating trade", createTrade)}
            >
              {busy === "Creating trade" ? "Waiting for wallet…" : "Create on devnet"}
            </button>
          </div>
        </section>

        <section className="card">
          <div className={styles.sectionTitle}>
            <div className="stack">
              <h2 className="heading">2. Load trade</h2>
              <p className="body-secondary">
                Use the seller address and numeric trade ID.
              </p>
            </div>
            <span className="badge badge--neutral">Either party</span>
          </div>
          <div className="form-grid">
            <Field label="Seller wallet">
              <input
                className="field__control"
                value={manage.seller}
                onChange={(event) => setManageField("seller", event.target.value)}
                placeholder="Seller address"
              />
            </Field>
            <Field label="Trade ID">
              <input
                className="field__control"
                inputMode="numeric"
                value={manage.tradeId}
                onChange={(event) => setManageField("tradeId", event.target.value)}
                placeholder="Created automatically"
              />
            </Field>
          </div>
          <div className="form-actions" style={{ marginTop: "var(--space-5)" }}>
            <button
              type="button"
              className="btn btn--secondary"
              disabled={Boolean(busy)}
              onClick={() => runAction("Loading trade", () => inspectTrade())}
            >
              {busy === "Loading trade" ? "Loading…" : "Load on-chain state"}
            </button>
          </div>
        </section>

        <section className={`card ${styles.fullWidth}`}>
          <div className={styles.sectionTitle}>
            <div className="stack">
              <h2 className="heading">3. Fund or complete</h2>
              <p className="body-secondary">
                Enter the token accounts needed for the action you are taking.
              </p>
            </div>
          </div>
          <div className="form-grid">
            <Field label="Seller asset token account">
              <input
                className="field__control"
                value={manage.sellerAssetAccount}
                onChange={(event) =>
                  setManageField("sellerAssetAccount", event.target.value)
                }
              />
            </Field>
            <Field label="Buyer payment token account">
              <input
                className="field__control"
                value={manage.buyerPaymentAccount}
                onChange={(event) =>
                  setManageField("buyerPaymentAccount", event.target.value)
                }
              />
            </Field>
            <Field label="Buyer asset token account">
              <input
                className="field__control"
                value={manage.buyerAssetAccount}
                onChange={(event) =>
                  setManageField("buyerAssetAccount", event.target.value)
                }
              />
            </Field>
            <Field label="Seller payment token account">
              <input
                className="field__control"
                value={manage.sellerPaymentAccount}
                onChange={(event) =>
                  setManageField("sellerPaymentAccount", event.target.value)
                }
              />
            </Field>
          </div>
          <p className={styles.helper} style={{ marginTop: "var(--space-4)" }}>
            Asset deposit must be signed by the seller; payment deposit by the buyer;
            cancellation by the seller. Either party may submit settlement after both
            deposits exist.
          </p>
          <div className={styles.actionGrid} style={{ marginTop: "var(--space-5)" }}>
            <button
              type="button"
              className="btn btn--secondary"
              disabled={!wallet || Boolean(busy)}
              onClick={() => runAction("Depositing asset", depositAsset)}
            >
              Deposit asset
            </button>
            <button
              type="button"
              className="btn btn--secondary"
              disabled={!wallet || Boolean(busy)}
              onClick={() => runAction("Depositing payment", depositPayment)}
            >
              Deposit payment
            </button>
            <button
              type="button"
              className="btn btn--primary"
              disabled={!wallet || Boolean(busy)}
              onClick={() => runAction("Settling trade", settleTrade)}
            >
              Settle atomically
            </button>
            <button
              type="button"
              className="btn btn--quiet"
              disabled={!wallet || Boolean(busy)}
              onClick={() => runAction("Cancelling trade", cancelTrade)}
            >
              Cancel and refund
            </button>
          </div>
        </section>
      </div>

      {error ? (
        <div className={styles.error} role="alert">
          {error}
        </div>
      ) : null}
      {result ? (
        <div className={styles.result} role="status">
          <strong>{result.label}.</strong>{" "}
          <a
            href={`${EXPLORER}/tx/${result.signature}?cluster=devnet`}
            target="_blank"
            rel="noreferrer"
            className="mono"
          >
            View transaction in Solana Explorer ↗
          </a>
        </div>
      ) : null}

      {state ? (
        <section className="card card--accent stack-5">
          <div className="row row--between row--wrap">
            <h2 className="heading">Current on-chain state</h2>
            <a
              href={`${EXPLORER}/address/${deriveTrade(new PublicKey(state.seller), BigInt(state.tradeId)).trade.toBase58()}?cluster=devnet`}
              target="_blank"
              rel="noreferrer"
              className="btn btn--quiet"
            >
              Open trade account ↗
            </a>
          </div>
          <div className={styles.stateGrid}>
            <State label="Asset deposited" value={state.assetDeposited ? "Yes" : "No"} />
            <State
              label="Payment deposited"
              value={state.paymentDeposited ? "Yes" : "No"}
            />
            <State label="Settled" value={state.settled ? "Yes" : "No"} />
            <State label="Cancelled" value={state.cancelled ? "Yes" : "No"} />
            <State label="Asset vault" value={state.assetVaultBalance} />
            <State label="Payment vault" value={state.paymentVaultBalance} />
          </div>
          <div className="form-grid">
            <p className="address">
              <strong>Buyer:</strong> {state.buyer}
            </p>
            <p className="address">
              <strong>Asset mint:</strong> {state.assetMint}
            </p>
            <p className="address">
              <strong>Payment mint:</strong> {state.paymentMint}
            </p>
            <p className="address">
              <strong>Amounts:</strong> {state.assetAmount} asset / {state.paymentAmount}{" "}
              payment base units
            </p>
          </div>
        </section>
      ) : null}
    </section>
  );
}

function Field({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <label className="field">
      <span className="field__label">{label}</span>
      {children}
    </label>
  );
}

function State({ label, value }: { label: string; value: string }) {
  return (
    <div className={styles.stateItem}>
      <p className={styles.stateLabel}>{label}</p>
      <p className={styles.stateValue}>{value}</p>
    </div>
  );
}
