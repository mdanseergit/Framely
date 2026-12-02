import React from "react";

export interface SelectOption {
  value: string;
  label: string;
}

export interface SelectProps extends React.SelectHTMLAttributes<HTMLSelectElement> {
  label?: string;
  options: SelectOption[];
  hint?: string;
}

export const Select = React.forwardRef<HTMLSelectElement, SelectProps>(
  ({ label, options, hint, id, style, ...props }, ref) => {
    const generatedId = React.useId();
    const selectId = id ?? generatedId;

    return (
      <div style={{ display: "flex", flexDirection: "column", gap: "8px", width: "100%" }}>
        {label && (
          <label
            htmlFor={selectId}
            style={{
              fontFamily: "var(--fr-font-heading)",
              fontSize: "0.875rem",
              fontWeight: 700,
              color: "var(--fr-black)",
            }}
          >
            {label}
          </label>
        )}
        <div style={{ position: "relative", width: "100%" }}>
          <select
            ref={ref}
            id={selectId}
            style={{
              width: "100%",
              appearance: "none",
              backgroundColor: "var(--fr-cream)",
              color: "var(--fr-black)",
              border: "var(--fr-border)",
              borderRadius: "var(--fr-radius)",
              fontFamily: "var(--fr-font-ui)",
              fontSize: "0.95rem",
              fontWeight: 600,
              padding: "10px 40px 10px 14px",
              minHeight: "44px",
              boxShadow: "var(--fr-shadow-sm)",
              cursor: "pointer",
              ...style,
            }}
            {...props}
          >
            {options.map((opt) => (
              <option key={opt.value} value={opt.value}>
                {opt.label}
              </option>
            ))}
          </select>
          <span
            aria-hidden="true"
            style={{
              position: "absolute",
              right: "14px",
              top: "50%",
              transform: "translateY(-50%)",
              pointerEvents: "none",
              fontWeight: 800,
              fontSize: "0.8rem",
              color: "var(--fr-black)",
            }}
          >
            ▼
          </span>
        </div>
        {hint && <span style={{ fontSize: "0.85rem", color: "var(--fr-ink-muted)" }}>{hint}</span>}
      </div>
    );
  }
);
Select.displayName = "Select";
