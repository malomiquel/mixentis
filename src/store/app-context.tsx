import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
} from "react";
import type { ReactNode } from "react";
import {
  deleteDeezerArl,
  disconnectProvider,
  getCookiesStatus,
  getDeezerArlStatus,
  getDeezerPlaylists,
  getDownloadsDirectory,
  getFuviPlaylists,
  getJobsDetailed,
  getSoundcloudPlaylists,
  getSoundcloudStatus,
  pickDownloadsDirectory,
  saveDeezerArl,
  setDownloadsDirectory,
  startJob,
  uploadCookiesJson,
  waitForTerminalJob,
  type CookieProvider,
  type CookiesStatus,
  type DeezerArlStatus,
  type DownloadsDirectory,
  type Job,
  type Notice,
  type Playlist,
  type SoundcloudStatus,
} from "@/services/music-manager";
import { emptyCookiesStatus, toErrorMessage } from "@/utils/helpers";

type RunJobConfig = {
  action:
    | "deezer_split"
    | "deezer_delete"
    | "deezer_download"
    | "fuvi_build"
    | "fuvi_download"
    | "soundcloud_download";
  payload: Record<string, unknown>;
  actionLabel: string;
};

type AppContextValue = {
  deezerPlaylists: Playlist[];
  fuviPlaylists: Playlist[];
  soundcloudPlaylists: Playlist[];
  soundcloudStatus: SoundcloudStatus | null;
  deezerArlStatus: DeezerArlStatus | null;
  cookies: CookiesStatus;
  downloadsDirectory: DownloadsDirectory | null;
  jobs: Job[];
  sortedJobs: Job[];
  activeJobs: number;
  failedJobs: number;
  validCookies: number;
  statusLine: string;
  loadingData: boolean;
  refreshingData: boolean;
  runningAction: string | null;
  uploadingCookies: CookieProvider | null;
  savingArl: boolean;
  actionBusy: boolean;
  notice: Notice | null;
  setNotice: (notice: Notice | null) => void;
  refreshAllData: () => Promise<void>;
  refreshJobs: () => Promise<void>;
  runJob: (config: RunJobConfig) => Promise<Job>;
  handleCookieUpload: (
    provider: CookieProvider,
    event: React.ChangeEvent<HTMLInputElement>,
  ) => Promise<void>;
  handleChooseDownloadsDirectory: () => Promise<void>;
  handleResetDownloadsDirectory: () => Promise<void>;
  verifyProviderConnection: (provider: CookieProvider) => Promise<void>;
  disconnectProviderConnection: (provider: CookieProvider) => Promise<void>;
  handleSoundcloudDisconnect: () => Promise<void>;
  refreshSoundcloud: () => Promise<void>;
  handleSaveDeezerArl: (arl: string) => Promise<void>;
  handleDeleteDeezerArl: () => Promise<void>;
};

const AppContext = createContext<AppContextValue | null>(null);

export function useAppContext(): AppContextValue {
  const context = useContext(AppContext);
  if (!context) {
    throw new Error("useAppContext must be used within AppProvider");
  }
  return context;
}

export function AppProvider({ children }: { children: ReactNode }) {
  const [deezerPlaylists, setDeezerPlaylists] = useState<Playlist[]>([]);
  const [fuviPlaylists, setFuviPlaylists] = useState<Playlist[]>([]);
  const [soundcloudPlaylists, setSoundcloudPlaylists] = useState<Playlist[]>([]);
  const [soundcloudStatus, setSoundcloudStatus] = useState<SoundcloudStatus | null>(null);
  const [deezerArlStatus, setDeezerArlStatus] = useState<DeezerArlStatus | null>(null);
  const [cookies, setCookies] = useState<CookiesStatus>(emptyCookiesStatus);
  const [downloadsDirectory, setDownloadsDirectoryState] =
    useState<DownloadsDirectory | null>(null);
  const [jobs, setJobs] = useState<Job[]>([]);
  const [notice, setNotice] = useState<Notice | null>(null);
  const [loadingData, setLoadingData] = useState(true);
  const [refreshingData, setRefreshingData] = useState(false);
  const [runningAction, setRunningAction] = useState<string | null>(null);
  const [uploadingCookies, setUploadingCookies] =
    useState<CookieProvider | null>(null);
  const [savingArl, setSavingArl] = useState(false);

  const actionBusy = runningAction !== null || uploadingCookies !== null || savingArl;

  const validCookies = useMemo(
    () =>
      [cookies.fuvi.ready, cookies.soundcloud.ready].filter(Boolean).length,
    [cookies.fuvi.ready, cookies.soundcloud.ready],
  );

  const refreshSoundcloud = useCallback(async () => {
    try {
      const status = await getSoundcloudStatus();
      setSoundcloudStatus(status);
      if (!status.connected) {
        setSoundcloudPlaylists([]);
        return;
      }

      try {
        const playlists = await getSoundcloudPlaylists();
        setSoundcloudPlaylists(playlists);
      } catch {
        // Keep connected=true when auth is valid even if playlist fetch fails transiently.
        setSoundcloudPlaylists([]);
      }
    } catch (error) {
      setSoundcloudStatus({ connected: false, display_name: null });
      setSoundcloudPlaylists([]);
      throw error;
    }
  }, []);

  const sortedJobs = useMemo(
    () => [...jobs].sort((a, b) => (b.created_at ?? 0) - (a.created_at ?? 0)),
    [jobs],
  );

  const activeJobs = useMemo(
    () =>
      jobs.filter(
        (job) => job.status === "queued" || job.status === "running",
      ).length,
    [jobs],
  );

  const failedJobs = useMemo(
    () => jobs.filter((job) => job.status === "error").length,
    [jobs],
  );

  const statusLine = useMemo(() => {
    if (loadingData) {
      return "Chargement des donnees...";
    }
    const soundcloudPart = soundcloudStatus?.connected
      ? `, ${soundcloudPlaylists.length} playlists SoundCloud`
      : "";
    return `Pret: ${deezerPlaylists.length} playlists Deezer, ${fuviPlaylists.length} playlists Fuvi${soundcloudPart}, ${validCookies}/2 cookies valides`;
  }, [deezerPlaylists.length, fuviPlaylists.length, soundcloudPlaylists.length, soundcloudStatus, loadingData, validCookies]);

  const refreshJobs = useCallback(async () => {
    const detailedJobs = await getJobsDetailed(24);
    setJobs(detailedJobs);
  }, []);

  const refreshAllData = useCallback(async () => {
    setRefreshingData(true);
    const errors: string[] = [];

    const [
      deezerResult,
      fuviResult,
      cookiesResult,
      dirResult,
      jobsResult,
      soundcloudResult,
      arlResult,
    ] = await Promise.allSettled([
      getDeezerPlaylists(),
      getFuviPlaylists(),
      getCookiesStatus(),
      getDownloadsDirectory(),
      getJobsDetailed(24),
      refreshSoundcloud(),
      getDeezerArlStatus(),
    ]);

    if (deezerResult.status === "fulfilled") {
      setDeezerPlaylists(deezerResult.value);
    } else {
      setDeezerPlaylists([]);
      errors.push(`Deezer: ${toErrorMessage(deezerResult.reason)}`);
    }

    if (fuviResult.status === "fulfilled") {
      setFuviPlaylists(fuviResult.value);
    } else {
      setFuviPlaylists([]);
      errors.push(`Fuvi: ${toErrorMessage(fuviResult.reason)}`);
    }

    if (cookiesResult.status === "fulfilled") {
      setCookies(cookiesResult.value);
    } else {
      errors.push(`Cookies: ${toErrorMessage(cookiesResult.reason)}`);
    }

    if (dirResult.status === "fulfilled") {
      setDownloadsDirectoryState(dirResult.value);
    } else {
      setDownloadsDirectoryState(null);
      errors.push(`Dossier: ${toErrorMessage(dirResult.reason)}`);
    }

    if (jobsResult.status === "fulfilled") {
      setJobs(jobsResult.value);
    } else {
      errors.push(`Jobs: ${toErrorMessage(jobsResult.reason)}`);
    }

    if (soundcloudResult.status === "rejected") {
      errors.push(`SoundCloud: ${toErrorMessage(soundcloudResult.reason)}`);
    }

    if (arlResult.status === "fulfilled") {
      setDeezerArlStatus(arlResult.value);
    }

    if (errors.length > 0 && loadingData) {
      setNotice({ kind: "error", text: errors[0] });
    }

    setLoadingData(false);
    setRefreshingData(false);
  }, [loadingData, refreshSoundcloud]);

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

  const runJob = useCallback(
    async (config: RunJobConfig): Promise<Job> => {
      setRunningAction(config.actionLabel);
      try {
        const jobId = await startJob(config.action, config.payload);
        setNotice({
          kind: "info",
          text: `Job lance: ${config.actionLabel} (${jobId})`,
        });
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
    [refreshAllData, refreshJobs],
  );

  const handleCookieUpload = useCallback(
    async (
      provider: CookieProvider,
      event: React.ChangeEvent<HTMLInputElement>,
    ) => {
      const file = event.target.files?.[0];
      event.target.value = "";
      if (!file) {
        return;
      }
      if (!file.name.toLowerCase().endsWith(".json")) {
        setNotice({
          kind: "error",
          text: "Choisis un fichier .json pour les cookies.",
        });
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
    },
    [refreshAllData],
  );

  const handleChooseDownloadsDirectory = useCallback(async () => {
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
  }, [actionBusy]);

  const handleResetDownloadsDirectory = useCallback(async () => {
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
  }, [actionBusy]);

  const verifyProviderConnection = useCallback(
    async (provider: CookieProvider) => {
      if (actionBusy) {
        return;
      }

      setRunningAction(`verification_${provider}`);
      try {
        const nextCookies = await getCookiesStatus();
        setCookies(nextCookies);

        if (provider === "soundcloud") {
          try {
            await refreshSoundcloud();
          } catch {
            // cookie status already carries auth_error details
          }
        }

        const cookie = nextCookies[provider];
        const providerLabel =
          provider === "soundcloud"
            ? "SoundCloud"
            : "Fuvi";

        if (cookie.ready) {
          setNotice({
            kind: "info",
            text: `Connexion ${providerLabel} valide.`,
          });
        } else {
          const reason = cookie.auth_error || cookie.error || "session non valide";
          setNotice({
            kind: "error",
            text: `Connexion ${providerLabel} invalide: ${reason}`,
          });
        }
      } catch (error) {
        setNotice({ kind: "error", text: toErrorMessage(error) });
      } finally {
        setRunningAction(null);
      }
    },
    [actionBusy, refreshSoundcloud],
  );

  const disconnectProviderConnection = useCallback(
    async (provider: CookieProvider) => {
      if (actionBusy) {
        return;
      }

      setRunningAction(`disconnect_${provider}`);
      try {
        await disconnectProvider(provider);
        const nextCookies = await getCookiesStatus();
        setCookies(nextCookies);

        if (provider === "fuvi") {
          setFuviPlaylists([]);
        }
        if (provider === "soundcloud") {
          setSoundcloudStatus({ connected: false, display_name: null });
          setSoundcloudPlaylists([]);
        }

        const providerLabel =
          provider === "soundcloud"
            ? "SoundCloud"
            : "Fuvi";
        setNotice({
          kind: "info",
          text: `Connexion ${providerLabel} supprimee.`,
        });
      } catch (error) {
        setNotice({ kind: "error", text: toErrorMessage(error) });
      } finally {
        setRunningAction(null);
      }
    },
    [actionBusy],
  );

  const handleSoundcloudDisconnect = useCallback(async () => {
    await disconnectProviderConnection("soundcloud");
  }, [disconnectProviderConnection]);

  const handleSaveDeezerArl = useCallback(async (arl: string) => {
    setSavingArl(true);
    try {
      const result = await saveDeezerArl(arl);
      setDeezerArlStatus(result);
      if (result.valid) {
        setNotice({
          kind: "info",
          text: `ARL Deezer valide – ${result.user_name ?? ""}${result.is_free_account ? " (Free)" : " (Premium)"}`,
        });
        await refreshAllData();
      } else {
        setNotice({
          kind: "error",
          text: `ARL invalide: ${result.error ?? "erreur inconnue"}`,
        });
      }
    } catch (error) {
      setNotice({ kind: "error", text: toErrorMessage(error) });
    } finally {
      setSavingArl(false);
    }
  }, [refreshAllData]);

  const handleDeleteDeezerArl = useCallback(async () => {
    setSavingArl(true);
    try {
      await deleteDeezerArl();
      setDeezerArlStatus({ exists: false, valid: false, user_name: null, is_free_account: null, error: null });
      setDeezerPlaylists([]);
      setNotice({ kind: "info", text: "ARL Deezer supprime." });
    } catch (error) {
      setNotice({ kind: "error", text: toErrorMessage(error) });
    } finally {
      setSavingArl(false);
    }
  }, []);

  const value: AppContextValue = {
    deezerPlaylists,
    fuviPlaylists,
    soundcloudPlaylists,
    soundcloudStatus,
    deezerArlStatus,
    cookies,
    downloadsDirectory,
    jobs,
    sortedJobs,
    activeJobs,
    failedJobs,
    validCookies,
    statusLine,
    loadingData,
    refreshingData,
    runningAction,
    uploadingCookies,
    savingArl,
    actionBusy,
    notice,
    setNotice,
    refreshAllData,
    refreshJobs,
    runJob,
    handleCookieUpload,
    handleChooseDownloadsDirectory,
    handleResetDownloadsDirectory,
    verifyProviderConnection,
    disconnectProviderConnection,
    handleSoundcloudDisconnect,
    refreshSoundcloud,
    handleSaveDeezerArl,
    handleDeleteDeezerArl,
  };

  return <AppContext.Provider value={value}>{children}</AppContext.Provider>;
}
