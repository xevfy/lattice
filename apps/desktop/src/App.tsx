import SearchOffIcon from "@mui/icons-material/SearchOff";
import {
  Alert,
  Box,
  Skeleton,
  Snackbar,
  Stack,
  Typography,
} from "@mui/material";
import { CssBaseline, ThemeProvider } from "@mui/material";
import { useCallback, useEffect, useMemo, useState } from "react";

import { ProjectCard } from "./components/ProjectCard";
import { ProjectDialog } from "./components/ProjectDialog";
import { SettingsDialog } from "./components/SettingsDialog";
import { Sidebar } from "./components/Sidebar";
import { TopBar } from "./components/TopBar";
import {
  cancelInstall,
  installProject,
  launchProject,
  loadAppInfo,
  loadCatalog,
  onInstallProgress,
  revealAppsDir,
  rollbackProject,
  saveRegistry,
  uninstallProject,
} from "./lib/api";
import { compareVersions } from "./lib/format";
import { buildTheme, type ColorMode } from "./theme";
import type {
  AppInfo,
  ChannelName,
  Filter,
  IndexProject,
  InstallProgress,
  InstalledInfo,
  Toast,
} from "./types";

const MODE_KEY = "lattice.theme";
const CHANNEL_KEY = "lattice.channel";

function readMode(): ColorMode {
  const stored = localStorage.getItem(MODE_KEY);
  if (stored === "light" || stored === "dark") return stored;
  return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

function readChannel(): ChannelName {
  const stored = localStorage.getItem(CHANNEL_KEY);
  return stored === "beta" || stored === "nightly" ? stored : "stable";
}

export default function App() {
  const [mode, setMode] = useState<ColorMode>(readMode);
  const theme = useMemo(() => buildTheme(mode), [mode]);

  const [projects, setProjects] = useState<IndexProject[]>([]);
  const [installed, setInstalled] = useState<Record<string, InstalledInfo>>({});
  const [generatedAtMs, setGeneratedAtMs] = useState<number | null>(null);
  const [missing, setMissing] = useState(false);
  const [location, setLocation] = useState("");
  const [verified, setVerified] = useState(false);
  const [warning, setWarning] = useState<string | null>(null);

  const [loading, setLoading] = useState(true);
  const [refreshing, setRefreshing] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);

  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<Filter>("all");
  const [tag, setTag] = useState<string | null>(null);

  const [selected, setSelected] = useState<IndexProject | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [uninstallingId, setUninstallingId] = useState<string | null>(null);
  const [progress, setProgress] = useState<Record<string, InstallProgress>>({});
  const [toast, setToast] = useState<Toast | null>(null);

  const [channel, setChannel] = useState<ChannelName>(readChannel);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [appInfo, setAppInfo] = useState<AppInfo | null>(null);
  const [queue, setQueue] = useState<string[]>([]);

  useEffect(() => {
    let unsubscribe: (() => void) | undefined;
    let cancelled = false;

    void onInstallProgress((update) => {
      setProgress((current) => ({ ...current, [update.projectId]: update }));
    })
      .then((stop) => {
        if (cancelled) stop();
        else unsubscribe = stop;
      })
      .catch((error: unknown) => {
        setToast({
          message: `Прогресс установки недоступен: ${
            error instanceof Error ? error.message : String(error)
          }`,
          severity: "error",
        });
      });

    return () => {
      cancelled = true;
      unsubscribe?.();
    };
  }, []);

  const clearProgress = useCallback((id: string) => {
    setProgress((current) => {
      if (!(id in current)) return current;
      const next = { ...current };
      delete next[id];
      return next;
    });
  }, []);

  const refresh = useCallback(async (initial = false) => {
    if (initial) {
      setLoading(true);
    } else {
      setRefreshing(true);
    }

    try {
      const result = await loadCatalog();
      setProjects(result.projects);
      setInstalled(result.installed);
      setGeneratedAtMs(result.generatedAtMs);
      setMissing(result.source === "unconfigured");
      setLocation(result.location);
      setVerified(result.verified);
      setWarning(result.warning);
      setLoadError(null);
    } catch (error) {
      setLoadError(error instanceof Error ? error.message : String(error));
    } finally {
      setLoading(false);
      setRefreshing(false);
    }
  }, []);

  useEffect(() => {
    void refresh(true);
  }, [refresh]);

  useEffect(() => {
    localStorage.setItem(MODE_KEY, mode);
  }, [mode]);

  useEffect(() => {
    localStorage.setItem(CHANNEL_KEY, channel);
  }, [channel]);

  useEffect(() => {
    void loadAppInfo()
      .then(setAppInfo)
      .catch(() => setAppInfo(null));
  }, []);

  const handleRevealApps = useCallback(async () => {
    try {
      await revealAppsDir();
    } catch (error) {
      setToast({
        message: `Не удалось открыть папку: ${
          error instanceof Error ? error.message : String(error)
        }`,
        severity: "error",
      });
    }
  }, []);

  const handleSaveRegistry = useCallback(
    async (spec: string | null) => {
      await saveRegistry(spec);
      await refresh(false);
      setToast({
        message: spec ? "Источник реестра сохранён" : "Источник сброшен",
        severity: "success",
      });
    },
    [refresh],
  );

  const hasUpdate = useCallback(
    (project: IndexProject) => {
      const local = installed[project.id];
      return local ? compareVersions(project.latest, local.version) > 0 : false;
    },
    [installed],
  );

  const counts = useMemo<Record<Filter, number>>(() => {
    const installedCount = projects.filter((project) => installed[project.id]).length;
    const updates = projects.filter(hasUpdate).length;
    return { all: projects.length, installed: installedCount, updates };
  }, [projects, installed, hasUpdate]);

  const tags = useMemo(() => {
    const frequency = new Map<string, number>();
    for (const project of projects) {
      for (const name of project.tags ?? []) {
        frequency.set(name, (frequency.get(name) ?? 0) + 1);
      }
    }
    return [...frequency.entries()]
      .sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]))
      .slice(0, 12)
      .map(([name]) => name);
  }, [projects]);

  const visible = useMemo(() => {
    const needle = query.trim().toLowerCase();

    return projects
      .filter((project) => {
        if (filter === "installed" && !installed[project.id]) return false;
        if (filter === "updates" && !hasUpdate(project)) return false;
        if (tag && !(project.tags ?? []).includes(tag)) return false;
        if (!needle) return true;

        const haystack = [project.name, project.summary ?? "", ...(project.tags ?? [])]
          .join(" ")
          .toLowerCase();
        return haystack.includes(needle);
      })
      .sort((a, b) => a.name.localeCompare(b.name));
  }, [projects, installed, filter, tag, query, hasUpdate]);

  const handleOpen = useCallback(async (project: IndexProject) => {
    try {
      await launchProject(project.id);
      setToast({ message: `${project.name} запущен`, severity: "success" });
      setSelected(null);
    } catch (error) {
      setToast({
        message: `Не удалось запустить ${project.name}: ${
          error instanceof Error ? error.message : String(error)
        }`,
        severity: "error",
      });
    }
  }, []);

  const handleInstall = useCallback(
    async (project: IndexProject) => {
      // Пока идёт установка, остальные запросы встают в очередь: две загрузки одновременно
      // перетирали бы staging друг друга.
      if (busyId && busyId !== project.id) {
        setQueue((current) =>
          current.includes(project.id) ? current : [...current, project.id],
        );
        setToast({ message: `${project.name} добавлен в очередь`, severity: "info" });
        return;
      }

      const local = installed[project.id];
      if (local && !hasUpdate(project)) {
        await handleOpen(project);
        return;
      }

      setBusyId(project.id);
      clearProgress(project.id);
      try {
        const result = await installProject(project, channel);
        setInstalled((current) => ({
          ...current,
          [project.id]: {
            version: result.version,
            installedAt: Date.now(),
            updateAvailable: false,
            external: current[project.id]?.external,
          },
        }));
        setToast({ message: `${project.name} ${result.version} установлен`, severity: "success" });
        setSelected(null);
        void refresh(false);
      } catch (error) {
        const message = error instanceof Error ? error.message : String(error);
        const cancelled = message.toLowerCase().includes("cancelled");

        setToast({
          message: cancelled
            ? `Установка ${project.name} отменена`
            : `Не удалось установить ${project.name}: ${message}`,
          severity: cancelled ? "info" : "error",
        });
      } finally {
        setBusyId(null);
        clearProgress(project.id);
      }
    },
    [busyId, installed, hasUpdate, handleOpen, clearProgress, channel, refresh],
  );

  const handleCancel = useCallback(async (project: IndexProject) => {
    try {
      const requested = await cancelInstall(project.id);
      setToast({
        message: requested
          ? `Останавливаю установку ${project.name}…`
          : `${project.name} уже установлен`,
        severity: "info",
      });
    } catch (error) {
      setToast({
        message: `Не удалось отменить установку: ${
          error instanceof Error ? error.message : String(error)
        }`,
        severity: "error",
      });
    }
  }, []);

  // Последовательная очередь: одна установка за раз, дальше — по порядку.
  useEffect(() => {
    if (busyId || queue.length === 0) return;

    const [next, ...rest] = queue;
    setQueue(rest);

    const project = projects.find((candidate) => candidate.id === next);
    if (project) void handleInstall(project);
  }, [busyId, queue, projects, handleInstall]);

  // Обновить всё сразу: ставим в ту же очередь, что и ручные установки — по одной за раз.
  const handleUpdateAll = useCallback(() => {
    const ids = projects
      .filter((project) => hasUpdate(project) && !installed[project.id]?.external)
      .map((project) => project.id);

    if (ids.length === 0) return;

    setQueue((current) => [...current, ...ids.filter((id) => !current.includes(id))]);
    setToast({ message: `Обновление в очереди: ${ids.length}`, severity: "info" });
  }, [projects, installed, hasUpdate]);

  const handleUninstall = useCallback(
    async (project: IndexProject) => {
      setUninstallingId(project.id);
      try {
        await uninstallProject(project.id);
        setToast({ message: `${project.name} удалён`, severity: "success" });
        setSelected(null);
        await refresh(false);
      } catch (error) {
        setToast({
          message: `Не удалось удалить ${project.name}: ${
            error instanceof Error ? error.message : String(error)
          }`,
          severity: "error",
        });
      } finally {
        setUninstallingId(null);
      }
    },
    [refresh],
  );

  const handleRollback = useCallback(
    async (project: IndexProject) => {
      setBusyId(project.id);
      try {
        const version = await rollbackProject(project.id);
        setToast({ message: `${project.name}: откат до ${version}`, severity: "success" });
        await refresh(false);
      } catch (error) {
        setToast({
          message: `Не удалось откатить ${project.name}: ${
            error instanceof Error ? error.message : String(error)
          }`,
          severity: "error",
        });
      } finally {
        setBusyId(null);
      }
    },
    [refresh],
  );

  return (
    <ThemeProvider theme={theme}>
      <CssBaseline />
      <Box sx={{ display: "flex", flexDirection: "column", height: "100%" }}>
        <TopBar
          query={query}
          onQueryChange={setQuery}
          mode={mode}
          onToggleMode={() => setMode(mode === "dark" ? "light" : "dark")}
          onRefresh={() => void refresh(false)}
          refreshing={refreshing}
          updateCount={counts.updates}
          onUpdateAll={handleUpdateAll}
          onSettings={() => setSettingsOpen(true)}
        />

        <Box sx={{ display: "flex", flex: 1, minHeight: 0 }}>
          <Sidebar
            filter={filter}
            onFilterChange={setFilter}
            counts={counts}
            tags={tags}
            activeTag={tag}
            onTagChange={setTag}
            generatedAtMs={generatedAtMs}
            missing={missing}
            location={location}
            verified={verified}
          />

          <Box component="main" sx={{ flex: 1, overflowY: "auto", px: 3, py: 2.5 }}>
            <Stack direction="row" spacing={1.5} sx={{ alignItems: "baseline", mb: 2 }}>
              <Typography variant="h5">Каталог</Typography>
              <Typography variant="body2" color="text.secondary">
                {visible.length} из {projects.length}
              </Typography>
            </Stack>

            {missing ? (
              <Alert severity="info" sx={{ mb: 2, borderRadius: 3 }}>
                {warning ??
                  "Реестр не настроен. Задайте LATTICE_REGISTRY — путь к папке реестра или HTTPS URL."}
              </Alert>
            ) : warning ? (
              <Alert severity="warning" sx={{ mb: 2, borderRadius: 3 }}>
                {warning}
              </Alert>
            ) : null}

            {loadError ? (
              <Alert severity="error" sx={{ mb: 2, borderRadius: 3 }}>
                Реестр не загружен: {loadError}
              </Alert>
            ) : null}

            {loading ? (
              <Box
                sx={{
                  display: "grid",
                  gridTemplateColumns: "repeat(auto-fill, minmax(320px, 1fr))",
                  gap: 2,
                }}
              >
                {[0, 1, 2, 3, 4, 5].map((key) => (
                  <Skeleton key={key} variant="rounded" height={188} />
                ))}
              </Box>
            ) : projects.length === 0 ? (
              <Box
                sx={{
                  display: "flex",
                  flexDirection: "column",
                  alignItems: "center",
                  gap: 1.5,
                  py: 10,
                  color: "text.secondary",
                }}
              >
                <SearchOffIcon sx={{ fontSize: 48 }} />
                <Typography variant="subtitle1" color="text.primary">
                  Каталог пуст
                </Typography>
                <Typography variant="body2">
                  Добавьте манифест в реестр и пересоберите index.json.
                </Typography>
              </Box>
            ) : visible.length === 0 ? (
              <Box
                sx={{
                  display: "flex",
                  flexDirection: "column",
                  alignItems: "center",
                  gap: 1.5,
                  py: 10,
                  color: "text.secondary",
                }}
              >
                <SearchOffIcon sx={{ fontSize: 48 }} />
                <Typography variant="subtitle1" color="text.primary">
                  Ничего не найдено
                </Typography>
                <Typography variant="body2">Измените запрос или сбросьте фильтры.</Typography>
              </Box>
            ) : (
              <Box
                sx={{
                  display: "grid",
                  gridTemplateColumns: "repeat(auto-fill, minmax(320px, 1fr))",
                  gap: 2,
                }}
              >
                {visible.map((project) => (
                  <ProjectCard
                    key={project.id}
                    project={project}
                    installed={installed[project.id]}
                    progress={progress[project.id]}
                    busy={busyId === project.id || uninstallingId === project.id}
                    uninstalling={uninstallingId === project.id}
                    updateAvailable={hasUpdate(project)}
                    onInstall={() => void handleInstall(project)}
                    onCancel={() => void handleCancel(project)}
                    onDetails={() => setSelected(project)}
                  />
                ))}
              </Box>
            )}
          </Box>
        </Box>
      </Box>

      <ProjectDialog
        project={selected}
        installed={selected ? installed[selected.id] : undefined}
        progress={selected ? progress[selected.id] : undefined}
        busy={selected ? busyId === selected.id : false}
        updateAvailable={selected ? hasUpdate(selected) : false}
        uninstalling={selected ? uninstallingId === selected.id : false}
        onClose={() => setSelected(null)}
        onInstall={() => {
          if (selected) void handleInstall(selected);
        }}
        onCancel={() => {
          if (selected) void handleCancel(selected);
        }}
        onRollback={() => {
          if (selected) void handleRollback(selected);
        }}
        onUninstall={() => {
          if (selected) void handleUninstall(selected);
        }}
      />

      <SettingsDialog
        open={settingsOpen}
        onClose={() => setSettingsOpen(false)}
        channel={channel}
        onChannelChange={setChannel}
        appInfo={appInfo}
        location={location}
        verified={verified}
        missing={missing}
        onRevealApps={() => void handleRevealApps()}
        onSaveRegistry={handleSaveRegistry}
      />

      <Snackbar
        open={toast !== null}
        autoHideDuration={4000}
        onClose={() => setToast(null)}
        anchorOrigin={{ vertical: "bottom", horizontal: "center" }}
      >
        <Alert
          severity={toast?.severity ?? "info"}
          variant="filled"
          onClose={() => setToast(null)}
          sx={{ borderRadius: 3 }}
        >
          {toast?.message}
        </Alert>
      </Snackbar>
    </ThemeProvider>
  );
}
