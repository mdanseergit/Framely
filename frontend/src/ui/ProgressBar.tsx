export interface ProgressBarProps {
  percent: number;
  label?: string;
  segments?: number;
}

/**
 * Chunky segmented brutalist progress bar with aria-live accessibility.
 */
export function ProgressBar({ percent, label, segments = 12 }: ProgressBarProps) {
  const clamped = Math.min(100, Math.max(0, Math.round(percent)));
  const filledCount = Math.round((clamped / 100) * segments);

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: "8px", width: "100%" }}>
      {label && (
        <div
          style={{
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            fontFamily: "var(--fr-font-heading)",
            fontWeight: 700,
            fontSize: "0.95rem",
          }}
          aria-live="polite"
        >
          <span>{label}</span>
          <span>{clamped}%</span>
        </div>
      )}
      <div
        role="progressbar"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={clamped}
        aria-label={label || "Progress"}
        style={{
          display: "grid",
          gridTemplateColumns: `repeat(${segments}, minmax(0, 1fr))`,
          gap: "4px",
          padding: "6px",
          backgroundColor: "var(--fr-cream)",
          border: "var(--fr-border)",
          boxShadow: "var(--fr-shadow-sm)",
        }}
      >
        {Array.from({ length: segments }).map((_, i) => {
          const filled = i < filledCount;
          return (
            <div
              key={i}
              style={{
                height: "18px",
                border: "2px solid var(--fr-black)",
                backgroundColor: filled ? "var(--fr-pink)" : "var(--fr-cream-2)",
                transition: "background-color var(--fr-transition)",
              }}
            />
          );
        })}
      </div>
    </div>
  );
}
