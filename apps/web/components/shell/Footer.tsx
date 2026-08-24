/**
 * The disclaimer is in the footer of every page, not buried on an About screen.
 * It is the single most important sentence in the product.
 */
export function Footer() {
  return (
    <footer className="footer">
      <div className="footer__inner">
        <p>
          Viel DVP is an unaudited prototype. Its live workspace is limited to Solana
          devnet and test tokens; it is not intended for real assets or real money.
        </p>
        <p>Simulated walkthrough · public devnet proof · no mainnet support</p>
      </div>
    </footer>
  );
}
