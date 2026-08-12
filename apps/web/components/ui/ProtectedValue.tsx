"use client";

import { useState } from "react";
import { Button } from "@/components/ui/Button";
import { formatAmount } from "@/lib/format";
import type { TokenAmount } from "@/lib/domain";

/**
 * A payment amount the protocol keeps confidential.
 *
 * Masked by default, everywhere, always. Revealing is a deliberate local action
 * by the person holding the key, and what is revealed:
 *
 *   - never enters the URL,
 *   - never enters browser storage,
 *   - is never logged or sent to analytics,
 *   - is dropped from memory the moment the component unmounts or is hidden.
 *
 * `onReveal` is an async fetch rather than a prop holding the value, so the
 * plaintext cannot arrive inside the object that populated the page.
 */
export function ProtectedValue({
  onReveal,
  label = "Private agreed payment",
  canReveal = true,
  unavailableNote = "Only the parties can reveal this",
}: {
  readonly onReveal: () => Promise<TokenAmount | undefined>;
  readonly label?: string;
  readonly canReveal?: boolean;
  /** Shown in place of the reveal control when `canReveal` is false. */
  readonly unavailableNote?: string;
}) {
  const [value, setValue] = useState<TokenAmount | undefined>(undefined);
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState(false);

  async function reveal() {
    setBusy(true);
    setFailed(false);
    try {
      const revealed = await onReveal();
      if (revealed) setValue(revealed);
      else setFailed(true);
    } catch {
      // Deliberately no error detail: an exception around a confidential value
      // must not carry that value into a console or a report.
      setFailed(true);
    } finally {
      setBusy(false);
    }
  }

  function hide() {
    setValue(undefined);
  }

  if (value) {
    return (
      <span className="protected">
        <span className="protected__value">{formatAmount(value)}</span>
        <Button variant="quiet" onClick={hide}>
          Hide
        </Button>
        <span className="sr-only">
          {label} revealed locally. This value has not left your browser.
        </span>
      </span>
    );
  }

  return (
    <span className="protected">
      <span className="protected__mask" aria-hidden="true">
        ••••••
      </span>
      <span className="sr-only">{label} is protected and not shown.</span>
      {canReveal ? (
        <Button variant="quiet" onClick={reveal} busy={busy}>
          Reveal privately
        </Button>
      ) : (
        <span className="meta">{unavailableNote}</span>
      )}
      {failed ? (
        <span className="field__error" role="alert">
          That amount could not be revealed here.
        </span>
      ) : null}
    </span>
  );
}
