import React, { useRef } from "react";

export interface TabItem {
  id: string;
  label: string;
  count?: number;
}

export interface TabsProps {
  items: TabItem[];
  activeId: string;
  onChange: (id: string) => void;
  ariaLabel?: string;
}

export function Tabs({ items, activeId, onChange, ariaLabel = "Sections" }: TabsProps) {
  const refs = useRef<Array<HTMLButtonElement | null>>([]);

  const handleKeyDown = (e: React.KeyboardEvent, idx: number) => {
    if (e.key === "ArrowRight") {
      e.preventDefault();
      const next = (idx + 1) % items.length;
      refs.current[next]?.focus();
      onChange(items[next].id);
    } else if (e.key === "ArrowLeft") {
      e.preventDefault();
      const prev = (idx - 1 + items.length) % items.length;
      refs.current[prev]?.focus();
      onChange(items[prev].id);
    } else if (e.key === "Home") {
      e.preventDefault();
      refs.current[0]?.focus();
      onChange(items[0].id);
    } else if (e.key === "End") {
      e.preventDefault();
      const last = items.length - 1;
      refs.current[last]?.focus();
      onChange(items[last].id);
    }
  };

  return (
    <div
      role="tablist"
      aria-label={ariaLabel}
      style={{
        display: "inline-flex",
        flexWrap: "wrap",
        maxWidth: "100%",
        width: "fit-content",
        gap: "8px",
        padding: "6px",
        backgroundColor: "var(--fr-cream-2)",
        border: "var(--fr-border)",
        borderRadius: "var(--fr-radius)",
      }}
    >
      {items.map((item, idx) => {
        const active = item.id === activeId;
        return (
          <button
            key={item.id}
            ref={(el) => { refs.current[idx] = el; }}
            role="tab"
            type="button"
            aria-selected={active}
            tabIndex={active ? 0 : -1}
            onClick={() => onChange(item.id)}
            onKeyDown={(e) => handleKeyDown(e, idx)}
            style={{
              fontFamily: "var(--fr-font-heading)",
              fontWeight: 700,
              fontSize: "0.9rem",
              padding: "8px 16px",
              minHeight: "40px",
              border: active ? "var(--fr-border-thin)" : "2px solid transparent",
              borderRadius: "var(--fr-radius)",
              backgroundColor: active ? "var(--fr-pink)" : "transparent",
              color: "var(--fr-black)",
              boxShadow: active ? "var(--fr-shadow-sm)" : "none",
              cursor: "pointer",
              display: "inline-flex",
              alignItems: "center",
              gap: "8px",
              transition: "background-color var(--fr-transition)",
            }}
          >
            <span>{item.label}</span>
            {typeof item.count === "number" && (
              <span
                style={{
                  backgroundColor: "var(--fr-black)",
                  color: "var(--fr-cream)",
                  fontSize: "0.75rem",
                  padding: "1px 6px",
                }}
              >
                {item.count}
              </span>
            )}
          </button>
        );
      })}
    </div>
  );
}
