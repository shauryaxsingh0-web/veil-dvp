import type { Stage } from "@/lib/domain";
import { formatTimestamp } from "@/lib/format";

const MARK: Record<Stage["state"], string> = {
  done: "✓",
  active: "•",
  pending: "",
  failed: "✕",
};

/**
 * The seven-step product journey.
 *
 * Each step says where it happened and whether what it moved was public or
 * protected — the two facts a user actually needs, in place of the protocol
 * vocabulary that would otherwise have to be explained.
 */
export function Timeline({ stages }: { readonly stages: readonly Stage[] }) {
  return (
    <ol className="timeline">
      {stages.map((stage) => (
        <li key={stage.id} className="timeline__item" data-state={stage.state}>
          <span className="timeline__marker" aria-hidden="true">
            {MARK[stage.state]}
          </span>
          <div>
            <p className="timeline__title">
              {stage.title}
              <span className="sr-only">
                {" — "}
                {stage.state === "done"
                  ? "completed"
                  : stage.state === "active"
                    ? "in progress"
                    : stage.state === "failed"
                      ? "failed"
                      : "not started yet"}
              </span>
            </p>
            <p className="timeline__note">{stage.note}</p>
            <div className="timeline__tags">
              <span className="badge badge--neutral">
                {stage.where === "on-chain" ? "On Solana" : "Before Solana"}
              </span>
              <span
                className={`badge badge--${stage.visibility === "protected" ? "positive" : "neutral"}`}
              >
                {stage.visibility === "protected"
                  ? "Amount protected"
                  : "Visible to everyone"}
              </span>
              {stage.at ? (
                <span className="meta">{formatTimestamp(stage.at)}</span>
              ) : null}
            </div>
          </div>
        </li>
      ))}
    </ol>
  );
}
