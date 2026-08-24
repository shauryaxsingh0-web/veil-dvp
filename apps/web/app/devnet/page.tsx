import type { Metadata } from "next";
import { LiveDevnetWorkspace } from "./LiveDevnetWorkspace";

export const metadata: Metadata = {
  title: "Live devnet workspace",
  description:
    "Connect a Solana wallet and operate the deployed Viel DVP prototype on devnet using test tokens only.",
};

export default function DevnetPage() {
  return (
    <div className="page stack-7">
      <section className="stack-5">
        <div className="stack">
          <span className="badge badge--positive">Live Solana devnet</span>
          <h1 className="display">Operate the deployed DVP program</h1>
          <p className="lede">
            Connect a Solana wallet to create, fund, settle or cancel a
            delivery-versus-payment trade using test tokens. Every signed action is
            submitted to the public devnet and can be checked independently in Solana
            Explorer.
          </p>
        </div>
        <div className="note note--caution">
          <span className="note__icon" aria-hidden="true">
            !
          </span>
          <p>
            Devnet only. The program is unaudited and must not be used with real assets,
            real money or a mainnet wallet containing valuable tokens.
          </p>
        </div>
      </section>

      <LiveDevnetWorkspace />
    </div>
  );
}
