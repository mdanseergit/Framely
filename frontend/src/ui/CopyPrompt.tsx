import { useState } from "react";
import { Check, Copy } from "lucide-react";

export interface CopyPromptProps {
  text: string;
  label?: string;
}

export function CopyPrompt({ text, label }: CopyPromptProps) {
  const [copied, setCopied] = useState(false);

  const handleCopy = async () => {
    try {
      await navigator.clipboard.writeText(text);
      setCopied(true);
      setTimeout(() => setCopied(false), 1800);
    } catch {
      // Fallback for restricted clipboard contexts
      const el = document.createElement("textarea");
      el.value = text;
      document.body.appendChild(el);
      el.select();
      document.execCommand("copy");
      document.body.removeChild(el);
      setCopied(true);
      setTimeout(() => setCopied(false), 1800);
    }
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: "8px", width: "100%" }}>
      {label && <span className="fr-eyebrow">{label}</span>}
      <div
        style={{
          display: "flex",
          alignItems: "stretch",
          justifyContent: "space-between",
          gap: "12px",
          backgroundColor: "var(--fr-black)",
          color: "var(--fr-cream)",
          border: "var(--fr-border)",
          padding: "14px 16px",
          boxShadow: "var(--fr-shadow-sm)",
        }}
      >
        <pre
          style={{
            margin: 0,
            fontFamily: "var(--fr-font-mono)",
            fontSize: "0.875rem",
            lineHeight: 1.5,
            whiteSpace: "pre-wrap",
            wordBreak: "break-word",
            flex: 1,
          }}
        >
          {text}
        </pre>
        <button
          type="button"
          onClick={handleCopy}
          aria-label={copied ? "Copied" : "Copy to clipboard"}
          className="fr-brutal-btn fr-btn-primary"
          style={{
            padding: "8px 14px",
            minHeight: "40px",
            alignSelf: "flex-start",
            flexShrink: 0,
          }}
        >
          {copied ? <Check size={16} /> : <Copy size={16} />}
          <span>{copied ? "Copied" : "Copy"}</span>
        </button>
      </div>
    </div>
  );
}
