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

function shortAddress(value: string): string {
  return `${value.slice(0, 6)}…${value.slice(-6)}`;
}

function formatExpiry(value: string): string {
  const date = new Date(Number(value) * 1000);
  return Number.isNaN(date.getTime()) ? "Unavailable" : date.toLocaleString();
}

function tradeStatus(state: TradeState): string {
  if (state.settled) return "Settled";
  if (state.cancelled) return "Cancelled";
  if (state.assetDeposited && state.paymentDeposited) return "Ready to settle";
  if (state.assetDeposited || state.paymentDeposited) return "Partially funded";
  return "Awaiting funding";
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
      <div className={styles.connectionCard}>
        <div className={styles.connectionIdentity}>
          <span
            className={`${styles.connectionIcon} ${wallet ? styles.connected : ""}`}
            aria-hidden="true"
          >
            {wallet ? "✓" : "V"}
          </span>
          <div className={styles.statusText}>
            <p className="label-caps">
              {wallet ? "Wallet connected" : "Begin a live devnet session"}
            </p>
            <p className={styles.walletValue} title={wallet ?? undefined}>
              {wallet ? shortAddress(wallet) : "Connect a test wallet to sign actions"}
            </p>
          </div>
        </div>
        <div className={styles.connectionActions}>
          <a
            href={`${EXPLORER}/address/${PROGRAM_ID.toBase58()}?cluster=devnet`}
            target="_blank"
            rel="noreferrer"
            className={styles.programLink}
            title={PROGRAM_ID.toBase58()}
          >
            <span>Deployed program</span>
            <span className={`address ${styles.programAddress}`}>
              {PROGRAM_ID.toBase58()}
            </span>
            <span aria-hidden="true">↗</span>
          </a>
          {wallet ? (
            <button
              type="button"
              className="btn btn--secondary"
              onClick={disconnectWallet}
            >
              Disconnect
            </button>
          ) : (
            <button type="button" className="btn btn--primary" onClick={connectWallet}>
              Connect Solana wallet
            </button>
          )}
        </div>
      </div>

      <div className={styles.panelGrid}>
        <section className={`card ${styles.primaryPanel}`}>
          <div className={styles.sectionTitle}>
            <div className={styles.titleGroup}>
              <span className={styles.sectionNumber}>01</span>
              <div className="stack">
                <p className="label-caps">New settlement instruction</p>
                <h2 className="heading">Define the trade</h2>
                <p className="body-secondary">
                  The connected wallet is the seller and controls these terms.
                </p>
              </div>
            </div>
            <span className="badge badge--positive">Seller signs</span>
          </div>
          <div className={styles.formSection}>
            <Field label="Buyer wallet" hint="The counterparty receiving the asset">
              <input
                className="field__control"
                value={create.buyer}
                onChange={(event) => setCreateField("buyer", event.target.value)}
                placeholder="Solana wallet address"
              />
            </Field>
            <Field label="Asset mint" hint="Test token representing the asset leg">
              <input
                className="field__control"
                value={create.assetMint}
                onChange={(event) => setCreateField("assetMint", event.target.value)}
                placeholder="Token mint address"
              />
            </Field>
            <Field label="Payment mint" hint="Test token used for the cash leg">
              <input
                className="field__control"
                value={create.paymentMint}
                onChange={(event) => setCreateField("paymentMint", event.target.value)}
                placeholder="Token mint address"
              />
            </Field>
            <Field label="Asset amount" hint="Enter token base units">
              <input
                className="field__control"
                inputMode="numeric"
                value={create.assetAmount}
                onChange={(event) => setCreateField("assetAmount", event.target.value)}
              />
            </Field>
            <Field label="Payment amount" hint="Enter token base units">
              <input
                className="field__control"
                inputMode="numeric"
                value={create.paymentAmount}
                onChange={(event) => setCreateField("paymentAmount", event.target.value)}
              />
            </Field>
            <Field label="Settlement window" hint="Between 1 and 168 hours">
              <input
                className="field__control"
                inputMode="decimal"
                value={create.expiryHours}
                onChange={(event) => setCreateField("expiryHours", event.target.value)}
              />
            </Field>
          </div>
          <div className={styles.primaryAction}>
            <button
              type="button"
              className="btn btn--primary btn--lg btn--full"
              disabled={!wallet || Boolean(busy)}
              onClick={() => runAction("Creating trade", createTrade)}
            >
              {busy === "Creating trade" ? (
                <span className="btn__spinner" aria-hidden="true" />
              ) : null}
              {busy === "Creating trade" ? "Waiting for wallet…" : "Create on devnet"}
            </button>
            <p className={styles.actionHint}>
              Your wallet will show the full transaction before anything is submitted.
            </p>
          </div>
        </section>

        <section className={`card ${styles.referencePanel}`}>
          <div className={styles.sectionTitle}>
            <div className={styles.titleGroup}>
              <span className={styles.sectionNumber}>02</span>
              <div className="stack">
                <p className="label-caps">Existing instruction</p>
                <h2 className="heading">Open a trade</h2>
                <p className="body-secondary">
                  Retrieve its current state directly from Solana.
                </p>
              </div>
            </div>
          </div>
          <div className={styles.lookupFields}>
            <Field label="Seller wallet" hint="Creator of the settlement instruction">
              <input
                className="field__control"
                value={manage.seller}
                onChange={(event) => setManageField("seller", event.target.value)}
                placeholder="Seller address"
              />
            </Field>
            <Field label="Trade ID" hint="Generated when a trade is created">
              <input
                className="field__control"
                inputMode="numeric"
                value={manage.tradeId}
                onChange={(event) => setManageField("tradeId", event.target.value)}
                placeholder="Numeric trade ID"
              />
            </Field>
          </div>
          <button
            type="button"
            className="btn btn--secondary btn--full"
            disabled={Boolean(busy)}
            onClick={() => runAction("Loading trade", () => inspectTrade())}
          >
            {busy === "Loading trade" ? (
              <span className="btn__spinner" aria-hidden="true" />
            ) : null}
            {busy === "Loading trade" ? "Reading Solana…" : "Load on-chain state"}
          </button>
          <div className={styles.referenceNote}>
            <span aria-hidden="true">✓</span>
            <p>
              State is read from the deployed program—not from a private Viel database.
            </p>
          </div>
        </section>

        <section className={`card ${styles.operationsPanel} ${styles.fullWidth}`}>
          <div className={styles.sectionTitle}>
            <div className={styles.titleGroup}>
              <span className={styles.sectionNumber}>03</span>
              <div className="stack">
                <p className="label-caps">Settlement operations</p>
                <h2 className="heading">Fund and complete</h2>
                <p className="body-secondary">
                  Provide each party&apos;s test-token accounts, then submit the relevant
                  wallet-approved action.
                </p>
              </div>
            </div>
            <span className="badge badge--neutral">Either party</span>
          </div>

          <div className={styles.partyGrid}>
            <section className={styles.partyBlock} aria-labelledby="seller-accounts">
              <div className={styles.partyHeading}>
                <span className={styles.partyMark}>S</span>
                <div>
                  <h3 id="seller-accounts">Seller accounts</h3>
                  <p>Delivers the asset, receives the payment</p>
                </div>
              </div>
              <div className={styles.partyFields}>
                <Field label="Asset account" hint="Source for the asset deposit">
                  <input
                    className="field__control"
                    value={manage.sellerAssetAccount}
                    onChange={(event) =>
                      setManageField("sellerAssetAccount", event.target.value)
                    }
                    placeholder="Seller token account"
                  />
                </Field>
                <Field label="Payment account" hint="Destination after settlement">
                  <input
                    className="field__control"
                    value={manage.sellerPaymentAccount}
                    onChange={(event) =>
                      setManageField("sellerPaymentAccount", event.target.value)
                    }
                    placeholder="Seller token account"
                  />
                </Field>
              </div>
            </section>

            <section className={styles.partyBlock} aria-labelledby="buyer-accounts">
              <div className={styles.partyHeading}>
                <span className={`${styles.partyMark} ${styles.buyerMark}`}>B</span>
                <div>
                  <h3 id="buyer-accounts">Buyer accounts</h3>
                  <p>Delivers the payment, receives the asset</p>
                </div>
              </div>
              <div className={styles.partyFields}>
                <Field label="Payment account" hint="Source for the payment deposit">
                  <input
                    className="field__control"
                    value={manage.buyerPaymentAccount}
                    onChange={(event) =>
                      setManageField("buyerPaymentAccount", event.target.value)
                    }
                    placeholder="Buyer token account"
                  />
                </Field>
                <Field label="Asset account" hint="Destination after settlement">
                  <input
                    className="field__control"
                    value={manage.buyerAssetAccount}
                    onChange={(event) =>
                      setManageField("buyerAssetAccount", event.target.value)
                    }
                    placeholder="Buyer token account"
                  />
                </Field>
              </div>
            </section>
          </div>

          <div className={styles.authorisationNote}>
            <strong>Authorisation rules</strong>
            <p>
              The seller funds or cancels the asset leg. The buyer funds the payment leg.
              Once both deposits exist, either party can trigger the atomic swap.
            </p>
          </div>

          <div className={styles.actionGrid}>
            <button
              type="button"
              className="btn btn--secondary"
              disabled={!wallet || Boolean(busy)}
              onClick={() => runAction("Depositing asset", depositAsset)}
            >
              {busy === "Depositing asset" ? "Awaiting seller…" : "Deposit asset"}
            </button>
            <button
              type="button"
              className="btn btn--secondary"
              disabled={!wallet || Boolean(busy)}
              onClick={() => runAction("Depositing payment", depositPayment)}
            >
              {busy === "Depositing payment" ? "Awaiting buyer…" : "Deposit payment"}
            </button>
            <button
              type="button"
              className="btn btn--primary"
              disabled={!wallet || Boolean(busy)}
              onClick={() => runAction("Settling trade", settleTrade)}
            >
              {busy === "Settling trade" ? "Settling…" : "Settle atomically"}
            </button>
            <button
              type="button"
              className="btn btn--quiet"
              disabled={!wallet || Boolean(busy)}
              onClick={() => runAction("Cancelling trade", cancelTrade)}
            >
              {busy === "Cancelling trade" ? "Cancelling…" : "Cancel and refund"}
            </button>
          </div>
        </section>
      </div>

      {error ? (
        <div className={styles.error} role="alert" aria-live="assertive">
          <span aria-hidden="true">!</span>
          <div>
            <strong>Action not completed</strong>
            <p>{error}</p>
          </div>
        </div>
      ) : null}
      {result ? (
        <div className={styles.result} role="status" aria-live="polite">
          <span aria-hidden="true">✓</span>
          <div>
            <strong>{result.label}</strong>
            <p>The transaction is confirmed on Solana devnet.</p>
          </div>
          <a
            href={`${EXPLORER}/tx/${result.signature}?cluster=devnet`}
            target="_blank"
            rel="noreferrer"
          >
            Verify in Explorer ↗
          </a>
        </div>
      ) : null}

      {state ? (
        <section className={`card card--accent ${styles.stateCard}`}>
          <div className={styles.stateHeader}>
            <div>
              <p className="label-caps">Live on-chain record</p>
              <h2 className="heading">Trade {state.tradeId}</h2>
            </div>
            <span className="badge badge--positive">{tradeStatus(state)}</span>
            <a
              href={`${EXPLORER}/address/${deriveTrade(new PublicKey(state.seller), BigInt(state.tradeId)).trade.toBase58()}?cluster=devnet`}
              target="_blank"
              rel="noreferrer"
              className="btn btn--secondary"
            >
              Open trade account ↗
            </a>
          </div>

          <div className={styles.lifecycle} aria-label="Trade lifecycle">
            <LifecycleStep label="Asset reserved" done={state.assetDeposited} />
            <LifecycleStep label="Payment reserved" done={state.paymentDeposited} />
            <LifecycleStep label="Atomic exchange" done={state.settled} />
            <LifecycleStep label="Refunded" done={state.cancelled} />
          </div>

          <div className={styles.stateGrid}>
            <State label="Asset amount" value={state.assetAmount} />
            <State label="Payment amount" value={state.paymentAmount} />
            <State label="Asset vault balance" value={state.assetVaultBalance} />
            <State label="Payment vault balance" value={state.paymentVaultBalance} />
            <State label="Expiry" value={formatExpiry(state.expiry)} />
          </div>

          <div className={styles.recordDetails}>
            <Record label="Seller" value={state.seller} />
            <Record label="Buyer" value={state.buyer} />
            <Record label="Asset mint" value={state.assetMint} />
            <Record label="Payment mint" value={state.paymentMint} />
          </div>
        </section>
      ) : null}
    </section>
  );
}

function Field({
  label,
  hint,
  children,
}: {
  label: string;
  hint?: string;
  children: React.ReactNode;
}) {
  return (
    <label className="field">
      <span className="field__label">{label}</span>
      {children}
      {hint ? <span className={styles.fieldHint}>{hint}</span> : null}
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

function LifecycleStep({ label, done }: { label: string; done: boolean }) {
  return (
    <div className={`${styles.lifecycleStep} ${done ? styles.lifecycleDone : ""}`}>
      <span aria-hidden="true">{done ? "✓" : "·"}</span>
      <p>{label}</p>
    </div>
  );
}

function Record({ label, value }: { label: string; value: string }) {
  return (
    <div className={styles.record}>
      <span>{label}</span>
      <p className="address" title={value}>
        {value}
      </p>
    </div>
  );
}
