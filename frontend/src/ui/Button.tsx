import React from "react";

export type ButtonVariant = "primary" | "secondary" | "ghost";
export type ButtonSize = "sm" | "md" | "lg";

export interface ButtonProps extends React.ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: ButtonVariant;
  size?: ButtonSize;
  fullWidth?: boolean;
}

const SIZE_STYLES: Record<ButtonSize, React.CSSProperties> = {
  sm: { padding: "8px 14px", fontSize: "0.875rem", minHeight: "38px" },
  md: { padding: "12px 20px", fontSize: "0.95rem", minHeight: "44px" },
  lg: { padding: "14px 28px", fontSize: "1.05rem", minHeight: "52px" },
};

export const Button = React.forwardRef<HTMLButtonElement, ButtonProps>(
  ({ variant = "secondary", size = "md", fullWidth = false, className = "", style, type = "button", children, ...props }, ref) => {
    const variantClass =
      variant === "primary"
        ? "fr-btn-primary"
        : variant === "ghost"
        ? "fr-btn-ghost"
        : "fr-btn-secondary";

    return (
      <button
        ref={ref}
        type={type}
        className={`fr-brutal-btn ${variantClass} ${className}`.trim()}
        style={{
          ...SIZE_STYLES[size],
          width: fullWidth ? "100%" : undefined,
          ...style,
        }}
        {...props}
      >
        {children}
      </button>
    );
  }
);
Button.displayName = "Button";
