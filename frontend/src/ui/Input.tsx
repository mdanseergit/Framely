import React from "react";

export interface InputProps extends Omit<React.InputHTMLAttributes<HTMLInputElement>, "size"> {
  label?: string;
  hint?: string;
  error?: string;
  inputSize?: "md" | "lg";
}

export const Input = React.forwardRef<HTMLInputElement, InputProps>(
  ({ label, hint, error, inputSize = "md", id, style, ...props }, ref) => {
    const generatedId = React.useId();
    const inputId = id ?? generatedId;

    return (
      <div style={{ display: "flex", flexDirection: "column", gap: "8px", width: "100%" }}>
        {label && (
          <label
            htmlFor={inputId}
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
        <input
          ref={ref}
          id={inputId}
          aria-invalid={Boolean(error)}
          style={{
            width: "100%",
            backgroundColor: "var(--fr-cream)",
            color: "var(--fr-black)",
            border: "var(--fr-border)",
            borderRadius: "var(--fr-radius)",
            fontFamily: "var(--fr-font-ui)",
            fontSize: inputSize === "lg" ? "1.0625rem" : "0.95rem",
            padding: inputSize === "lg" ? "14px 16px" : "10px 14px",
            minHeight: inputSize === "lg" ? "52px" : "44px",
            boxShadow: "var(--fr-shadow-sm)",
            ...style,
          }}
          {...props}
        />
        {hint && !error && (
          <span style={{ fontSize: "0.85rem", color: "var(--fr-ink-muted)" }}>{hint}</span>
        )}
        {error && (
          <div className="fr-error-block" role="alert" style={{ fontSize: "0.875rem", fontWeight: 600 }}>
            {error}
          </div>
        )}
      </div>
    );
  }
);
Input.displayName = "Input";
