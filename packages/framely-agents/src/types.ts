export type Scope = "user" | "project";

export type TransportKind =
  | "http"
  | "http-url"
  | "windsurf-serverUrl"
  | "gemini-httpUrl"
  | "opencode-remote"
  | "opencode-local"
  | "cline-streamableHttp"
  | "openclaw-http"
  | "stdio-bridge";

export interface PlatformPaths {
  darwin?: string;
  win32?: string;
  linux?: string;
  default: string;
}

export interface ClientSpec {
  id: string;
  name: string;
  category: string;
  shortNote: string;
  verified: boolean;
  schemaVerified: boolean;
  lastChecked: string;
  docUrl: string;
  format: "json" | "toml";
  rootPath: string[];
  supportsProject: boolean;
  configPaths: {
    user: PlatformPaths;
    project?: PlatformPaths;
  };
  skillPaths: {
    user: string;
    project: string;
  };
  detectPaths: string[];
  detectCommands: string[];
  transport: TransportKind;
  cliQuickCommand?: string;
}

export interface BackupRecord {
  filePath: string;
  backupPath?: string;
  createdNew: boolean;
  clientId: string;
  kind: "mcp" | "skill";
  timestamp: string;
}

export interface PlannedAction {
  clientId: string;
  clientName: string;
  kind: "mcp" | "skill";
  targetPath: string;
  operation: "create" | "update" | "skip" | "duplicate-warning" | "error";
  detail: string;
}
