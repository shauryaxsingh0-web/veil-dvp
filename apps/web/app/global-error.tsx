"use client";

/**
 * The last resort: an error in the root layout itself. It must render its own
 * <html> and <body>, and cannot rely on the design system having loaded.
 */
export default function GlobalError({ reset }: { error: Error; reset: () => void }) {
  return (
    <html lang="en-GB">
      <body
        style={{
          fontFamily: "ui-sans-serif, system-ui, sans-serif",
          background: "#fbfaf7",
          color: "#171613",
          margin: 0,
          display: "grid",
          placeItems: "center",
          minHeight: "100dvh",
          padding: "2rem",
        }}
      >
        <div style={{ maxWidth: "26rem", textAlign: "center" }}>
          <h1 style={{ fontSize: "1.5rem", marginBottom: "0.75rem" }}>
            Veil could not start
          </h1>
          <p style={{ color: "#57544c", marginBottom: "1.5rem" }}>
            Nothing was submitted and no settlement was changed.
          </p>
          <button
            type="button"
            onClick={reset}
            style={{
              padding: "0.75rem 1.5rem",
              borderRadius: "10px",
              border: "none",
              background: "#14614a",
              color: "#fff",
              fontWeight: 600,
              cursor: "pointer",
            }}
          >
            Try again
          </button>
        </div>
      </body>
    </html>
  );
}
