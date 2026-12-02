import React from "react";

export interface EmptyStateProps {
  title: string;
  description: string;
  action?: React.ReactNode;
}

export function EmptyState({ title, description, action }: EmptyStateProps) {
  return (
    <div
      className="fr-brutal-card-alt"
      style={{
        padding: "40px 24px",
        textAlign: "center",
        display: "flex",
        flexDirection: "column",
        alignItems: "center",
        gap: "16px",
      }}
    >
      <img
        src="/brand/mark.svg"
        alt="Framely mark"
        width={48}
        height={48}
        style={{ display: "block" }}
      />
      <h3 style={{ fontSize: "1.35rem" }}>{title}</h3>
      <p style={{ maxWidth: "460px", color: "var(--fr-ink-muted)" }}>{description}</p>
      {action && <div style={{ marginTop: "8px" }}>{action}</div>}
    </div>
  );
}
