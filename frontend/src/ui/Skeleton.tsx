import React from "react";

export interface SkeletonProps {
  width?: string;
  height?: string;
  style?: React.CSSProperties;
}

export function Skeleton({ width = "100%", height = "20px", style }: SkeletonProps) {
  return (
    <div
      aria-hidden="true"
      style={{
        width,
        height,
        backgroundColor: "var(--fr-cream-2)",
        border: "var(--fr-border-thin)",
        borderRadius: "var(--fr-radius)",
        ...style,
      }}
    />
  );
}
