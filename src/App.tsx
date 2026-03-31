import { useCallback, useEffect, useMemo, useState } from "react";
import "./App.css";
import {
  buildJobLines,
  getCookiesStatus,
  getDownloadsDirectory,
  getDeezerPlaylists,
  getFuviPlaylists,
  getJobsDetailed,
  pickDownloadsDirectory,
  getQuotaSummary,
  setDownloadsDirectory,
  startJob,
  toDeezerDeletePreview,
  toDeezerDeleteResult,
  toFuviBuildPreview,
  toFuviDownloadPreview,
  toSplitPreview,
  uploadCookiesJson,
  waitForTerminalJob,
  type BuildPayload,
  type BuildTargetMode,
  type CookieProvider,
  type CookieStatus,
  type CookiesStatus,
  type DeezerDeletePayload,
  type DeezerDeletePreview,
  type DownloadsDirectory,
  type DownloadPayload,
  type Job,
  type Notice,
  type Playlist,
  type SplitMode,
  type SplitPayload,
} from "./lib/music-manager";

type SplitFormState = {
  playlistId: string;
  prefix: string;
  mode: SplitMode;
};

type BuildFormState = {
  deezerPlaylistId: string;
  targetMode: BuildTargetMode;
  targetPlaylistId: string;
  newPlaylistName: string;
};

type DownloadFormState = {
  playlistId: string;
};

const emptyCookiesStatus: CookiesStatus = {
  deezer: {
    provider: "deezer",
    file_name: "www.deezer.com_cookies.json",
    exists: false,
    valid_json: false,
    cookie_count: 0,
    size_bytes: 0,
    updated_at: null,
    error: null,
    auth_valid: null,
    auth_error: null,
    ready: false,
  },
  fuvi: {
    provider: "fuvi",
    file_name: "music.fuvi-clan.com_cookies.json",
    exists: false,
    valid_json: false,
    cookie_count: 0,
    size_bytes: 0,
    updated_at: null,
    error: null,
    auth_valid: null,
    auth_error: null,
    ready: false,
  },
};

function toErrorMessage(error: unknown): string {
  if (error instanceof Error && error.message.trim()) {
    return error.message;
  }
  if (typeof error === "string" && error.trim()) {
    return error;
  }
  return "Erreur inconnue";
}

function App() {
  const [deezerPlaylists, setDeezerPlaylists] = useState<Playlist[]>([]);
  const [fuviPlaylists, setFuviPlaylists] = useState<Playlist[]>([]);
  const [cookies, setCookies] = useState<CookiesStatus>(emptyCookiesStatus);
  const [downloadsDirectory, setDownloadsDirectoryState] = useState<DownloadsDirectory | null>(
    null
  );
  const [jobs, setJobs] = useState<Job[]>([]);

  const [notice, setNotice] = useState<Notice | null>(null);
  const [loadingData, setLoadingData] = useState(true);
  const [refreshingData, setRefreshingData] = useState(false);
  const [runningAction, setRunningAction] = useState<string | null>(null);
  const [uploadingCookies, setUploadingCookies] = useState<CookieProvider | null>(null);

  const [splitForm, setSplitForm] = useState<SplitFormState>({
    playlistId: "",
    prefix: "",
    mode: "year",
  });
  const [splitPending, setSplitPending] = useState<{
    payload: SplitPayload;
    preview: NonNullable<ReturnType<typeof toSplitPreview>>;
  } | null>(null);

  const [buildForm, setBuildForm] = useState<BuildFormState>({
    deezerPlaylistId: "",
    targetMode: "existing",
    targetPlaylistId: "",
    newPlaylistName: "",
  });
  const [buildPending, setBuildPending] = useState<{
    payload: BuildPayload;
    preview: NonNullable<ReturnType<typeof toFuviBuildPreview>>;
  } | null>(null);

  const [downloadForm, setDownloadForm] = useState<DownloadFormState>({
    playlistId: "",
  });
  const [downloadPending, setDownloadPending] = useState<{
    payload: DownloadPayload;
    preview: NonNullable<ReturnType<typeof toFuviDownloadPreview>>;
  } | null>(null);

  const [deezerManageQuery, setDeezerManageQuery] = useState("");
  const [deezerSelectedIds, setDeezerSelectedIds] = useState<string[]>([]);
  const [deezerDeletePending, setDeezerDeletePending] = useState<{
    payload: DeezerDeletePayload;
    preview: DeezerDeletePreview;
  } | null>(null);

  const actionBusy = runningAction !== null || uploadingCookies !== null;

  const validCookies = useMemo(
    () => [cookies.deezer.ready, cookies.fuvi.ready].filter(Boolean).length,
    [cookies.deezer.ready, cookies.fuvi.ready]
  );

  const activeJobs = useMemo(
    () => jobs.filter((job) => job.status === "queued" || job.status === "running").length,
    [jobs]
  );

  const failedJobs = useMemo(
    () => jobs.filter((job) => job.status === "error").length,
    [jobs]
  );

  const statusLine = useMemo(() => {
    if (loadingData) {
      return "Chargement des playlists Deezer/Fuvi...";
    }

    return `Pret: ${deezerPlaylists.length} playlists Deezer, ${fuviPlaylists.length} playlists Fuvi, ${validCookies}/2 cookies valides`;
  }, [deezerPlaylists.length, fuviPlaylists.length, loadingData, validCookies]);

  const deezerFilteredPlaylists = useMemo(() => {
    const query = deezerManageQuery.trim().toLowerCase();
    if (!query) {
      return deezerPlaylists;
    }

    return deezerPlaylists.filter((playlist) => {
      return (
        playlist.title.toLowerCase().includes(query) || playlist.id.toLowerCase().includes(query)
      );
    });
  }, [deezerManageQuery, deezerPlaylists]);

  const deezerSelectedSet = useMemo(() => new Set(deezerSelectedIds), [deezerSelectedIds]);

  const splitTargetsPreview = useMemo(
    () => (splitPending ? splitPending.preview.targets.slice(0, 8) : []),
    [splitPending]
  );

  const splitTargetsRemaining = splitPending
    ? Math.max(splitPending.preview.targets.length - splitTargetsPreview.length, 0)
    : 0;

  const refreshJobs = useCallback(async () => {
    const detailedJobs = await getJobsDetailed(6);
    setJobs(detailedJobs);
  }, []);

  const refreshAllData = useCallback(async () => {
    setRefreshingData(true);
    try {
      const [nextDeezer, nextFuvi, nextCookies, nextDownloadsDirectory] = await Promise.all([
        getDeezerPlaylists(),
        getFuviPlaylists(),
        getCookiesStatus(),
        getDownloadsDirectory(),
      ]);

      setDeezerPlaylists(nextDeezer);
      setFuviPlaylists(nextFuvi);
      setCookies(nextCookies);
      setDownloadsDirectoryState(nextDownloadsDirectory);
      await refreshJobs();
    } catch (error) {
      setNotice({ kind: "error", text: toErrorMessage(error) });
    } finally {
      setLoadingData(false);
      setRefreshingData(false);
    }
  }, [refreshJobs]);

  useEffect(() => {
    void refreshAllData();
  }, [refreshAllData]);

  useEffect(() => {
    const interval = window.setInterval(() => {
      void refreshJobs();
    }, 2000);

    return () => {
      window.clearInterval(interval);
    };
  }, [refreshJobs]);

  useEffect(() => {
    setSplitForm((current) => {
      const hasCurrent = deezerPlaylists.some((item) => item.id === current.playlistId);
      const nextPlaylistId = hasCurrent ? current.playlistId : "";
      if (nextPlaylistId === current.playlistId) {
        return current;
      }
      return {
        ...current,
        playlistId: nextPlaylistId,
      };
    });

    setBuildForm((current) => {
      const hasDeezer = deezerPlaylists.some((item) => item.id === current.deezerPlaylistId);
      const hasFuvi = fuviPlaylists.some((item) => item.id === current.targetPlaylistId);
      const nextDeezer = hasDeezer ? current.deezerPlaylistId : "";
      const nextFuvi = hasFuvi ? current.targetPlaylistId : "";

      if (nextDeezer === current.deezerPlaylistId && nextFuvi === current.targetPlaylistId) {
        return current;
      }

      return {
        ...current,
        deezerPlaylistId: nextDeezer,
        targetPlaylistId: nextFuvi,
      };
    });

    setDownloadForm((current) => {
      const hasCurrent = fuviPlaylists.some((item) => item.id === current.playlistId);
      const nextPlaylistId = hasCurrent ? current.playlistId : "";
      if (nextPlaylistId === current.playlistId) {
        return current;
      }
      return {
        playlistId: nextPlaylistId,
      };
    });

    setDeezerSelectedIds((current) => {
      const availableIds = new Set(deezerPlaylists.map((playlist) => playlist.id));
      const next = current.filter((id) => availableIds.has(id));
      return next.length === current.length ? current : next;
    });
  }, [deezerPlaylists, fuviPlaylists]);

  const runJob = useCallback(
    async (config: {
      action: "deezer_split" | "deezer_delete" | "fuvi_build" | "fuvi_download";
      payload: Record<string, unknown>;
      actionLabel: string;
    }): Promise<Job> => {
      setRunningAction(config.actionLabel);

      try {
        const jobId = await startJob(config.action, config.payload);
        setNotice({ kind: "info", text: `Job lance: ${config.actionLabel} (${jobId})` });

        await refreshJobs();
        const terminal = await waitForTerminalJob(jobId, () => {
          void refreshJobs();
        });

        await refreshAllData();

        if (terminal.status === "error") {
          throw new Error(terminal.error || `Le job ${jobId} a echoue.`);
        }

        return terminal;
      } finally {
        setRunningAction(null);
      }
    },
    [refreshAllData, refreshJobs]
  );

  async function handleSplitPreviewSubmit(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setSplitPending(null);

    if (!splitForm.playlistId) {
      setNotice({ kind: "error", text: "Selectionne une playlist Deezer." });
      return;
    }

    const payload: SplitPayload = {
      playlist_id: splitForm.playlistId,
      prefix: splitForm.prefix.trim(),
      mode: splitForm.mode,
    };

    try {
      const job = await runJob({
        action: "deezer_split",
        payload: { ...payload, dry_run: true },
        actionLabel: "Split Deezer (etat)",
      });

      const preview = toSplitPreview(job.result);
      if (!preview) {
        setNotice({ kind: "error", text: "Impossible de lire l'etat du split." });
        return;
      }

      setSplitPending({ payload, preview });
      setNotice({ kind: "info", text: "Etat split genere. Confirme ou annule." });
    } catch (error) {
      setNotice({ kind: "error", text: toErrorMessage(error) });
    }
  }

  async function handleSplitConfirm() {
    if (!splitPending) {
      return;
    }

    const payload = splitPending.payload;
    setSplitPending(null);

    try {
      const job = await runJob({
        action: "deezer_split",
        payload: { ...payload, dry_run: false },
        actionLabel: "Split Deezer (execution)",
      });

      const quota = getQuotaSummary(job.result);
      if (quota.exceeded) {
        setNotice({
          kind: "error",
          text: `Quota Deezer atteint: ${quota.skipped} playlists non creees. ${quota.message}`,
        });
        return;
      }

      setNotice({ kind: "info", text: "Split Deezer termine." });
    } catch (error) {
      setNotice({ kind: "error", text: toErrorMessage(error) });
    }
  }

  async function handleBuildPreviewSubmit(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setBuildPending(null);

    if (!buildForm.deezerPlaylistId) {
      setNotice({ kind: "error", text: "Selectionne une playlist Deezer source." });
      return;
    }

    if (buildForm.targetMode === "new" && !buildForm.newPlaylistName.trim()) {
      setNotice({ kind: "error", text: "Saisis un nom de nouvelle playlist Fuvi." });
      return;
    }

    if (buildForm.targetMode === "existing" && !buildForm.targetPlaylistId) {
      setNotice({ kind: "error", text: "Selectionne une playlist Fuvi cible." });
      return;
    }

    const payload: BuildPayload = {
      deezer_playlist_id: buildForm.deezerPlaylistId,
      ...(buildForm.targetMode === "new"
        ? { new_playlist_name: buildForm.newPlaylistName.trim() }
        : { target_playlist_id: buildForm.targetPlaylistId }),
    };

    try {
      const job = await runJob({
        action: "fuvi_build",
        payload: { ...payload, dry_run: true },
        actionLabel: "Deezer -> Fuvi (etat)",
      });

      const preview = toFuviBuildPreview(job.result);
      if (!preview) {
        setNotice({ kind: "error", text: "Impossible de lire l'etat Deezer -> Fuvi." });
        return;
      }

      setBuildPending({ payload, preview });
      setNotice({ kind: "info", text: "Etat Deezer -> Fuvi genere. Confirme ou annule." });
    } catch (error) {
      setNotice({ kind: "error", text: toErrorMessage(error) });
    }
  }

  async function handleBuildConfirm() {
    if (!buildPending) {
      return;
    }

    const payload = buildPending.payload;
    setBuildPending(null);

    try {
      await runJob({
        action: "fuvi_build",
        payload: { ...payload, dry_run: false },
        actionLabel: "Deezer -> Fuvi (execution)",
      });
      setNotice({ kind: "info", text: "Ajout Deezer -> Fuvi termine." });
    } catch (error) {
      setNotice({ kind: "error", text: toErrorMessage(error) });
    }
  }

  async function handleDownloadPreviewSubmit(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setDownloadPending(null);

    if (!downloadForm.playlistId) {
      setNotice({ kind: "error", text: "Selectionne une playlist Fuvi." });
      return;
    }

    const payload: DownloadPayload = {
      playlist_id: downloadForm.playlistId,
    };

    try {
      const job = await runJob({
        action: "fuvi_download",
        payload: { ...payload, dry_run: true },
        actionLabel: "Telechargement Fuvi (etat)",
      });

      const preview = toFuviDownloadPreview(job.result);
      if (!preview) {
        setNotice({ kind: "error", text: "Impossible de lire l'etat du telechargement." });
        return;
      }

      setDownloadPending({ payload, preview });
      setNotice({ kind: "info", text: "Etat telechargement genere. Confirme ou annule." });
    } catch (error) {
      setNotice({ kind: "error", text: toErrorMessage(error) });
    }
  }

  async function handleDownloadConfirm() {
    if (!downloadPending) {
      return;
    }

    const payload = downloadPending.payload;
    setDownloadPending(null);

    try {
      await runJob({
        action: "fuvi_download",
        payload: { ...payload, dry_run: false },
        actionLabel: "Telechargement Fuvi (execution)",
      });
      setNotice({ kind: "info", text: "Telechargement Fuvi termine." });
    } catch (error) {
      setNotice({ kind: "error", text: toErrorMessage(error) });
    }
  }

  function toggleDeezerSelection(playlistId: string) {
    setDeezerSelectedIds((current) => {
      const exists = current.includes(playlistId);
      if (exists) {
        return current.filter((id) => id !== playlistId);
      }
      return [...current, playlistId];
    });
    setDeezerDeletePending(null);
  }

  function selectAllFilteredDeezer() {
    setDeezerSelectedIds((current) => {
      const next = new Set(current);
      for (const playlist of deezerFilteredPlaylists) {
        next.add(playlist.id);
      }
      return Array.from(next);
    });
    setDeezerDeletePending(null);
  }

  function clearDeezerSelection() {
    setDeezerSelectedIds([]);
    setDeezerDeletePending(null);
  }

  async function handleDeezerDeletePreviewSubmit(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setDeezerDeletePending(null);

    if (deezerSelectedIds.length === 0) {
      setNotice({
        kind: "error",
        text: "Selectionne au moins une playlist Deezer a supprimer.",
      });
      return;
    }

    const payload: DeezerDeletePayload = {
      playlist_ids: deezerSelectedIds,
    };

    try {
      const job = await runJob({
        action: "deezer_delete",
        payload: { ...payload, dry_run: true },
        actionLabel: "Suppression Deezer (etat)",
      });

      const preview = toDeezerDeletePreview(job.result);
      if (!preview) {
        setNotice({ kind: "error", text: "Impossible de lire l'etat de suppression Deezer." });
        return;
      }

      setDeezerDeletePending({ payload, preview });
      setNotice({ kind: "info", text: "Etat suppression Deezer genere. Confirme ou annule." });
    } catch (error) {
      setNotice({ kind: "error", text: toErrorMessage(error) });
    }
  }

  async function handleDeezerDeleteConfirm() {
    if (!deezerDeletePending) {
      return;
    }

    const payload = deezerDeletePending.payload;
    setDeezerDeletePending(null);

    try {
      const job = await runJob({
        action: "deezer_delete",
        payload: { ...payload, dry_run: false },
        actionLabel: "Suppression Deezer (execution)",
      });

      const result = toDeezerDeleteResult(job.result);
      if (!result) {
        setNotice({ kind: "error", text: "Resultat suppression Deezer illisible." });
        return;
      }

      if (result.deleted.length > 0) {
        const deletedIds = new Set(result.deleted.map((item) => item.id));
        setDeezerSelectedIds((current) => current.filter((id) => !deletedIds.has(id)));
      }

      if (result.failed.length > 0) {
        setNotice({
          kind: "error",
          text: `${result.deleted.length} playlists supprimees, ${result.failed.length} en echec.`,
        });
      } else {
        setNotice({ kind: "info", text: `${result.deleted.length} playlists Deezer supprimees.` });
      }
    } catch (error) {
      setNotice({ kind: "error", text: toErrorMessage(error) });
    }
  }

  async function handleCookieUpload(
    provider: CookieProvider,
    event: React.ChangeEvent<HTMLInputElement>
  ) {
    const file = event.target.files?.[0];
    event.target.value = "";

    if (!file) {
      return;
    }

    if (!file.name.toLowerCase().endsWith(".json")) {
      setNotice({ kind: "error", text: "Choisis un fichier .json pour les cookies." });
      return;
    }

    setUploadingCookies(provider);
    try {
      const content = await file.text();
      const result = await uploadCookiesJson(provider, content);
      await refreshAllData();

      if (result.ready) {
        setNotice({
          kind: "info",
          text: `Cookies ${provider} valides (${result.cookie_count} cookies).`,
        });
      } else {
        const reason = result.auth_error || result.error || "session non valide";
        setNotice({
          kind: "error",
          text: `Cookies ${provider} uploades mais invalides: ${reason}`,
        });
      }
    } catch (error) {
      setNotice({ kind: "error", text: toErrorMessage(error) });
    } finally {
      setUploadingCookies(null);
    }
  }

  async function handleChooseDownloadsDirectory() {
    if (actionBusy) {
      return;
    }

    try {
      const selected = await pickDownloadsDirectory();
      if (!selected || selected.trim().length === 0) {
        return;
      }

      const next = await setDownloadsDirectory(selected);
      setDownloadsDirectoryState(next);
      setNotice({
        kind: "info",
        text: `Dossier de telechargement mis a jour: ${next.path}`,
      });
    } catch (error) {
      setNotice({ kind: "error", text: toErrorMessage(error) });
    }
  }

  async function handleResetDownloadsDirectory() {
    if (actionBusy) {
      return;
    }

    try {
      const next = await setDownloadsDirectory("");
      setDownloadsDirectoryState(next);
      setNotice({
        kind: "info",
        text: `Dossier par defaut restaure: ${next.path}`,
      });
    } catch (error) {
      setNotice({ kind: "error", text: toErrorMessage(error) });
    }
  }

  function formatCookieTime(value: number | null): string {
    if (!value) {
      return "jamais";
    }
    return new Date(value * 1000).toLocaleString("fr-FR");
  }

  function cookieBadgeLabel(cookie: CookieStatus): string {
    if (!cookie.exists) {
      return "absent";
    }
    if (!cookie.valid_json) {
      return "json invalide";
    }
    if (cookie.auth_valid === false) {
      return "session invalide";
    }
    if (cookie.ready) {
      return "valide";
    }
    return "verification";
  }

  const canRunBuild =
    buildForm.targetMode === "new"
      ? Boolean(buildForm.deezerPlaylistId && buildForm.newPlaylistName.trim())
      : Boolean(buildForm.deezerPlaylistId && buildForm.targetPlaylistId);

  return (
    <main className="app-shell">
      <header className="hero">
        <div>
          <h1>Fuvi Clan Migre - React + Rust</h1>
          <p>{statusLine}</p>
        </div>
        <button
          className="primary"
          type="button"
          onClick={() => {
            void refreshAllData();
          }}
          disabled={refreshingData || actionBusy}
        >
          {refreshingData ? "Actualisation..." : "Actualiser"}
        </button>
      </header>

      <section className="summary-grid" aria-label="Synthese">
        <article className="summary-card">
          <span>Playlists Deezer</span>
          <strong>{deezerPlaylists.length}</strong>
        </article>
        <article className="summary-card">
          <span>Playlists Fuvi</span>
          <strong>{fuviPlaylists.length}</strong>
        </article>
        <article className="summary-card">
          <span>Cookies valides</span>
          <strong>{validCookies}/2</strong>
        </article>
        <article className="summary-card">
          <span>Jobs actifs / erreurs</span>
          <strong>
            {activeJobs} / {failedJobs}
          </strong>
        </article>
      </section>

      {notice ? (
        <section className={`notice ${notice.kind}`} role="status">
          {notice.text}
        </section>
      ) : null}

      <section className="panels-grid">
        <article className="panel">
          <h2>Cookies</h2>
          <div className="cookie-grid">
            {(["deezer", "fuvi"] as CookieProvider[]).map((provider) => {
              const cookie = cookies[provider];
              return (
                <div key={provider} className="cookie-card">
                  <div className="cookie-head">
                    <h3>{provider.toUpperCase()}</h3>
                    <span className={`badge ${cookie.ready ? "ok" : "warn"}`}>
                      {cookieBadgeLabel(cookie)}
                    </span>
                  </div>
                  <p>Fichier: {cookie.file_name}</p>
                  <p>Cookies: {cookie.cookie_count}</p>
                  <p>Mise a jour: {formatCookieTime(cookie.updated_at)}</p>
                  {cookie.error ? <p className="error-text">Erreur JSON: {cookie.error}</p> : null}
                  {cookie.auth_error ? (
                    <p className="error-text">Erreur session: {cookie.auth_error}</p>
                  ) : null}
                  <label className="upload-label">
                    Importer JSON
                    <input
                      type="file"
                      accept="application/json,.json"
                      onChange={(event) => {
                        void handleCookieUpload(provider, event);
                      }}
                      disabled={actionBusy}
                    />
                  </label>
                </div>
              );
            })}
          </div>
        </article>

        <article className="panel">
          <h2>Split Deezer</h2>
          <form className="form-grid" onSubmit={(event) => void handleSplitPreviewSubmit(event)}>
            <label>
              Playlist source
              <select
                value={splitForm.playlistId}
                onChange={(event) => {
                  setSplitForm((current) => ({
                    ...current,
                    playlistId: event.currentTarget.value,
                  }));
                  setSplitPending(null);
                }}
                disabled={actionBusy}
              >
                <option value="">Selectionner...</option>
                {deezerPlaylists.map((playlist) => (
                  <option key={playlist.id} value={playlist.id}>
                    {playlist.title} ({playlist.tracks})
                  </option>
                ))}
              </select>
            </label>

            <label>
              Prefix cible
              <input
                value={splitForm.prefix}
                onChange={(event) => {
                  setSplitForm((current) => ({
                    ...current,
                    prefix: event.currentTarget.value,
                  }));
                  setSplitPending(null);
                }}
                placeholder="Nom de base des playlists"
                disabled={actionBusy}
              />
            </label>

            <label>
              Mode
              <select
                value={splitForm.mode}
                onChange={(event) => {
                  setSplitForm((current) => ({
                    ...current,
                    mode: event.currentTarget.value as SplitMode,
                  }));
                  setSplitPending(null);
                }}
                disabled={actionBusy}
              >
                <option value="year">Par annee</option>
                <option value="decade">Par decennie</option>
              </select>
            </label>

            <button className="primary" type="submit" disabled={actionBusy || !splitForm.playlistId}>
              Lancer l'etat
            </button>
          </form>

          {splitPending ? (
            <div className="preview-block">
              <p>
                Groupes: <strong>{splitPending.preview.groups}</strong> - A creer:{" "}
                <strong>{splitPending.preview.new_playlists_needed}</strong> - Inconnues:{" "}
                <strong>{splitPending.preview.unknown_count}</strong>
              </p>
              <ul>
                {splitTargetsPreview.map((target) => (
                  <li key={target.title}>
                    {target.title} - {target.tracks} titres - {target.exists ? "existante" : "a creer"}
                  </li>
                ))}
              </ul>
              {splitTargetsRemaining > 0 ? <p>... {splitTargetsRemaining} autres cibles.</p> : null}
              <div className="actions-row">
                <button
                  className="danger"
                  type="button"
                  onClick={() => {
                    void handleSplitConfirm();
                  }}
                  disabled={actionBusy}
                >
                  Confirmer split
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setSplitPending(null);
                  }}
                  disabled={actionBusy}
                >
                  Annuler
                </button>
              </div>
            </div>
          ) : null}
        </article>

        <article className="panel">
          <h2>Deezer to Fuvi</h2>
          <form className="form-grid" onSubmit={(event) => void handleBuildPreviewSubmit(event)}>
            <label>
              Playlist Deezer source
              <select
                value={buildForm.deezerPlaylistId}
                onChange={(event) => {
                  setBuildForm((current) => ({
                    ...current,
                    deezerPlaylistId: event.currentTarget.value,
                  }));
                  setBuildPending(null);
                }}
                disabled={actionBusy}
              >
                <option value="">Selectionner...</option>
                {deezerPlaylists.map((playlist) => (
                  <option key={playlist.id} value={playlist.id}>
                    {playlist.title} ({playlist.tracks})
                  </option>
                ))}
              </select>
            </label>

            <div className="toggle-row">
              <button
                className={buildForm.targetMode === "existing" ? "active-toggle" : ""}
                type="button"
                onClick={() => {
                  setBuildForm((current) => ({ ...current, targetMode: "existing" }));
                  setBuildPending(null);
                }}
                disabled={actionBusy}
              >
                Playlist existante
              </button>
              <button
                className={buildForm.targetMode === "new" ? "active-toggle" : ""}
                type="button"
                onClick={() => {
                  setBuildForm((current) => ({ ...current, targetMode: "new" }));
                  setBuildPending(null);
                }}
                disabled={actionBusy}
              >
                Nouvelle playlist
              </button>
            </div>

            {buildForm.targetMode === "existing" ? (
              <label>
                Playlist Fuvi cible
                <select
                  value={buildForm.targetPlaylistId}
                  onChange={(event) => {
                    setBuildForm((current) => ({
                      ...current,
                      targetPlaylistId: event.currentTarget.value,
                    }));
                    setBuildPending(null);
                  }}
                  disabled={actionBusy}
                >
                  <option value="">Selectionner...</option>
                  {fuviPlaylists.map((playlist) => (
                    <option key={playlist.id} value={playlist.id}>
                      {playlist.title} ({playlist.tracks})
                    </option>
                  ))}
                </select>
              </label>
            ) : (
              <label>
                Nom de la nouvelle playlist
                <input
                  value={buildForm.newPlaylistName}
                  onChange={(event) => {
                    setBuildForm((current) => ({
                      ...current,
                      newPlaylistName: event.currentTarget.value,
                    }));
                    setBuildPending(null);
                  }}
                  placeholder="Ex: Mes Extended 2026"
                  disabled={actionBusy}
                />
              </label>
            )}

            <button className="primary" type="submit" disabled={actionBusy || !canRunBuild}>
              Lancer l'etat
            </button>
          </form>

          {buildPending ? (
            <div className="preview-block">
              <p>
                Source: <strong>{buildPending.preview.source_tracks}</strong> - Ajoutables:{" "}
                <strong>{buildPending.preview.addable}</strong> - Deja presentes:{" "}
                <strong>{buildPending.preview.already_present}</strong> - Introuvables:{" "}
                <strong>{buildPending.preview.not_found}</strong>
              </p>
              <div className="actions-row">
                <button
                  className="danger"
                  type="button"
                  onClick={() => {
                    void handleBuildConfirm();
                  }}
                  disabled={actionBusy}
                >
                  Confirmer transfert
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setBuildPending(null);
                  }}
                  disabled={actionBusy}
                >
                  Annuler
                </button>
              </div>
            </div>
          ) : null}
        </article>

        <article className="panel">
          <h2>Telechargement Fuvi</h2>
          <div className="downloads-dir">
            <p>
              Dossier actuel:{" "}
              <strong>{downloadsDirectory?.path ?? "chargement..."}</strong>
              {downloadsDirectory?.is_default ? " (par defaut)" : ""}
            </p>
            <div className="actions-row">
              <button
                type="button"
                onClick={() => {
                  void handleChooseDownloadsDirectory();
                }}
                disabled={actionBusy}
              >
                Choisir un dossier...
              </button>
              <button
                type="button"
                onClick={() => {
                  void handleResetDownloadsDirectory();
                }}
                disabled={actionBusy || downloadsDirectory?.is_default === true}
              >
                Revenir au dossier par defaut
              </button>
            </div>
          </div>

          <form className="form-grid" onSubmit={(event) => void handleDownloadPreviewSubmit(event)}>
            <label>
              Playlist Fuvi
              <select
                value={downloadForm.playlistId}
                onChange={(event) => {
                  setDownloadForm({
                    playlistId: event.currentTarget.value,
                  });
                  setDownloadPending(null);
                }}
                disabled={actionBusy}
              >
                <option value="">Selectionner...</option>
                {fuviPlaylists.map((playlist) => (
                  <option key={playlist.id} value={playlist.id}>
                    {playlist.title} ({playlist.tracks})
                  </option>
                ))}
              </select>
            </label>

            <button className="primary" type="submit" disabled={actionBusy || !downloadForm.playlistId}>
              Lancer l'etat
            </button>
          </form>

          {downloadPending ? (
            <div className="preview-block">
              <p>
                Total tracks: <strong>{downloadPending.preview.total_tracks}</strong> - Fichiers locaux:{" "}
                <strong>{downloadPending.preview.local_files}</strong> - Restants:{" "}
                <strong>{downloadPending.preview.pending_estimate}</strong>
              </p>
              <div className="actions-row">
                <button
                  className="danger"
                  type="button"
                  onClick={() => {
                    void handleDownloadConfirm();
                  }}
                  disabled={actionBusy}
                >
                  Confirmer telechargement
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setDownloadPending(null);
                  }}
                  disabled={actionBusy}
                >
                  Annuler
                </button>
              </div>
            </div>
          ) : null}
        </article>

        <article className="panel deezer-panel">
          <h2>Suppression Deezer</h2>
          <form className="form-grid" onSubmit={(event) => void handleDeezerDeletePreviewSubmit(event)}>
            <label>
              Recherche
              <input
                value={deezerManageQuery}
                onChange={(event) => {
                  setDeezerManageQuery(event.currentTarget.value);
                }}
                placeholder="Titre ou ID"
                disabled={actionBusy}
              />
            </label>

            <div className="actions-row">
              <button type="button" onClick={selectAllFilteredDeezer} disabled={actionBusy}>
                Tout selectionner
              </button>
              <button type="button" onClick={clearDeezerSelection} disabled={actionBusy}>
                Vider selection
              </button>
            </div>

            <p>
              {deezerFilteredPlaylists.length} playlists affichees - {deezerSelectedIds.length} selectionnees
            </p>

            <div className="scroll-list">
              {deezerFilteredPlaylists.map((playlist) => (
                <label key={playlist.id} className="list-row">
                  <input
                    type="checkbox"
                    checked={deezerSelectedSet.has(playlist.id)}
                    onChange={() => {
                      toggleDeezerSelection(playlist.id);
                    }}
                    disabled={actionBusy}
                  />
                  <span>{playlist.title}</span>
                  <small>
                    {playlist.tracks} - {playlist.id}
                  </small>
                </label>
              ))}
            </div>

            <button className="primary" type="submit" disabled={actionBusy || deezerSelectedIds.length === 0}>
              Lancer l'etat suppression
            </button>
          </form>

          {deezerDeletePending ? (
            <div className="preview-block">
              <p>
                Trouvees: <strong>{deezerDeletePending.preview.targets.length}</strong> - Introuvables:{" "}
                <strong>{deezerDeletePending.preview.missing_ids.length}</strong>
              </p>
              <div className="actions-row">
                <button
                  className="danger"
                  type="button"
                  onClick={() => {
                    void handleDeezerDeleteConfirm();
                  }}
                  disabled={actionBusy}
                >
                  Confirmer suppression
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setDeezerDeletePending(null);
                  }}
                  disabled={actionBusy}
                >
                  Annuler
                </button>
              </div>
            </div>
          ) : null}
        </article>

        <article className="panel jobs-panel">
          <h2>Jobs</h2>
          <div className="actions-row">
            <button
              type="button"
              onClick={() => {
                void refreshJobs();
              }}
              disabled={refreshingData}
            >
              Rafraichir jobs
            </button>
            <span>
              {runningAction ? `Action en cours: ${runningAction}` : "Aucune action en cours"}
            </span>
          </div>

          {jobs.length === 0 ? <p>Aucun job pour le moment.</p> : null}

          <div className="jobs-list">
            {jobs.slice(0, 6).map((job) => (
              <article className="job-card" key={job.id}>
                <header>
                  <strong>{job.action}</strong>
                  <span className={`badge status-${job.status}`}>{job.status}</span>
                </header>
                <p>
                  ID: {job.id} - Cree:{" "}
                  {job.created_at ? new Date(job.created_at * 1000).toLocaleString("fr-FR") : "-"}
                </p>
                <pre>{buildJobLines(job).join("\n")}</pre>
              </article>
            ))}
          </div>
        </article>
      </section>
    </main>
  );
}

export default App;
