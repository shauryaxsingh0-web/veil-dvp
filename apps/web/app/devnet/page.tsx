import type { Metadata } from "next";
import { LiveDevnetWorkspace } from "./LiveDevnetWorkspace";
import styles from "./page.module.css";

export const metadata: Metadata = {
  title: "Live devnet workspace",
  description:
    "Connect a Solana wallet and operate the deployed Viel DVP prototype on devnet using test tokens only.",
};

export default function DevnetPage() {
  return (
    <div className={`page ${styles.page}`}>
      <section className={styles.hero}>
        <div className={styles.heroCopy}>
          <div className={styles.liveLabel}>
            <span className={styles.liveDot} aria-hidden="true" />
            Public test network
          </div>
          <h1 className={styles.heroTitle}>
            Atomic settlement, operated from your wallet
          </h1>
          <p className={styles.heroLede}>
            Create a delivery-versus-payment instruction, reserve both token legs and
            exchange them in one indivisible Solana transaction. Every action is
            independently verifiable on devnet.
          </p>
        </div>

        <ol className={styles.journey} aria-label="Settlement journey">
          <li>
            <span>01</span>
            <strong>Define</strong>
            <small>Set parties, assets and terms</small>
          </li>
          <li>
            <span>02</span>
            <strong>Reserve</strong>
            <small>Fund both protected vaults</small>
          </li>
          <li>
            <span>03</span>
            <strong>Settle</strong>
            <small>Exchange both legs atomically</small>
          </li>
        </ol>

        <div className={styles.safetyNote}>
          <span aria-hidden="true">i</span>
          <p>
            <strong>Devnet only.</strong> Use test tokens and a test wallet only. The
            program is unaudited and is not intended for real assets or money.
          </p>
        </div>
      </section>

      <LiveDevnetWorkspace />
    </div>
  );
}
