/**
 * Zero-dependency TypeScript/ESM client for Framely /api/v1.
 */
export class FramelyClient {
  constructor(options = {}) {
    this.baseUrl = (options.baseUrl || "http://localhost:8000").replace(/\/+$/, "");
    this.apiKey = options.apiKey || "";
  }

  async _request(method, path, body) {
    const headers = { Accept: "application/json" };
    if (this.apiKey) headers["Authorization"] = `Bearer ${this.apiKey}`;
    if (body !== undefined) headers["Content-Type"] = "application/json";
    const res = await fetch(`${this.baseUrl}${path}`, {
      method,
      headers,
      body: body !== undefined ? JSON.stringify(body) : undefined,
    });
    const text = await res.text();
    const data = text ? JSON.parse(text) : null;
    if (!res.ok) {
      const msg = data?.error || data?.detail || res.statusText;
      throw new Error(`Framely API ${res.status}: ${msg}`);
    }
    return data;
  }

  health() { return this._request("GET", "/healthz"); }
  listVideos(limit = 20) { return this._request("GET", `/api/v1/videos?limit=${limit}`); }
  createVideo(payload) { return this._request("POST", "/api/v1/videos", payload); }
  getVideo(videoId) { return this._request("GET", `/api/v1/videos/${encodeURIComponent(videoId)}`); }
  deleteVideo(videoId) { return this._request("DELETE", `/api/v1/videos/${encodeURIComponent(videoId)}`); }
  findMoments(videoId, query, options = {}) {
    return this._request("POST", `/api/v1/videos/${encodeURIComponent(videoId)}/find-moments`, { query, ...options });
  }
  summarize(videoId) { return this._request("POST", `/api/v1/videos/${encodeURIComponent(videoId)}/summarize`, {}); }
  notes(videoId) { return this._request("POST", `/api/v1/videos/${encodeURIComponent(videoId)}/notes`, {}); }
  mindMap(videoId) { return this._request("POST", `/api/v1/videos/${encodeURIComponent(videoId)}/mind-map`, {}); }
  chat(videoId, question) { return this._request("POST", `/api/v1/videos/${encodeURIComponent(videoId)}/chat`, { question }); }
  transcript(videoId) { return this._request("GET", `/api/v1/videos/${encodeURIComponent(videoId)}/transcript`); }
  enhance(videoId, options = {}) { return this._request("POST", `/api/v1/videos/${encodeURIComponent(videoId)}/enhance`, options); }
  getJob(jobId) { return this._request("GET", `/api/v1/jobs/${encodeURIComponent(jobId)}`); }
  listClips(videoId) { return this._request("GET", `/tasks/${encodeURIComponent(videoId)}/clips`); }
  getOpenApi() { return this._request("GET", "/api/v1/openapi.json"); }
}

export default FramelyClient;
