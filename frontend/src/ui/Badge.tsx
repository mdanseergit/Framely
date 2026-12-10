import React from "react";

export type BadgeVariant = "neutral" | "pink" | "black" | "outline";

export interface BadgeProps extends React.HTMLAttributes<HTMLSpanElement> {
  variant?: BadgeVariant;
}

const STYLES: Record<BadgeVariant, React.CSSProperties> = {
  neutral: { backgroundColor: "var(--fr-cream-2)", color: "var(--fr-black)" },
  pink: { backgroundColor: "var(--fr-pink)", color: "var(--fr-black)" },
  black: { backgroundColor: "var(--fr-black)", color: "var(--fr-cream)" },
  outline: { backgroundColor: "var(--fr-cream)", color: "var(--fr-black)" },
};

export function Badge({ variant = "neutral", style, children, ...props }: BadgeProps) {
  return (
    <span
      style={{
        display: "inline-flex",
        alignItems: "center",
        gap: "6px",
        padding: "4px 10px",
        fontFamily: "var(--fr-font-heading)",
        fontSize: "0.75rem",
        fontWeight: 700,
        textTransform: "uppercase",
        letterSpacing: "0.06em",
        whiteSpace: "nowrap",
        border: "var(--fr-border-thin)",
        borderRadius: "var(--fr-radius)",
        ...STYLES[variant],
        ...style,
      }}
      {...props}
    >
      {children}
    </span>
  );
}
