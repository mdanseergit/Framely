"""Zero-dependency Python client for Framely /api/v1."""

from __future__ import annotations

import json
import urllib.error
import urllib.parse
import urllib.request
from typing import Any, Dict, Optional


class FramelyClient:
    def __init__(self, base_url: str = "http://localhost:8000", api_key: str = "") -> None:
        self.base_url = base_url.rstrip("/")
        self.api_key = api_key

    def _request(self, method: str, path: str, body: Optional[Dict[str, Any]] = None) -> Any:
        headers = {"Accept": "application/json"}
        if self.api_key:
            headers["Authorization"] = f"Bearer {self.api_key}"
        data = None
        if body is not None:
            headers["Content-Type"] = "application/json"
            data = json.dumps(body).encode("utf-8")
        req = urllib.request.Request(f"{self.base_url}{path}", data=data, headers=headers, method=method)
        try:
            with urllib.request.urlopen(req, timeout=30) as resp:
                raw = resp.read().decode("utf-8")
                return json.loads(raw) if raw else None
        except urllib.error.HTTPError as exc:
            detail = exc.read().decode("utf-8", errors="replace")
            raise RuntimeError(f"Framely API {exc.code}: {detail}") from exc

    def health(self) -> Dict[str, Any]:
        return self._request("GET", "/healthz")

    def list_videos(self, limit: int = 20) -> Dict[str, Any]:
        return self._request("GET", f"/api/v1/videos?limit={int(limit)}")

    def create_video(self, url: str, **options: Any) -> Dict[str, Any]:
        return self._request("POST", "/api/v1/videos", {"url": url, **options})

    def get_video(self, video_id: str) -> Dict[str, Any]:
        return self._request("GET", f"/api/v1/videos/{urllib.parse.quote(video_id)}")

    def delete_video(self, video_id: str) -> Dict[str, Any]:
        return self._request("DELETE", f"/api/v1/videos/{urllib.parse.quote(video_id)}")

    def find_moments(self, video_id: str, query: str, **options: Any) -> Dict[str, Any]:
        return self._request("POST", f"/api/v1/videos/{urllib.parse.quote(video_id)}/find-moments", {"query": query, **options})

    def summarize(self, video_id: str) -> Dict[str, Any]:
        return self._request("POST", f"/api/v1/videos/{urllib.parse.quote(video_id)}/summarize", {})

    def notes(self, video_id: str) -> Dict[str, Any]:
        return self._request("POST", f"/api/v1/videos/{urllib.parse.quote(video_id)}/notes", {})

    def mind_map(self, video_id: str) -> Dict[str, Any]:
        return self._request("POST", f"/api/v1/videos/{urllib.parse.quote(video_id)}/mind-map", {})

    def chat(self, video_id: str, question: str) -> Dict[str, Any]:
        return self._request("POST", f"/api/v1/videos/{urllib.parse.quote(video_id)}/chat", {"question": question})

    def transcript(self, video_id: str) -> Dict[str, Any]:
        return self._request("GET", f"/api/v1/videos/{urllib.parse.quote(video_id)}/transcript")

    def get_job(self, job_id: str) -> Dict[str, Any]:
        return self._request("GET", f"/api/v1/jobs/{urllib.parse.quote(job_id)}")
