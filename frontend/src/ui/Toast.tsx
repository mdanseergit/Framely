import { Toaster as SonnerToaster } from "sonner";

export function BrutalistToaster() {
  return (
    <SonnerToaster
      theme="light"
      position="bottom-right"
      toastOptions={{
        style: {
          backgroundColor: "var(--fr-cream)",
          color: "var(--fr-black)",
          border: "var(--fr-border)",
          borderRadius: "var(--fr-radius)",
          boxShadow: "var(--fr-shadow-sm)",
          fontFamily: "var(--fr-font-ui)",
          fontWeight: 600,
        },
      }}
    />
  );
}
