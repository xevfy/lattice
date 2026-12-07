import DownloadIcon from "@mui/icons-material/Download";
import OpenInNewIcon from "@mui/icons-material/OpenInNew";
import UpdateIcon from "@mui/icons-material/Update";
import {
  Avatar,
  Box,
  Button,
  Card,
  CardActions,
  CardContent,
  Chip,
  CircularProgress,
  LinearProgress,
  Stack,
  Tooltip,
  Typography,
} from "@mui/material";

import { initials, osLabel, stageLabel, stagePercent } from "../lib/format";
import type { IndexProject, InstallProgress, InstalledInfo } from "../types";

interface ProjectCardProps {
  project: IndexProject;
  installed?: InstalledInfo;
  progress?: InstallProgress;
  busy: boolean;
  updateAvailable: boolean;
  /** Идёт удаление установки: отдельное состояние, чтобы не показывать «Установка…». */
  uninstalling?: boolean;
  onInstall: () => void;
  onCancel: () => void;
  onDetails: () => void;
}

export function ProjectCard({
  project,
  installed,
  progress,
  busy,
  updateAvailable,
  uninstalling = false,
  onInstall,
  onCancel,
  onDetails,
}: ProjectCardProps) {
  const platforms = project.targets ?? [];
  // Одна плашка на ОС: цель — пара (os, arch), а архитектура видна в подсказке.
  const systems = [...new Set(platforms.map((target) => target.os))];
  const percent = progress ? stagePercent(progress) : null;

  return (
    <Card
      sx={{
        display: "flex",
        flexDirection: "column",
        "&:hover": {
          boxShadow: (theme) => theme.shadows[4],
          transform: "translateY(-1px)",
        },
      }}
    >
      <CardContent sx={{ flex: 1, pb: 1 }}>
        <Stack direction="row" spacing={1.5} sx={{ alignItems: "flex-start" }}>
          <Avatar
            variant="rounded"
            sx={{
              bgcolor: "primary.main",
              color: "primary.contrastText",
              width: 44,
              height: 44,
              borderRadius: 3,
              fontWeight: 700,
            }}
          >
            {initials(project.name)}
          </Avatar>

          <Box sx={{ minWidth: 0, flex: 1 }}>
            <Stack direction="row" spacing={1} sx={{ alignItems: "center" }}>
              <Typography variant="subtitle1" noWrap title={project.name}>
                {project.name}
              </Typography>
              <Chip label={`v${project.latest}`} size="small" variant="outlined" />
            </Stack>

            <Typography
              variant="body2"
              color="text.secondary"
              sx={{
                mt: 0.5,
                display: "-webkit-box",
                WebkitLineClamp: 2,
                WebkitBoxOrient: "vertical",
                overflow: "hidden",
                minHeight: "2.7em",
              }}
            >
              {project.summary ?? "Без описания"}
            </Typography>
          </Box>
        </Stack>

        <Stack direction="row" spacing={0.75} sx={{ mt: 1.5, flexWrap: "wrap", gap: 0.75 }}>
          {systems.map((os) => {
            const arches = platforms
              .filter((target) => target.os === os)
              .map((target) => target.arch)
              .join(", ");

            return (
              <Tooltip key={os} title={arches}>
                <Chip label={osLabel(os)} size="small" sx={{ height: 22 }} />
              </Tooltip>
            );
          })}

          {installed ? (
            <Chip
              label={updateAvailable ? `${installed.version} → ${project.latest}` : "установлен"}
              size="small"
              color={updateAvailable ? "warning" : "success"}
              variant={updateAvailable ? "outlined" : "filled"}
              sx={{ height: 22 }}
            />
          ) : null}

          {installed?.external ? (
            <Tooltip title="Установлено пакетным менеджером или системным установщиком: обновлением и удалением управляет он">
              <Chip label="внешняя" size="small" variant="outlined" sx={{ height: 22 }} />
            </Tooltip>
          ) : null}
        </Stack>
      </CardContent>

      <CardActions sx={{ px: 2, pb: 1.75, pt: 0, gap: 1 }}>
        {uninstalling ? (
          <Button
            variant="outlined"
            color="error"
            startIcon={<CircularProgress size={16} color="inherit" />}
            disabled
          >
            Удаление…
          </Button>
        ) : installed && !updateAvailable ? (
          <Tooltip
            title={
              installed.external
                ? "Запустите из меню приложений или терминала: Lattice не знает путь до бинарника"
                : ""
            }
          >
            <span>
              <Button
                variant="outlined"
                startIcon={<OpenInNewIcon />}
                onClick={onInstall}
                disabled={Boolean(installed.external) || busy}
              >
                Открыть
              </Button>
            </span>
          </Tooltip>
        ) : (
          <Button
            variant="contained"
            startIcon={
              busy ? (
                <CircularProgress size={16} color="inherit" />
              ) : updateAvailable ? (
                <UpdateIcon />
              ) : (
                <DownloadIcon />
              )
            }
            disabled={busy}
            onClick={onInstall}
          >
            {busy ? "Установка…" : updateAvailable ? "Обновить" : "Установить"}
          </Button>
        )}

        {busy && !uninstalling ? (
          <Button variant="text" color="inherit" onClick={onCancel}>
            Отмена
          </Button>
        ) : null}

        <Box sx={{ flex: 1 }} />

        <Button variant="text" onClick={onDetails}>
          Подробнее
        </Button>
      </CardActions>

      {busy && !uninstalling ? (
        <Box sx={{ px: 2, pb: 1.75, pt: 0 }}>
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
    </Card>
  );
}
