/**
 * The disclaimer is in the footer of every page, not buried on an About screen.
 * It is the single most important sentence in the product.
 */
export function Footer() {
  return (
    <footer className="footer">
      <div className="footer__inner">
        <p>
          Veil is an unaudited predeployment prototype. It is not currently intended for
          real assets or real money.
        </p>
        <p>Simulated frontend · mock assets · local testing only</p>
      </div>
    </footer>
  );
}
