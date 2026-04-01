import { invoke } from "@tauri-apps/api/core";

export type Playlist = {
  id: string;
  title: string;
  tracks: number;
};

export type Notice = {
  kind: "info" | "error";
  text: string;
};

export type JobStatus = "queued" | "running" | "done" | "error" | string;

export type Job = {
  id: string;
  action: string;
  status: JobStatus;
  created_at?: number;
  started_at?: number | null;
  finished_at?: number | null;
  logs?: string[];
  result?: unknown;
  error?: string | null;
};

export type SplitMode = "year" | "decade";
export type BuildTargetMode = "existing" | "new";

export type SplitPayload = {
  playlist_id: string;
  prefix: string;
  mode: SplitMode;
};

export type BuildPayload = {
  deezer_playlist_id: string;
  target_playlist_id?: string;
  new_playlist_name?: string;
};

export type DownloadPayload = {
  playlist_id: string;
};

export type DeezerDeletePayload = {
  playlist_ids: string[];
};

export type SplitPreviewTarget = {
  title: string;
  tracks: number;
  exists: boolean;
};

export type SplitPreview = {
  preview_only: true;
  groups: number;
  new_playlists_needed: number;
  unknown_count: number;
  targets: SplitPreviewTarget[];
};

export type FuviBuildPreview = {
  preview_only: true;
  source_tracks: number;
  addable: number;
  already_present: number;
  not_found: number;
};

export type FuviDownloadPreview = {
  preview_only: true;
  total_tracks: number;
  local_files: number;
  pending_estimate: number;
};

export type DeezerDeleteTarget = {
  id: string;
  title: string;
  tracks: number;
};

export type DeezerDeletePreview = {
  preview_only: true;
  total_playlists: number;
  selected_count: number;
  targets: DeezerDeleteTarget[];
  missing_ids: string[];
};

export type DeezerDeleteResult = {
  preview_only: false;
  total_playlists: number;
  selected_count: number;
  deleted: Array<{ id: string; title: string }>;
  failed: Array<{ id: string; title: string; error: string }>;
  missing_ids: string[];
};

export type QuotaSummary = {
  exceeded: boolean;
  skipped: number;
  message: string;
};

export type SoundcloudStatus = {
  connected: boolean;
  display_name: string | null;
};

export type DeezerArlStatus = {
  exists: boolean;
  valid: boolean;
  user_name: string | null;
  is_free_account: boolean | null;
  error: string | null;
};

export type CookieProvider = "fuvi" | "soundcloud";

export type CookieStatus = {
  provider: CookieProvider;
  file_name: string;
  exists: boolean;
  valid_json: boolean;
  cookie_count: number;
  size_bytes: number;
  updated_at: number | null;
  error: string | null;
  auth_valid: boolean | null;
  auth_error: string | null;
  ready: boolean;
};

export type CookiesStatus = {
  fuvi: CookieStatus;
  soundcloud: CookieStatus;
};

export type DownloadsDirectory = {
  path: string;
  is_default: boolean;
};

type PlaylistsResponse = {
  playlists: Playlist[];
};

type CookiesStatusResponse = {
  cookies: CookiesStatus;
};

type JobsResponse = {
  jobs: Job[];
};

type StartJobResponse = {
  job_id: string;
};

type CookieUploadResponse = {
  ok: boolean;
  cookie: CookieStatus;
};

type DownloadsDirectoryResponse = DownloadsDirectory;

const POLL_INTERVAL_MS = 1500;
const MAX_POLL_ATTEMPTS = 240;

async function invokeT<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  return invoke<T>(command, args);
}

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => {
    window.setTimeout(resolve, ms);
  });
}

function asRecord(value: unknown): Record<string, unknown> | null {
  if (!value || typeof value !== "object" || Array.isArray(value)) {
    return null;
  }
  return value as Record<string, unknown>;
}

function toSafeInt(value: unknown): number {
  if (typeof value === "number" && Number.isFinite(value)) {
    return value;
  }
  if (typeof value === "string") {
    const parsed = Number.parseInt(value, 10);
    return Number.isFinite(parsed) ? parsed : 0;
  }
  return 0;
}

export async function saveDeezerArl(arl: string): Promise<DeezerArlStatus> {
  return invokeT<DeezerArlStatus>("save_deezer_arl", { arl });
}

export async function getDeezerArlStatus(): Promise<DeezerArlStatus> {
  return invokeT<DeezerArlStatus>("get_deezer_arl_status");
}

export async function deleteDeezerArl(): Promise<void> {
  return invokeT<void>("delete_deezer_arl");
}

export async function getSoundcloudStatus(): Promise<SoundcloudStatus> {
  const payload = await invokeT<{ status: SoundcloudStatus }>("get_soundcloud_status");
  return payload.status;
}

export async function getSoundcloudPlaylists(): Promise<Playlist[]> {
  const payload = await invokeT<PlaylistsResponse>("get_soundcloud_playlists");
  return Array.isArray(payload.playlists) ? payload.playlists : [];
}

export async function soundcloudDisconnect(): Promise<void> {
  await invokeT<void>("soundcloud_disconnect");
}

export async function disconnectProvider(provider: CookieProvider): Promise<void> {
  await invokeT<void>("disconnect_provider", { provider });
}

export async function getDeezerPlaylists(): Promise<Playlist[]> {
  const payload = await invokeT<PlaylistsResponse>("get_deezer_playlists");
  return Array.isArray(payload.playlists) ? payload.playlists : [];
}

export async function getFuviPlaylists(): Promise<Playlist[]> {
  const payload = await invokeT<PlaylistsResponse>("get_fuvi_playlists");
  return Array.isArray(payload.playlists) ? payload.playlists : [];
}

export async function getCookiesStatus(): Promise<CookiesStatus> {
  const payload = await invokeT<CookiesStatusResponse>("get_cookies_status");
  return payload.cookies;
}

export async function getDownloadsDirectory(): Promise<DownloadsDirectory> {
  return invokeT<DownloadsDirectoryResponse>("get_downloads_directory");
}

export async function setDownloadsDirectory(path: string): Promise<DownloadsDirectory> {
  return invokeT<DownloadsDirectoryResponse>("set_downloads_directory", { path });
}

export async function pickDownloadsDirectory(): Promise<string | null> {
  return invokeT<string | null>("pick_downloads_directory");
}

export async function getJob(jobId: string): Promise<Job> {
  return invokeT<Job>("get_job", { jobId });
}

export async function getJobsSummary(): Promise<Job[]> {
  const payload = await invokeT<JobsResponse>("list_jobs");
  return Array.isArray(payload.jobs) ? payload.jobs : [];
}

export async function getJobsDetailed(limit = 6): Promise<Job[]> {
  const summary = await getJobsSummary();
  const selected = [...summary]
    .sort((a, b) => (b.created_at ?? 0) - (a.created_at ?? 0))
    .slice(0, limit);

  if (selected.length === 0) {
    return [];
  }

  const detailed = await Promise.all(
    selected.map(async (job) => {
      try {
        return await getJob(job.id);
      } catch {
        return job;
      }
    })
  );

  const map = new Map(detailed.map((job) => [job.id, job]));
  return summary.map((job) => map.get(job.id) ?? job);
}

export async function startJob(action: string, payload: Record<string, unknown>): Promise<string> {
  const response = await invokeT<StartJobResponse>("start_job", {
    action,
    payload,
  });
  return response.job_id;
}

export async function uploadCookiesJson(
  provider: CookieProvider,
  content: string
): Promise<CookieStatus> {
  const response = await invokeT<CookieUploadResponse>("upload_cookies_json", {
    provider,
    content,
  });
  return response.cookie;
}

export async function waitForTerminalJob(
  jobId: string,
  onTick?: (job: Job) => void
): Promise<Job> {
  for (let attempt = 0; attempt < MAX_POLL_ATTEMPTS; attempt += 1) {
    const job = await getJob(jobId);
    onTick?.(job);

    if (job.status === "done" || job.status === "error") {
      return job;
    }

    await sleep(POLL_INTERVAL_MS);
  }

  throw new Error(`Timeout polling job ${jobId}`);
}

export function toSplitPreview(result: unknown): SplitPreview | null {
  const payload = asRecord(result);
  if (!payload || payload.preview_only !== true) {
    return null;
  }

  const targetsRaw = Array.isArray(payload.targets) ? payload.targets : [];
  const targets: SplitPreviewTarget[] = [];

  for (const item of targetsRaw) {
    const target = asRecord(item);
    if (!target) {
      continue;
    }

    targets.push({
      title: typeof target.title === "string" ? target.title : "Sans titre",
      tracks: toSafeInt(target.tracks),
      exists: target.exists === true,
    });
  }

  return {
    preview_only: true,
    groups: toSafeInt(payload.groups),
    new_playlists_needed: toSafeInt(payload.new_playlists_needed),
    unknown_count: toSafeInt(payload.unknown_count),
    targets,
  };
}

export function toFuviBuildPreview(result: unknown): FuviBuildPreview | null {
  const payload = asRecord(result);
  if (!payload || payload.preview_only !== true) {
    return null;
  }

  return {
    preview_only: true,
    source_tracks: toSafeInt(payload.source_tracks),
    addable: toSafeInt(payload.addable),
    already_present: toSafeInt(payload.already_present),
    not_found: toSafeInt(payload.not_found),
  };
}

export function toFuviDownloadPreview(result: unknown): FuviDownloadPreview | null {
  const payload = asRecord(result);
  if (!payload || payload.preview_only !== true) {
    return null;
  }

  return {
    preview_only: true,
    total_tracks: toSafeInt(payload.total_tracks),
    local_files: toSafeInt(payload.local_files),
    pending_estimate: toSafeInt(payload.pending_estimate),
  };
}

export function toDeezerDeletePreview(result: unknown): DeezerDeletePreview | null {
  const payload = asRecord(result);
  if (!payload || payload.preview_only !== true) {
    return null;
  }

  const targetsRaw = Array.isArray(payload.targets) ? payload.targets : [];
  const targets: DeezerDeleteTarget[] = [];
  for (const item of targetsRaw) {
    const target = asRecord(item);
    if (!target) {
      continue;
    }
    targets.push({
      id: typeof target.id === "string" ? target.id : "",
      title: typeof target.title === "string" ? target.title : "Sans titre",
      tracks: toSafeInt(target.tracks),
    });
  }

  const missingRaw = Array.isArray(payload.missing_ids) ? payload.missing_ids : [];
  const missing_ids = missingRaw
    .map((item) => (typeof item === "string" ? item : ""))
    .filter(Boolean);

  return {
    preview_only: true,
    total_playlists: toSafeInt(payload.total_playlists),
    selected_count: toSafeInt(payload.selected_count),
    targets,
    missing_ids,
  };
}

export function toDeezerDeleteResult(result: unknown): DeezerDeleteResult | null {
  const payload = asRecord(result);
  if (!payload || payload.preview_only !== false) {
    return null;
  }

  const deletedRaw = Array.isArray(payload.deleted) ? payload.deleted : [];
  const deleted = deletedRaw
    .map((item) => {
      const row = asRecord(item);
      if (!row) {
        return null;
      }
      const id = typeof row.id === "string" ? row.id : "";
      const title = typeof row.title === "string" ? row.title : "Sans titre";
      if (!id) {
        return null;
      }
      return { id, title };
    })
    .filter((item): item is { id: string; title: string } => item !== null);

  const failedRaw = Array.isArray(payload.failed) ? payload.failed : [];
  const failed = failedRaw
    .map((item) => {
      const row = asRecord(item);
      if (!row) {
        return null;
      }
      const id = typeof row.id === "string" ? row.id : "";
      const title = typeof row.title === "string" ? row.title : "Sans titre";
      const error = typeof row.error === "string" ? row.error : "Erreur inconnue";
      if (!id) {
        return null;
      }
      return { id, title, error };
    })
    .filter((item): item is { id: string; title: string; error: string } => item !== null);

  const missingRaw = Array.isArray(payload.missing_ids) ? payload.missing_ids : [];
  const missing_ids = missingRaw
    .map((item) => (typeof item === "string" ? item : ""))
    .filter(Boolean);

  return {
    preview_only: false,
    total_playlists: toSafeInt(payload.total_playlists),
    selected_count: toSafeInt(payload.selected_count),
    deleted,
    failed,
    missing_ids,
  };
}

export function getQuotaSummary(result: unknown): QuotaSummary {
  const payload = asRecord(result);
  if (!payload || payload.quota_exceeded !== true) {
    return { exceeded: false, skipped: 0, message: "" };
  }

  const skipped = Array.isArray(payload.skipped_due_quota) ? payload.skipped_due_quota.length : 0;
  const message = typeof payload.quota_message === "string" ? payload.quota_message : "";
  return {
    exceeded: true,
    skipped,
    message,
  };
}

export function buildJobLines(job: Job): string[] {
  const maxLogs = 12;
  const maxResult = 14;

  const baseLogs = job.logs && job.logs.length > 0 ? [...job.logs] : ["Aucun log pour le moment."];
  const lines = baseLogs.slice(-maxLogs);
  if (baseLogs.length > maxLogs) {
    lines.unshift(`... ${baseLogs.length - maxLogs} lignes masquees`);
  }

  if (job.status === "done" && job.result) {
    lines.push("", "Resultat:");
    const resultLines = JSON.stringify(job.result, null, 2).split("\n");
    if (resultLines.length > maxResult) {
      lines.push(...resultLines.slice(0, maxResult));
      lines.push(`... ${resultLines.length - maxResult} lignes masquees`);
    } else {
      lines.push(...resultLines);
    }
  }

  if (job.status === "error" && job.error) {
    lines.push("", "Erreur:");
    const errorLines = job.error.split("\n");
    if (errorLines.length > maxResult) {
      lines.push(...errorLines.slice(0, maxResult));
      lines.push(`... ${errorLines.length - maxResult} lignes masquees`);
    } else {
      lines.push(...errorLines);
    }
  }

  return lines;
}
