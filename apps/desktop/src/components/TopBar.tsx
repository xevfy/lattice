import DarkModeIcon from "@mui/icons-material/DarkMode";
import LightModeIcon from "@mui/icons-material/LightMode";
import SearchIcon from "@mui/icons-material/Search";
import SettingsIcon from "@mui/icons-material/Settings";
import SyncIcon from "@mui/icons-material/Sync";
import UpdateIcon from "@mui/icons-material/Update";
import CloseIcon from "@mui/icons-material/Close";
import {
  AppBar,
  Box,
  Button,
  IconButton,
  InputAdornment,
  TextField,
  Toolbar,
  Tooltip,
  Typography,
} from "@mui/material";
import { alpha } from "@mui/material/styles";

import type { ColorMode } from "../theme";

interface TopBarProps {
  query: string;
  onQueryChange: (value: string) => void;
  mode: ColorMode;
  onToggleMode: () => void;
  onRefresh: () => void;
  refreshing: boolean;
  /** Сколько установленных проектов можно обновить. */
  updateCount: number;
  onUpdateAll: () => void;
  onSettings: () => void;
}

export function TopBar({
  query,
  onQueryChange,
  mode,
  onToggleMode,
  onRefresh,
  refreshing,
  updateCount,
  onUpdateAll,
  onSettings,
}: TopBarProps) {
  return (
    <AppBar
      position="static"
      sx={{
        borderBottom: 1,
        borderColor: "divider",
        backgroundColor: (theme) => alpha(theme.palette.background.paper, 0.82),
        backdropFilter: "blur(12px)",
      }}
    >
      <Toolbar sx={{ gap: 2, minHeight: 64 }}>
        <Box sx={{ display: "flex", alignItems: "center", gap: 1.5, pr: 2 }}>
          <Box
            aria-hidden
            sx={{
              width: 34,
              height: 34,
              borderRadius: 2.5,
              display: "grid",
              placeItems: "center",
              bgcolor: "primary.main",
              color: "primary.contrastText",
              fontWeight: 700,
              fontSize: 18,
            }}
          >
            L
          </Box>
          <Box>
            <Typography variant="h6" sx={{ lineHeight: 1.1 }}>
              Lattice
            </Typography>
            <Typography variant="caption" color="text.secondary" sx={{ lineHeight: 1.1 }}>
              каталог проектов
            </Typography>
          </Box>
        </Box>

        <TextField
          value={query}
          onChange={(event) => onQueryChange(event.target.value)}
          placeholder="Поиск по каталогу"
          aria-label="Поиск по каталогу"
          sx={{ flex: 1, maxWidth: 460 }}
          slotProps={{
            input: {
              startAdornment: (
                <InputAdornment position="start">
                  <SearchIcon fontSize="small" />
                </InputAdornment>
              ),
              endAdornment: query ? (
                <InputAdornment position="end">
                  <IconButton size="small" aria-label="Очистить" onClick={() => onQueryChange("")}>
                    <CloseIcon fontSize="small" />
                  </IconButton>
                </InputAdornment>
              ) : null,
              sx: { borderRadius: 28, bgcolor: "background.default" },
            },
          }}
        />

        <Box sx={{ flex: 1 }} />

        {updateCount > 0 ? (
          <Tooltip title="Поставить свежие версии всем установленным проектам">
            <Button
              size="small"
              variant="outlined"
              startIcon={<UpdateIcon />}
              onClick={onUpdateAll}
              sx={{ borderRadius: 20 }}
            >
              Обновить всё ({updateCount})
            </Button>
          </Tooltip>
        ) : null}

        <Tooltip title={refreshing ? "Обновление реестра…" : "Обновить реестр"}>
          <span>
            <IconButton onClick={onRefresh} disabled={refreshing} aria-label="Обновить реестр">
              <SyncIcon
                sx={{
                  animation: refreshing ? "spin 1.2s linear infinite" : "none",
                  "@keyframes spin": {
                    from: { transform: "rotate(0deg)" },
                    to: { transform: "rotate(360deg)" },
                  },
                }}
              />
            </IconButton>
          </span>
        </Tooltip>

        <Tooltip title={mode === "dark" ? "Светлая тема" : "Тёмная тема"}>
          <IconButton onClick={onToggleMode} aria-label="Переключить тему">
            {mode === "dark" ? <LightModeIcon /> : <DarkModeIcon />}
          </IconButton>
        </Tooltip>

        <Tooltip title="Настройки">
          <IconButton onClick={onSettings} aria-label="Настройки">
            <SettingsIcon />
          </IconButton>
        </Tooltip>
      </Toolbar>
    </AppBar>
  );
}
