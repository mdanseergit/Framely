/* eslint-disable @typescript-eslint/no-explicit-any */
/**
 * Safe HTTP JSON response parsing helpers.
 *
 * Reads the body as text before calling JSON.parse so empty proxy/5xx
 * responses, HTML error pages, or 204/empty success bodies never trigger
 * Chromium's opaque `Failed to execute 'json' on 'Response': Unexpected end of JSON input`.
 */

export async function parseJsonBody<T = any>(
  r: Response,
  fallbackMessage = "Unexpected empty or non-JSON response from server"
): Promise<T> {
  const raw = await r.text();
  const trimmed = raw.trim();
  if (!trimmed) {
    if (!r.ok) {
      if (r.status >= 500) {
        throw new Error(
          `Framely API returned HTTP ${r.status} (${r.statusText || "empty response"}) — check that the backend is running on port 8000.`
        );
      }
      throw new Error(
        `${fallbackMessage} (HTTP ${r.status}${r.statusText ? ` ${r.statusText}` : ""})`
      );
    }
    return {} as T;
  }

  try {
    return JSON.parse(trimmed) as T;
  } catch {
    if (!r.ok) {
      const snippet = trimmed.replace(/\s+/g, " ").slice(0, 160);
      throw new Error(`HTTP ${r.status}: ${snippet}`);
    }
    throw new Error(`${fallbackMessage} (HTTP ${r.status}: non-JSON body)`);
  }
}

export function extractApiError(
  data: unknown,
  fallbackMessage: string,
  statusText?: string
): string {
  if (data && typeof data === "object") {
    const rec = data as Record<string, unknown>;
    if (rec.error && typeof rec.error === "object") {
      const msg = (rec.error as Record<string, unknown>).message;
      if (typeof msg === "string" && msg.trim()) return msg;
    }
    if (typeof rec.error === "string" && rec.error.trim()) return rec.error;
    if (typeof rec.message === "string" && rec.message.trim()) return rec.message;
  }
  return statusText?.trim() || fallbackMessage;
}

export async function parseJsonOrThrow<T = any>(
  r: Response,
  fallbackMessage = "Request failed"
): Promise<T> {
  const data = await parseJsonBody<T>(r, fallbackMessage);
  if (!r.ok) {
    throw new Error(extractApiError(data, fallbackMessage, r.statusText));
  }
  return data;
}

export function parseXhrJson<T = any>(
  status: number,
  responseText: string,
  fallbackMessage = "Request failed"
): T {
  const trimmed = (responseText || "").trim();
  if (!trimmed) {
    if (status >= 500 || status === 0) {
      throw new Error(
        `Framely API returned HTTP ${status} (empty response) — check that the backend is running on port 8000.`
      );
    }
    if (status >= 400) {
      throw new Error(`${fallbackMessage} (HTTP ${status})`);
    }
    return {} as T;
  }
  try {
    return JSON.parse(trimmed) as T;
  } catch {
    if (status >= 400) {
      throw new Error(`${fallbackMessage} (HTTP ${status})`);
    }
    throw new Error(`${fallbackMessage} (HTTP ${status}: non-JSON body)`);
  }
}
