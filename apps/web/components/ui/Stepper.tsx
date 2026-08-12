interface StepperProps {
  readonly steps: readonly string[];
  /** Zero-based index of the step the user is on. */
  readonly current: number;
}

export function Stepper({ steps, current }: StepperProps) {
  return (
    <nav aria-label="Progress">
      <ol className="stepper">
        {steps.map((step, index) => {
          const state = index < current ? "done" : index === current ? "current" : "todo";
          return (
            <li
              key={step}
              className="stepper__item"
              data-state={state}
              style={{ minWidth: 0 }}
            >
              <span className="stepper__num" aria-hidden="true">
                {index < current ? "✓" : index + 1}
              </span>
              <span className="stepper__text">
                {step}
                {index === current ? (
                  <span className="sr-only"> (current step)</span>
                ) : null}
              </span>
              {index < steps.length - 1 ? (
                <span className="stepper__rule" aria-hidden="true" />
              ) : null}
            </li>
          );
        })}
      </ol>
      <p className="sr-only" aria-live="polite">
        Step {current + 1} of {steps.length}: {steps[current]}
      </p>
    </nav>
  );
}
