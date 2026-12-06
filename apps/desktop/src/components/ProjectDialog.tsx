import DownloadIcon from "@mui/icons-material/Download";
import OpenInNewIcon from "@mui/icons-material/OpenInNew";
import {
  Box,
  Button,
  Chip,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Divider,
  Stack,
  Typography,
} from "@mui/material";

import { formatDate, osLabel } from "../lib/format";
import type { IndexProject, InstalledInfo } from "../types";

interface ProjectDialogProps {
  project: IndexProject | null;
  installed?: InstalledInfo;
  busy: boolean;
  onClose: () => void;
  onInstall: () => void;
}

export function ProjectDialog({
  project,
  installed,
  busy,
  onClose,
  onInstall,
}: ProjectDialogProps) {
  const open = project !== null;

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
            <Button
              variant="contained"
              disabled={busy}
              startIcon={installed ? <OpenInNewIcon /> : <DownloadIcon />}
              onClick={onInstall}
            >
              {busy ? "Установка…" : installed ? "Открыть" : "Установить"}
            </Button>
          </DialogActions>
        </>
      ) : null}
    </Dialog>
  );
}
