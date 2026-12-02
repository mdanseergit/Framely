export interface ScoreBadgeProps {
  score: number;
  label?: string;
}

/**
 * Brutalist Viral Score badge:
 * >= 80: pink fill, black text
 * 50-79: cream fill, black border + text
 * < 50: black fill, cream text
 */
export function ScoreBadge({ score, label = "Score" }: ScoreBadgeProps) {
  const rounded = Math.round(score);
  const style =
    rounded >= 80
      ? { backgroundColor: "var(--fr-pink)", color: "var(--fr-black)" }
      : rounded >= 50
      ? { backgroundColor: "var(--fr-cream)", color: "var(--fr-black)" }
      : { backgroundColor: "var(--fr-black)", color: "var(--fr-cream)" };

  return (
    <span
      aria-label={`${label}: ${rounded} out of 100`}
      style={{
        display: "inline-flex",
        alignItems: "center",
        gap: "6px",
        padding: "4px 10px",
        border: "var(--fr-border-thin)",
        borderRadius: "var(--fr-radius)",
        fontFamily: "var(--fr-font-heading)",
        fontSize: "0.85rem",
        fontWeight: 800,
        boxShadow: "var(--fr-shadow-sm)",
        ...style,
      }}
    >
      <span>{rounded}</span>
      <span style={{ fontSize: "0.7rem", textTransform: "uppercase", letterSpacing: "0.05em" }}>
        /100
      </span>
    </span>
  );
}
