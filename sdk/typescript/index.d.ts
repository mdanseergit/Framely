export interface FramelyClientOptions {
  baseUrl?: string;
  apiKey?: string;
}

export interface CreateVideoPayload {
  url: string;
  aspect_ratio?: string;
  num_clips?: number;
  caption_template?: string;
  translate_language?: string;
}

export class FramelyClient {
  baseUrl: string;
  apiKey: string;
  constructor(options?: FramelyClientOptions);
  health(): Promise<Record<string, unknown>>;
  listVideos(limit?: number): Promise<{ videos: Array<Record<string, unknown>> }>;
  createVideo(payload: CreateVideoPayload): Promise<{ job_id: string; video_id: string; status: string }>;
  getVideo(videoId: string): Promise<Record<string, unknown>>;
  deleteVideo(videoId: string): Promise<{ deleted: boolean; id: string }>;
  findMoments(videoId: string, query: string, options?: Record<string, unknown>): Promise<Record<string, unknown>>;
  summarize(videoId: string): Promise<Record<string, unknown>>;
  notes(videoId: string): Promise<Record<string, unknown>>;
  mindMap(videoId: string): Promise<Record<string, unknown>>;
  chat(videoId: string, question: string): Promise<Record<string, unknown>>;
  transcript(videoId: string): Promise<Record<string, unknown>>;
  enhance(videoId: string, options?: Record<string, unknown>): Promise<Record<string, unknown>>;
  getJob(jobId: string): Promise<Record<string, unknown>>;
  listClips(videoId: string): Promise<Array<Record<string, unknown>>>;
  getOpenApi(): Promise<Record<string, unknown>>;
}

export default FramelyClient;
