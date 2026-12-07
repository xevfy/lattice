import DownloadIcon from "@mui/icons-material/Download";
import OpenInNewIcon from "@mui/icons-material/OpenInNew";
import UpdateIcon from "@mui/icons-material/Update";
import {
  Box,
  Button,
  Chip,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Divider,
  LinearProgress,
  Stack,
  Typography,
} from "@mui/material";
import { useEffect, useState } from "react";

import { formatDate, osLabel, stageLabel, stagePercent } from "../lib/format";
import type { IndexProject, InstallProgress, InstalledInfo } from "../types";

interface ProjectDialogProps {
  project: IndexProject | null;
  installed?: InstalledInfo;
  progress?: InstallProgress;
  busy: boolean;
  /** В каталоге есть версия новее установленной. */
  updateAvailable: boolean;
  /** Идёт удаление установки: отдельное состояние, чтобы не показывать «Установка…». */
  uninstalling?: boolean;
  onClose: () => void;
  onInstall: () => void;
  onCancel: () => void;
  onRollback: () => void;
  onUninstall: () => void;
}

export function ProjectDialog({
  project,
  installed,
  progress,
  busy,
  updateAvailable,
  uninstalling = false,
  onClose,
  onInstall,
  onCancel,
  onRollback,
  onUninstall,
}: ProjectDialogProps) {
  const open = project !== null;
  const percent = progress ? stagePercent(progress) : null;
  const [confirmingUninstall, setConfirmingUninstall] = useState(false);

  useEffect(() => {
    setConfirmingUninstall(false);
  }, [project?.id]);

  return (
    <Dialog open={open} onClose={onClose} fullWidth maxWidth="sm">
      {project ? (
        <>
          <DialogTitle sx={{ pb: 1 }}>{project.name}</DialogTitle>
          <DialogContent dividers>
            <Typography variant="body2" color="text.secondary">
              {project.summary ?? "Без описания"}
            </Typography>

            <Stack direction="row" spacing={1} sx={{ mt: 2, flexWrap: "wrap", gap: 1 }}>
              <Chip label={`версия ${project.latest}`} color="primary" size="small" />
              {installed ? (
                <Chip
                  label={`установлено: ${installed.version}`}
                  size="small"
                  variant="outlined"
                />
              ) : null}
              {installed?.previous && !installed.external ? (
                <Chip
                  label={`откат: ${installed.previous}`}
                  size="small"
                  variant="outlined"
                  color="warning"
                />
              ) : null}
              {installed?.external ? (
                <Chip label="внешняя установка" size="small" variant="outlined" color="warning" />
              ) : null}
              {(project.tags ?? []).map((tag) => (
                <Chip key={tag} label={tag} size="small" variant="outlined" />
              ))}
            </Stack>

            <Divider sx={{ my: 2 }} />

            <Typography variant="subtitle2" gutterBottom>
              Платформы
            </Typography>
            <Stack direction="row" spacing={1} sx={{ flexWrap: "wrap", gap: 1 }}>
              {(project.targets ?? []).map((target) => (
                <Chip
                  key={`${target.os}-${target.arch}`}
                  label={`${osLabel(target.os)} · ${target.arch}`}
                  size="small"
                />
              ))}
              {(project.targets ?? []).length === 0 ? (
                <Typography variant="body2" color="text.secondary">
                  Артефактов пока нет
                </Typography>
              ) : null}
            </Stack>

            <Divider sx={{ my: 2 }} />

            <Box sx={{ display: "grid", gridTemplateColumns: "auto 1fr", gap: 1 }}>
              <Typography variant="caption" color="text.secondary">
                Манифест
              </Typography>
              <Typography variant="caption" sx={{ fontFamily: "monospace" }} noWrap>
                {project.manifestPath}
              </Typography>
              {installed ? (
                <>
                  <Typography variant="caption" color="text.secondary">
                    Установлено
                  </Typography>
                  <Typography variant="caption">{formatDate(installed.installedAt)}</Typography>
                </>
              ) : null}
            </Box>
          </DialogContent>

          <DialogActions sx={{ px: 3, py: 2 }}>
            <Button onClick={onClose}>Закрыть</Button>
            {installed && !installed.external ? (
              confirmingUninstall ? (
                <>
                  <Typography variant="caption" color="text.secondary" sx={{ mr: 1 }}>
                    Удалить файлы?
                  </Typography>
                  <Button color="error" disabled={busy || uninstalling} onClick={onUninstall}>
                    {uninstalling ? "Удаляю…" : "Удалить"}
                  </Button>
                  <Button disabled={uninstalling} onClick={() => setConfirmingUninstall(false)}>
                    Оставить
                  </Button>
                </>
              ) : (
                <Button
                  color="error"
                  disabled={busy || uninstalling}
                  onClick={() => setConfirmingUninstall(true)}
                >
                  Удалить
                </Button>
              )
            ) : null}
            {installed?.previous && !installed.external ? (
              <Button disabled={busy || uninstalling} onClick={onRollback}>
                Откатить до {installed.previous}
              </Button>
            ) : null}
            {busy ? (
              <Button color="inherit" onClick={onCancel}>
                Отмена
              </Button>
            ) : null}
            <Button
              variant="contained"
              disabled={
                busy ||
                uninstalling ||
                Boolean(installed?.external && !installed.previous && !updateAvailable)
              }
              startIcon={
                uninstalling || busy ? (
                  <CircularProgress size={16} color="inherit" />
                ) : updateAvailable ? (
                  <UpdateIcon />
                ) : installed ? (
                  <OpenInNewIcon />
                ) : (
                  <DownloadIcon />
                )
              }
              onClick={onInstall}
            >
              {uninstalling
                ? "Удаляю…"
                : busy
                  ? "Установка…"
                  : updateAvailable
                    ? "Обновить"
                    : installed
                      ? "Открыть"
                      : "Установить"}
            </Button>
          </DialogActions>

          {busy && !uninstalling ? (
            <Box sx={{ px: 3, pb: 2, pt: 0 }}>
              <LinearProgress
                variant={percent === null ? "indeterminate" : "determinate"}
                value={percent ?? undefined}
                sx={{ height: 6, borderRadius: 3 }}
              />
              <Typography variant="caption" color="text.secondary" sx={{ display: "block", mt: 0.75 }}>
                {progress ? stageLabel(progress.stage) : "Скачивание…"}
                {percent !== null ? ` ${percent}%` : ""}
              </Typography>
            </Box>
          ) : null}
        </>
      ) : null}
    </Dialog>
  );
}
