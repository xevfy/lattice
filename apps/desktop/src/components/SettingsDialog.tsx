import FolderOpenIcon from "@mui/icons-material/FolderOpen";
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
  TextField,
  ToggleButton,
  ToggleButtonGroup,
  Tooltip,
  Typography,
} from "@mui/material";
import { useEffect, useState } from "react";

import type { AppInfo, ChannelName } from "../types";

interface SettingsDialogProps {
  open: boolean;
  onClose: () => void;
  channel: ChannelName;
  onChannelChange: (channel: ChannelName) => void;
  appInfo: AppInfo | null;
  location: string;
  verified: boolean;
  missing: boolean;
  onRevealApps: () => void;
  /** Сохранить адрес реестра; `null` — сбросить на источник из окружения. */
  onSaveRegistry: (spec: string | null) => Promise<void>;
}

function PathRow({ label, value }: { label: string; value: string | null }) {
  return (
    <Box sx={{ display: "grid", gridTemplateColumns: "120px 1fr", gap: 1, alignItems: "center" }}>
      <Typography variant="caption" color="text.secondary">
        {label}
      </Typography>
      <Typography variant="caption" sx={{ fontFamily: "monospace", wordBreak: "break-all" }}>
        {value ?? "недоступно"}
      </Typography>
    </Box>
  );
}

export function SettingsDialog({
  open,
  onClose,
  channel,
  onChannelChange,
  appInfo,
  location,
  verified,
  missing,
  onRevealApps,
  onSaveRegistry,
}: SettingsDialogProps) {
  const [draft, setDraft] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (open) {
      setDraft("");
      setError(null);
    }
  }, [open]);

  const submit = async () => {
    setSaving(true);
    setError(null);

    try {
      await onSaveRegistry(draft.trim() ? draft.trim() : null);
      setDraft("");
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog open={open} onClose={onClose} fullWidth maxWidth="sm">
      <DialogTitle>Настройки</DialogTitle>
      <DialogContent dividers>
        <Typography variant="subtitle2" gutterBottom>
          Канал обновлений
        </Typography>
        <Typography variant="body2" color="text.secondary" sx={{ mb: 1.5 }}>
          С какого канала ставить и обновлять проекты. При откате канал не меняется.
        </Typography>
        <ToggleButtonGroup
          exclusive
          size="small"
          value={channel}
          onChange={(_, value: ChannelName | null) => {
            if (value) onChannelChange(value);
          }}
          aria-label="Канал обновлений"
        >
          <ToggleButton value="stable">stable</ToggleButton>
          <ToggleButton value="beta">beta</ToggleButton>
          <ToggleButton value="nightly">nightly</ToggleButton>
        </ToggleButtonGroup>

        <Divider sx={{ my: 2.5 }} />

        <Typography variant="subtitle2" gutterBottom>
          Реестр
        </Typography>
        <Stack direction="row" spacing={1} sx={{ mb: 1.5, flexWrap: "wrap", gap: 1 }}>
          <Chip
            size="small"
            label={missing ? "реестр не настроен" : "реестр"}
            color={missing ? "default" : "primary"}
            variant="outlined"
          />
          <Chip
            size="small"
            label={verified ? "подпись проверена" : "подпись не проверяется"}
            color={verified ? "success" : "warning"}
            variant="outlined"
          />
        </Stack>
        <PathRow label="Источник" value={location || null} />
        <PathRow
          label="Публичный ключ"
          value={appInfo ? (appInfo.pubkey ? "задан" : "не задан (LATTICE_PUBKEY)") : null}
        />

        <Stack direction="row" spacing={1} sx={{ mt: 1.5 }}>
          <TextField
            value={draft}
            onChange={(event) => setDraft(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") void submit();
            }}
            label="Новый источник"
            placeholder="/Users/me/lattice-registry или https://…/lattice-registry"
            size="small"
            fullWidth
            disabled={saving}
          />
          <Button variant="contained" disabled={saving} onClick={() => void submit()}>
            {saving ? "Проверяю…" : "Сохранить"}
          </Button>
        </Stack>
        <Typography variant="caption" color="text.secondary" sx={{ display: "block", mt: 1 }}>
          Папка с index.json или HTTPS-базовый URL. Пустое поле сбрасывает источник на
          LATTICE_REGISTRY. Новый источник проверяется до сохранения.
        </Typography>
        {error ? (
          <Typography variant="caption" color="error" sx={{ display: "block", mt: 1 }}>
            {error}
          </Typography>
        ) : null}

        <Divider sx={{ my: 2.5 }} />

        <Typography variant="subtitle2" gutterBottom>
          Файлы
        </Typography>
        <Stack spacing={1}>
          <PathRow label="Приложения" value={appInfo?.appsDir ?? null} />
          <PathRow label="Состояние" value={appInfo?.stateDir ?? null} />
        </Stack>
        <Box sx={{ mt: 1.5 }}>
          <Button
            size="small"
            variant="outlined"
            startIcon={<FolderOpenIcon />}
            disabled={!appInfo?.appsDir}
            onClick={onRevealApps}
          >
            Открыть папку приложений
          </Button>
        </Box>

        <Divider sx={{ my: 2.5 }} />

        <Typography variant="subtitle2" gutterBottom>
          О программе
        </Typography>
        <Typography variant="body2" color="text.secondary">
          {appInfo ? `${appInfo.name} ${appInfo.version} · ${appInfo.platform}` : "Lattice · UI вне Tauri"}
        </Typography>
        <Tooltip title="Установка идёт из подписанного индекса, без обращений к GitHub API">
          <Typography variant="caption" color="text.secondary" sx={{ display: "block", mt: 1 }}>
            Каталог — данные: приложение читает index.json и манифесты, а не GitHub.
          </Typography>
        </Tooltip>
      </DialogContent>
      <DialogActions sx={{ px: 3, py: 2 }}>
        <Button onClick={onClose}>Закрыть</Button>
      </DialogActions>
    </Dialog>
  );
}
