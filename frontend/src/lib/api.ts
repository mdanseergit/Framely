const isTauriRuntime = typeof window !== "undefined" && "__TAURI__" in window;
export const API_BASE = import.meta.env.VITE_API_URL || (isTauriRuntime ? "http://127.0.0.1:8000" : "");

export interface ProbeResult {
  url: string;
  title: string;
  thumbnail?: string | null;
  duration_seconds?: number | null;
  platform: string;
  platform_label: string;
  is_live: boolean;
  is_playlist: boolean;
  playlist_count?: number | null;
  estimated_seconds?: number | null;
  warnings: { code: string; message: string }[];
  resolver_used: string;
}

export interface IngestErrorPayload {
  code: string;
  message: string;
  action_label: string;
  action_type: string;
  details: string;
}

export interface LinkAccessSettings {
  has_cookies: boolean;
  cookies_updated_at?: string | null;
  cookies_from_browser: string;
  pot_provider_url: string;
  ytdlp_proxy: string;
  cobalt_api_url: string;
  source_height: number;
  max_duration_seconds: number;
}

export interface DoctorReport {
  healthy: boolean;
  ytdlp_version?: string | null;
  ytdlp_age_days?: number | null;
  js_runtime?: { runtime: string; path: string; version: string } | null;
  ejs_solver: boolean;
  ffmpeg_ok: boolean;
  cookies_present: boolean;
  pot_provider_reachable?: boolean | null;
  checks: { name: string; status: string; detail: string; fix?: string | null }[];
}

export interface MediaAssetRecord {
  id: string;
  project_id: string;
  kind: "video" | "audio" | "image" | "font" | "subtitle";
  display_name: string;
  sha256: string;
  ext: string;
  mime: string;
  bytes: number;
  duration_ms?: number | null;
  width?: number | null;
  height?: number | null;
  fps?: number | null;
  pix_fmt?: string | null;
  is_vfr: number;
  is_hdr: number;
  rotation: number;
  proxy_path?: string | null;
  filmstrip_path?: string | null;
  filmstrip_cols?: number | null;
  filmstrip_rows?: number | null;
  waveform_path?: string | null;
  loudness_lufs?: number | null;
  font_family?: string | null;
  font_license?: string | null;
  status: "normalizing" | "ready" | "quarantined" | "failed";
  progress: number;
  error_message?: string | null;
  rights_confirmed: number;
  used_in_count: number;
  created_at: string;
  updated_at: string;
}

export interface FeatureSettings {
  timeline_editor: boolean;
  rights_notice_accepted: boolean;
  cache_budget_bytes: number;
  cache_used_bytes: number;
}

export const api = {
  async createTask(payload: object) {
    const geminiKey = localStorage.getItem("novaclip_gemini_key");
    const deepgramKey = localStorage.getItem("novaclip_deepgram_key");
    const openrouterKey = localStorage.getItem("novaclip_openrouter_key");

    const fullPayload = {
      ...payload,
      ...(geminiKey ? { gemini_api_key: geminiKey } : {}),
      ...(deepgramKey ? { deepgram_api_key: deepgramKey } : {}),
      ...(openrouterKey ? { openrouter_api_key: openrouterKey } : {}),
    };

    const r = await fetch(`${API_BASE}/tasks`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(fullPayload),
    });
    if (!r.ok) throw new Error((await r.json()).error || r.statusText);
    return r.json();
  },

  async getTask(id: string) {
    const r = await fetch(`${API_BASE}/tasks/${id}`);
    if (!r.ok) throw new Error("Task not found");
    return r.json();
  },

  async listTasks() {
    const r = await fetch(`${API_BASE}/tasks`);
    if (!r.ok) throw new Error("Failed to fetch tasks");
    return r.json();
  },

  async deleteTask(id: string) {
    const r = await fetch(`${API_BASE}/tasks/${id}`, { method: "DELETE" });
    return r.ok;
  },

  async cancelTask(id: string) {
    const r = await fetch(`${API_BASE}/tasks/${id}/cancel`, { method: "POST" });
    return r.ok;
  },

  async resumeTask(id: string) {
    const r = await fetch(`${API_BASE}/tasks/${id}/resume`, { method: "POST" });
    if (!r.ok) throw new Error("Resume failed");
    return r.json();
  },

  async updateTask(id: string, payload: object) {
    const r = await fetch(`${API_BASE}/tasks/${id}`, {
      method: "PATCH",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    return r.json();
  },

  async applySettings(id: string, payload: object) {
    const r = await fetch(`${API_BASE}/tasks/${id}/settings`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    return r.json();
  },

  async deleteClip(taskId: string, clipId: string) {
    const r = await fetch(`${API_BASE}/tasks/${taskId}/clips/${clipId}`, { method: "DELETE" });
    return r.ok;
  },

  async trimClip(taskId: string, clipId: string, startOffset: number, endOffset: number) {
    const r = await fetch(`${API_BASE}/tasks/${taskId}/clips/${clipId}`, {
      method: "PATCH",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ start_offset: startOffset, end_offset: endOffset }),
    });
    return r.json();
  },

  async uploadVideo(
    file: File,
    onProgress?: (pct: number, etaSeconds?: number | null) => void,
    signal?: AbortSignal
  ): Promise<{ video_path: string; filename?: string; upload_id?: string }> {
    const CHUNK_BYTES = 8 * 1024 * 1024;
    const startTs = performance.now();
    if (file.size <= CHUNK_BYTES) {
      return new Promise<{ video_path: string; filename?: string }>((resolve, reject) => {
        const xhr = new XMLHttpRequest();
        const fd = new FormData();
        fd.append("video", file);
        xhr.open("POST", `${API_BASE}/media/upload`);
        if (signal) {
          if (signal.aborted) {
            reject(new DOMException("Upload cancelled", "AbortError"));
            return;
          }
          signal.addEventListener("abort", () => {
            xhr.abort();
            reject(new DOMException("Upload cancelled", "AbortError"));
          }, { once: true });
        }
        if (onProgress) {
          xhr.upload.onprogress = (e) => {
            const pct = e.total > 0 ? (e.loaded / e.total) * 100 : 0;
            const elapsed = (performance.now() - startTs) / 1000;
            const eta = elapsed > 0.25 && e.loaded > 0 ? Math.max(0, ((e.total - e.loaded) * elapsed) / e.loaded) : null;
            onProgress(pct, eta);
          };
        }
        xhr.onload = () => {
          try {
            const parsed = JSON.parse(xhr.responseText);
            if (xhr.status < 300) resolve(parsed);
            else reject(new Error(parsed.error || "Upload failed"));
          } catch {
            reject(new Error(`Upload failed (${xhr.status})`));
          }
        };
        xhr.onerror = () => reject(new Error("Upload failed"));
        xhr.send(fd);
      });
    }

    // Resumable tus-style chunked upload for large files (up to 5 GB)
    const initResp = await fetch(`${API_BASE}/api/v1/uploads`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ filename: file.name, total_bytes: file.size }),
      signal,
    });
    if (!initResp.ok) throw new Error((await initResp.json()).error || "Could not start upload");
    const initData = await initResp.json();
    const uploadId: string = initData.upload_id;
    let offset = 0;

    try {
      while (offset < file.size) {
        if (signal?.aborted) throw new DOMException("Upload cancelled", "AbortError");
        const end = Math.min(offset + CHUNK_BYTES, file.size);
        const chunk = file.slice(offset, end);
        let attempts = 0;
        while (true) {
          if (signal?.aborted) throw new DOMException("Upload cancelled", "AbortError");
          try {
            const patchResp = await fetch(`${API_BASE}/api/v1/uploads/${uploadId}`, {
              method: "PATCH",
              headers: {
                "Content-Type": "application/octet-stream",
                "Upload-Offset": String(offset),
              },
              body: chunk,
              signal,
            });
            if (patchResp.status === 409) {
              const headResp = await fetch(`${API_BASE}/api/v1/uploads/${uploadId}`, { method: "HEAD", signal });
              offset = Number(headResp.headers.get("upload-offset") || offset);
              break;
            }
            if (!patchResp.ok) {
              const errJson = await patchResp.json().catch(() => ({}));
              throw new Error(errJson.error || "Chunk upload failed");
            }
            const patchData = await patchResp.json();
            offset = patchData.offset;
            const elapsed = (performance.now() - startTs) / 1000;
            const eta = elapsed > 0.25 && offset > 0 ? Math.max(0, ((file.size - offset) * elapsed) / offset) : null;
            if (onProgress) onProgress((offset / file.size) * 100, eta);
            if (patchData.completed) {
              return { video_path: patchData.video_path, filename: patchData.filename || file.name, upload_id: uploadId };
            }
            break;
          } catch (err) {
            if (err instanceof DOMException && err.name === "AbortError") throw err;
            attempts++;
            if (attempts >= 3) throw err;
            await new Promise((r) => setTimeout(r, 800 * attempts));
          }
        }
      }
      return { video_path: initData.video_path, filename: file.name, upload_id: uploadId };
    } catch (err) {
      if (err instanceof DOMException && err.name === "AbortError") {
        fetch(`${API_BASE}/api/v1/uploads/${uploadId}`, { method: "DELETE" }).catch(() => {});
      }
      throw err;
    }
  },

  async uploadProjectAsset(
    projectId: string,
    file: File,
    opts?: {
      rightsConfirmed?: boolean;
      onProgress?: (pct: number, etaSeconds?: number | null) => void;
      signal?: AbortSignal;
    }
  ): Promise<{ asset: MediaAssetRecord }> {
    const uploaded = await this.uploadVideo(file, opts?.onProgress, opts?.signal);
    const r = await fetch(`${API_BASE}/api/v1/projects/${encodeURIComponent(projectId)}/assets`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        video_path: uploaded.video_path,
        filename: file.name,
        rights_confirmed: Boolean(opts?.rightsConfirmed),
      }),
      signal: opts?.signal,
    });
    const data = await r.json();
    if (!r.ok) throw new Error(data.error || "Asset registration failed");
    return data;
  },

  async listProjectAssets(projectId: string): Promise<{ assets: MediaAssetRecord[] }> {
    const r = await fetch(`${API_BASE}/api/v1/projects/${encodeURIComponent(projectId)}/assets`);
    if (!r.ok) throw new Error("Failed to load project media bin");
    return r.json();
  },

  async deleteProjectAsset(projectId: string, assetId: string) {
    const r = await fetch(
      `${API_BASE}/api/v1/projects/${encodeURIComponent(projectId)}/assets/${encodeURIComponent(assetId)}`,
      { method: "DELETE" }
    );
    return r.ok;
  },

  assetFileUrl(assetId: string) {
    return `${API_BASE}/api/v1/assets/${encodeURIComponent(assetId)}/file`;
  },

  assetProxyUrl(assetId: string) {
    return `${API_BASE}/api/v1/assets/${encodeURIComponent(assetId)}/proxy`;
  },

  assetFilmstripUrl(assetId: string) {
    return `${API_BASE}/api/v1/assets/${encodeURIComponent(assetId)}/filmstrip`;
  },

  assetWaveformUrl(assetId: string) {
    return `${API_BASE}/api/v1/assets/${encodeURIComponent(assetId)}/waveform`;
  },

  async getFeatureSettings(): Promise<FeatureSettings> {
    const r = await fetch(`${API_BASE}/api/v1/settings/features`);
    if (!r.ok) throw new Error("Failed to load feature settings");
    return r.json();
  },

  async updateFeatureSettings(payload: Partial<Pick<FeatureSettings, "timeline_editor" | "rights_notice_accepted" | "cache_budget_bytes">>): Promise<FeatureSettings> {
    const r = await fetch(`${API_BASE}/api/v1/settings/features`, {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    if (!r.ok) throw new Error("Failed to save feature settings");
    return r.json();
  },

  async clearCache(): Promise<{ cleared_bytes: number; cache_used_bytes: number }> {
    const r = await fetch(`${API_BASE}/api/v1/cache/clear`, { method: "POST" });
    if (!r.ok) throw new Error("Failed to clear cache");
    return r.json();
  },

  clipFileUrl(taskId: string, clipId: string) {
    return `${API_BASE}/tasks/${taskId}/clips/${clipId}/file`;
  },

  clipSrtUrl(taskId: string, clipId: string) {
    return `${API_BASE}/tasks/${taskId}/clips/${clipId}/srt`;
  },

  clipThumbUrl(taskId: string, clipId: string) {
    return `${API_BASE}/tasks/${taskId}/clips/${clipId}/thumbnail`;
  },

  clipExportUrl(taskId: string, clipId: string, preset: string) {
    return `${API_BASE}/tasks/${taskId}/clips/${clipId}/export?preset=${preset}`;
  },

  async getCaptionTemplates() {
    const r = await fetch(`${API_BASE}/media/caption-templates`);
    return r.json();
  },

  async getBrollStatus() {
    const r = await fetch(`${API_BASE}/media/broll/status`);
    return r.json();
  },

  async aiEdit(taskId: string, clipIds: string[], instruction: string) {
    const geminiKey = localStorage.getItem("novaclip_gemini_key");
    const r = await fetch(`${API_BASE}/tasks/${taskId}/ai-edit`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        clip_ids: clipIds,
        instruction,
        ...(geminiKey ? { gemini_api_key: geminiKey } : {}),
      }),
    });
    if (!r.ok) throw new Error((await r.json()).error || r.statusText);
    return r.json();
  },

  async translateCaptions(taskId: string, clipId: string, language: string) {
    return this.aiEdit(taskId, [clipId], `translate captions to ${language}`);
  },

  async uploadWatermark(taskId: string, file: File) {
    const fd = new FormData();
    fd.append("watermark", file);
    const r = await fetch(`${API_BASE}/tasks/${taskId}/watermark`, {
      method: "POST",
      body: fd,
    });
    if (!r.ok) throw new Error((await r.json()).error || "Watermark upload failed");
    return r.json();
  },

  async aiPrompt(url: string, instruction: string) {
    const geminiKey = localStorage.getItem("novaclip_gemini_key");
    const r = await fetch(`${API_BASE}/tasks/ai-prompt`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ url, instruction, ...(geminiKey ? { gemini_api_key: geminiKey } : {}) }),
    });
    if (!r.ok) throw new Error((await r.json()).error || r.statusText);
    return r.json();
  },

  async aiChat(url: string, params: object, messages: { role: string; content: string }[]) {
    const geminiKey = localStorage.getItem("novaclip_gemini_key");
    const r = await fetch(`${API_BASE}/tasks/ai-prompt/chat`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ url, params, messages, ...(geminiKey ? { gemini_api_key: geminiKey } : {}) }),
    });
    if (!r.ok) throw new Error((await r.json()).error || r.statusText);
    return r.json();
  },

  async approveEditPlan(taskId: string, editPlan?: object) {
    const r = await fetch(`${API_BASE}/tasks/${taskId}/approve-edit-plan`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(editPlan ? { edit_plan: editPlan } : {}),
    });
    if (!r.ok) throw new Error((await r.json()).error || r.statusText);
    return r.json();
  },

  async replan(taskId: string, message: string) {
    const r = await fetch(`${API_BASE}/tasks/${taskId}/replan`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ message }),
    });
    if (!r.ok) throw new Error((await r.json()).error || r.statusText);
    return r.json();
  },

  async publishVideo(taskId: string, payload: { clip_id?: string; platforms: string[]; title?: string; description?: string }) {
    const uploadpostKey = localStorage.getItem("novaclip_uploadpost_key") || "";
    const r = await fetch(`${API_BASE}/tasks/${taskId}/publish`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ ...payload, ...(uploadpostKey ? { uploadpost_key: uploadpostKey } : {}) }),
    });
    if (!r.ok) throw new Error((await r.json()).error || r.statusText);
    return r.json();
  },

  downloadAllUrl(taskId: string, clipIds?: string[]) {
    if (clipIds && clipIds.length > 0) {
      return `${API_BASE}/tasks/${taskId}/download-all?clip_ids=${encodeURIComponent(clipIds.join(","))}`;
    }
    return `${API_BASE}/tasks/${taskId}/download-all`;
  },

  async probeLink(url: string, allowPlaylist = false): Promise<ProbeResult> {
    const r = await fetch(`${API_BASE}/api/v1/ingest/probe`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ url, allow_playlist: allowPlaylist }),
    });
    const body = await r.json();
    if (!r.ok) {
      const err = new Error(body?.error?.message || body?.error || "Could not probe link") as Error & {
        ingestError?: IngestErrorPayload;
      };
      if (body?.error && typeof body.error === "object") {
        err.ingestError = body.error;
      }
      throw err;
    }
    return body;
  },

  async getLinkAccess(): Promise<LinkAccessSettings> {
    const r = await fetch(`${API_BASE}/api/v1/settings/link-access`);
    if (!r.ok) throw new Error("Failed to load link access settings");
    return r.json();
  },

  async updateLinkAccess(payload: Partial<LinkAccessSettings> & { cookies_text?: string }): Promise<LinkAccessSettings> {
    const r = await fetch(`${API_BASE}/api/v1/settings/link-access`, {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    if (!r.ok) throw new Error("Failed to save link access settings");
    return r.json();
  },

  async clearCookies() {
    const r = await fetch(`${API_BASE}/api/v1/settings/link-access/cookies`, { method: "DELETE" });
    return r.json();
  },

  async getIngestSupport() {
    const r = await fetch(`${API_BASE}/api/v1/ingest/support`);
    if (!r.ok) throw new Error("Failed to load ingest matrix");
    return r.json();
  },

  async getDoctor(): Promise<DoctorReport> {
    const r = await fetch(`${API_BASE}/api/v1/doctor`);
    if (!r.ok) throw new Error("Doctor check unavailable");
    return r.json();
  },

  async listAgents() {
    const r = await fetch(`${API_BASE}/api/v1/agents`);
    if (!r.ok) throw new Error("Failed to load connected agents");
    return r.json();
  },

  async createAgentKey(name: string, scope = "read clip") {
    const r = await fetch(`${API_BASE}/api/v1/agents/keys`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ name, scope }),
    });
    if (!r.ok) throw new Error("Failed to create agent key");
    return r.json();
  },

  async revokeAgent(id: string) {
    const r = await fetch(`${API_BASE}/api/v1/agents/${encodeURIComponent(id)}`, {
      method: "DELETE",
    });
    if (!r.ok) throw new Error("Failed to revoke agent");
    return r.json();
  },

  async getAgentLogs() {
    const r = await fetch(`${API_BASE}/api/v1/agents/logs`);
    if (!r.ok) throw new Error("Failed to load agent logs");
    return r.json();
  },

  async uploadTranscript(taskId: string, content: string, filename?: string) {
    const r = await fetch(`${API_BASE}/tasks/${encodeURIComponent(taskId)}/transcript/upload`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ content, filename }),
    });
    if (!r.ok) throw new Error((await r.json()).error || "Subtitle upload failed");
    return r.json();
  },

  async listTemplates() {
    const r = await fetch(`${API_BASE}/api/v1/templates`);
    if (!r.ok) throw new Error("Failed to load templates");
    return r.json();
  },

  async saveTemplate(tpl: object) {
    const r = await fetch(`${API_BASE}/api/v1/templates`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(tpl),
    });
    if (!r.ok) throw new Error("Failed to save custom template");
    return r.json();
  },

  async extractTemplateLab(file: File, name: string, category = "Framely Signature") {
    const fd = new FormData();
    fd.append("file", file);
    fd.append("name", name);
    fd.append("category", category);
    const r = await fetch(`${API_BASE}/api/v1/templates/extract-lab`, { method: "POST", body: fd });
    const data = await r.json();
    if (!r.ok) throw new Error(data.error || "Template extraction failed");
    return data;
  },

  async bulkEditTask(
    taskId: string,
    payload: {
      template_id?: string;
      intensity?: string;
      let_ai_choose?: boolean;
      brand_kit?: { font_family?: string; lower_third_name?: string };
      clip_ids?: string[];
    }
  ) {
    const r = await fetch(`${API_BASE}/api/v1/tasks/${encodeURIComponent(taskId)}/bulk-edit`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    const data = await r.json();
    if (!r.ok) throw new Error(data.error || "Bulk edit failed");
    return data;
  },

  async undoClipEdit(taskId: string, clipId: string) {
    const r = await fetch(
      `${API_BASE}/api/v1/tasks/${encodeURIComponent(taskId)}/clips/${encodeURIComponent(clipId)}/undo-edit`,
      { method: "POST" }
    );
    const data = await r.json();
    if (!r.ok) throw new Error(data.error || "Nothing to undo");
    return data;
  },

  async previewClipFrame(
    taskId: string,
    clipId: string,
    payload: { at_offset_sec?: number; template_id?: string; intensity?: string }
  ) {
    const r = await fetch(
      `${API_BASE}/api/v1/tasks/${encodeURIComponent(taskId)}/clips/${encodeURIComponent(clipId)}/preview-frame`,
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload),
      }
    );
    const data = await r.json();
    if (!r.ok) throw new Error(data.error || "Preview frame failed");
    return data as { data_url: string; template_id: string; intensity: string };
  },

  async listAiProviders() {
    const r = await fetch(`${API_BASE}/api/v1/ai/providers`);
    if (!r.ok) throw new Error("Failed to load AI providers");
    return r.json();
  },

  async saveAiProvider(payload: {
    id?: string;
    kind: string;
    label: string;
    base_url: string;
    api_key?: string;
    default_model: string;
    vision_model?: string;
    custom_headers?: Record<string, string>;
  }) {
    const r = await fetch(`${API_BASE}/api/v1/ai/providers`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    const data = await r.json();
    if (!r.ok) throw new Error(data.error || "Failed to save provider");
    return data;
  },

  async deleteAiProvider(id: string) {
    const r = await fetch(`${API_BASE}/api/v1/ai/providers/${encodeURIComponent(id)}`, { method: "DELETE" });
    return r.json();
  },

  async fetchAiModels(payload: { provider_id?: string; kind?: string; base_url?: string; api_key?: string }) {
    const r = await fetch(`${API_BASE}/api/v1/ai/providers/fetch-models`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    const data = await r.json();
    if (!r.ok) throw new Error(data.error || "Failed to fetch models");
    return data;
  },

  async testAiProvider(payload: { provider_id?: string; kind?: string; base_url?: string; api_key?: string; model?: string }) {
    const r = await fetch(`${API_BASE}/api/v1/ai/providers/test`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    return r.json();
  },

  async saveAiSettings(payload: Record<string, unknown>) {
    const r = await fetch(`${API_BASE}/api/v1/ai/settings`, {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    if (!r.ok) throw new Error("Failed to save AI settings");
    return r.json();
  },

  async sendClipFeedback(taskId: string, clipId: string, thumb: 1 | -1, reason?: string) {
    const r = await fetch(`${API_BASE}/api/v1/tasks/${encodeURIComponent(taskId)}/clips/${encodeURIComponent(clipId)}/feedback`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ thumb, reason }),
    });
    if (!r.ok) throw new Error("Feedback failed");
    return r.json();
  },

  async storyEditClip(
    taskId: string,
    clipId: string,
    payload: { hook_text?: string; hook_technique?: string; outro_type?: string }
  ) {
    const r = await fetch(`${API_BASE}/api/v1/tasks/${encodeURIComponent(taskId)}/clips/${encodeURIComponent(clipId)}/story-edit`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    const data = await r.json();
    if (!r.ok) throw new Error(data.error || "Story edit failed");
    return data;
  },

  async showRelaxedClips(taskId: string) {
    const r = await fetch(`${API_BASE}/api/v1/tasks/${encodeURIComponent(taskId)}/show-relaxed`, { method: "POST" });
    if (!r.ok) throw new Error("Could not load relaxed candidates");
    return r.json();
  },

  async getClipTimeline(clipId: string) {
    const r = await fetch(`${API_BASE}/api/v1/clips/${encodeURIComponent(clipId)}/timeline`);
    if (!r.ok) throw new Error("Failed to load clip timeline");
    return r.json();
  },

  async applyTimelineOps(
    clipId: string,
    payload: { expected_revision?: number; label?: string; ops: unknown[] }
  ) {
    const r = await fetch(`${API_BASE}/api/v1/clips/${encodeURIComponent(clipId)}/timeline/ops`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    const data = await r.json();
    if (r.status === 409) {
      const err = new Error(data.error || "Revision conflict") as Error & {
        status?: number;
        currentRevision?: number;
        serverTimeline?: unknown;
      };
      err.status = 409;
      err.currentRevision = data.current_revision;
      err.serverTimeline = data.timeline;
      throw err;
    }
    if (!r.ok) throw new Error(data.error || "Failed to apply timeline ops");
    return data;
  },

  async listTimelineRevisions(clipId: string) {
    const r = await fetch(`${API_BASE}/api/v1/clips/${encodeURIComponent(clipId)}/timeline/revisions`);
    if (!r.ok) throw new Error("Failed to load timeline revisions");
    return r.json();
  },

  async restoreTimelineRevision(clipId: string, rev: number) {
    const r = await fetch(
      `${API_BASE}/api/v1/clips/${encodeURIComponent(clipId)}/timeline/restore/${rev}`,
      { method: "POST" }
    );
    const data = await r.json();
    if (!r.ok) throw new Error(data.error || "Failed to restore revision");
    return data;
  },

  async regenerateTimelineAi(clipId: string, resetAll = false) {
    const r = await fetch(
      `${API_BASE}/api/v1/clips/${encodeURIComponent(clipId)}/timeline/regenerate`,
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ reset_all: resetAll }),
      }
    );
    const data = await r.json();
    if (!r.ok) throw new Error(data.error || "Failed to regenerate timeline");
    return data;
  },
};
