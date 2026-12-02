import React from "react";

export type CardVariant = "default" | "alt" | "interactive";

export interface CardProps extends React.HTMLAttributes<HTMLDivElement> {
  variant?: CardVariant;
  padding?: "none" | "sm" | "md" | "lg";
}

const PAD_MAP = {
  none: "0px",
  sm: "16px",
  md: "24px",
  lg: "32px",
};

export function Card({ variant = "default", padding = "md", className = "", style, children, ...props }: CardProps) {
  const variantClass =
    variant === "alt"
      ? "fr-brutal-card-alt"
      : variant === "interactive"
      ? "fr-brutal-card fr-brutal-card-interactive"
      : "fr-brutal-card";

  return (
    <div
      className={`${variantClass} ${className}`.trim()}
      style={{ padding: PAD_MAP[padding], ...style }}
      {...props}
    >
      {children}
    </div>
  );
}
