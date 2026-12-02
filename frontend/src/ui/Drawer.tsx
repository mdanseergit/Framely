import React, { useEffect } from "react";
import { X } from "lucide-react";

export interface DrawerProps {
  open: boolean;
  onClose: () => void;
  title: string;
  children: React.ReactNode;
  width?: string;
}

export function Drawer({ open, onClose, title, children, width = "460px" }: DrawerProps) {
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  if (!open) return null;

  return (
    <div
      role="presentation"
      onClick={onClose}
      style={{
        position: "fixed",
        inset: 0,
        zIndex: 1000,
        backgroundColor: "rgba(11, 13, 11, 0.65)",
        display: "flex",
        justifyContent: "flex-end",
      }}
    >
      <aside
        role="dialog"
        aria-modal="true"
        aria-label={title}
        onClick={(e) => e.stopPropagation()}
        style={{
          width: `min(100%, ${width})`,
          height: "100%",
          overflowY: "auto",
          backgroundColor: "var(--fr-cream)",
          color: "var(--fr-black)",
          borderLeft: "var(--fr-border)",
          display: "flex",
          flexDirection: "column",
        }}
      >
        <div
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            padding: "16px 24px",
            borderBottom: "var(--fr-border)",
            backgroundColor: "var(--fr-cream-2)",
          }}
        >
          <h2 style={{ fontSize: "1.15rem", margin: 0 }}>{title}</h2>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close drawer"
            className="fr-brutal-btn fr-btn-secondary"
            style={{ padding: "8px", minHeight: "40px", minWidth: "40px" }}
          >
            <X size={18} />
          </button>
        </div>
        <div style={{ padding: "24px", flex: 1 }}>{children}</div>
      </aside>
    </div>
  );
}
