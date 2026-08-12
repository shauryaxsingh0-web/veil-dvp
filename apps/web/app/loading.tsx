/**
 * Route-level loading. Skeletons match the real layout's dimensions so the
 * page does not shift when content arrives.
 */
export default function Loading() {
  return (
    <div className="page stack-7" aria-busy="true" aria-live="polite">
      <span className="sr-only">Loading</span>
      <div className="stack-5">
        <div
          className="skeleton"
          style={{ height: "2.5rem", width: "min(28rem, 90%)" }}
        />
        <div
          className="skeleton"
          style={{ height: "1.25rem", width: "min(20rem, 70%)" }}
        />
        <div
          className="skeleton"
          style={{ height: "3rem", width: "12rem", borderRadius: "var(--radius-lg)" }}
        />
      </div>
      <div className="tiles">
        {[0, 1, 2].map((i) => (
          <div
            key={i}
            className="skeleton"
            style={{ height: "7.5rem", borderRadius: "var(--radius-lg)" }}
          />
        ))}
      </div>
      <div
        className="skeleton"
        style={{ height: "16rem", borderRadius: "var(--radius-lg)" }}
      />
    </div>
  );
}
