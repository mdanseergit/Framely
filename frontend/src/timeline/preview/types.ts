export interface CompositorSegment {
  id: string;
  timelineStartSec: number;
  timelineEndSec: number;
  src: string;
  sourceInSec: number;
  speed: number;
  volume: number;
  fit: "fill" | "fit" | "blur";
}

export interface CompositorAudioTrackItem {
  id: string;
  timelineStartSec: number;
  timelineEndSec: number;
  src: string;
  sourceInSec: number;
  speed: number;
  volume: number;
  fadeInSec: number;
  fadeOutSec: number;
}

export interface BrowserSupportInfo {
  hasRvfc: boolean;
  hasOffscreenCanvas: boolean;
  isFirefox: boolean;
  fallbackMode: boolean;
  fallbackReason: string | null;
}

export interface CompositorStatusSnapshot {
  playing: boolean;
  currentTimeSec: number;
  durationSec: number;
  audioBlocked: boolean;
  jassubReady: boolean;
  fallbackMode: boolean;
  fallbackReason: string | null;
  renderedFrames: number;
  droppedFrames: number;
  lastDrawMs: number;
}
