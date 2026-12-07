import AppsIcon from "@mui/icons-material/Apps";
import DownloadDoneIcon from "@mui/icons-material/DownloadDone";
import UpdateIcon from "@mui/icons-material/Update";
import {
  Box,
  Chip,
  Divider,
  List,
  ListItemButton,
  ListItemIcon,
  ListItemText,
  Typography,
} from "@mui/material";

import type { Filter } from "../types";
import { formatDate } from "../lib/format";

interface SidebarProps {
  filter: Filter;
  onFilterChange: (filter: Filter) => void;
  counts: Record<Filter, number>;
  tags: string[];
  activeTag: string | null;
  onTagChange: (tag: string | null) => void;
  generatedAtMs: number | null;
  missing: boolean;
  location: string;
  verified: boolean;
}

export function Sidebar({
  filter,
  onFilterChange,
  counts,
  tags,
  activeTag,
  onTagChange,
  generatedAtMs,
  missing,
  location,
  verified,
}: SidebarProps) {
  return (
    <Box
      component="nav"
      sx={{
        width: 248,
        flexShrink: 0,
        borderRight: 1,
        borderColor: "divider",
        display: "flex",
        flexDirection: "column",
        py: 2,
        gap: 2,
        overflowY: "auto",
      }}
    >
      <List dense disablePadding>
        <ListItemButton selected={filter === "all"} onClick={() => onFilterChange("all")}>
          <ListItemIcon sx={{ minWidth: 36 }}>
            <AppsIcon fontSize="small" />
          </ListItemIcon>
          <ListItemText primary="Все проекты" />
          <Typography variant="caption" color="text.secondary">
            {counts.all}
          </Typography>
        </ListItemButton>

        <ListItemButton
          selected={filter === "installed"}
          onClick={() => onFilterChange("installed")}
        >
          <ListItemIcon sx={{ minWidth: 36 }}>
            <DownloadDoneIcon fontSize="small" />
          </ListItemIcon>
          <ListItemText primary="Установленные" />
          <Typography variant="caption" color="text.secondary">
            {counts.installed}
          </Typography>
        </ListItemButton>

        <ListItemButton selected={filter === "updates"} onClick={() => onFilterChange("updates")}>
          <ListItemIcon sx={{ minWidth: 36 }}>
            <UpdateIcon fontSize="small" />
          </ListItemIcon>
          <ListItemText primary="Обновления" />
          <Typography variant="caption" color="text.secondary">
            {counts.updates}
          </Typography>
        </ListItemButton>
      </List>

      <Divider />

      <Box sx={{ px: 2 }}>
        <Typography variant="overline" color="text.secondary">
          Теги
        </Typography>
        <Box sx={{ display: "flex", flexWrap: "wrap", gap: 0.75, mt: 1 }}>
          {tags.length === 0 ? (
            <Typography variant="caption" color="text.secondary">
              Пока пусто
            </Typography>
          ) : (
            tags.map((tag) => (
              <Chip
                key={tag}
                label={tag}
                size="small"
                variant={activeTag === tag ? "filled" : "outlined"}
                color={activeTag === tag ? "primary" : "default"}
                onClick={() => onTagChange(activeTag === tag ? null : tag)}
              />
            ))
          )}
        </Box>
      </Box>

      <Box sx={{ flex: 1 }} />

      <Box sx={{ px: 2 }}>
        <Typography variant="caption" color="text.secondary" sx={{ display: "block" }}>
          {missing ? "Нет реестра" : "Реестр"}
        </Typography>
        {location ? (
          <Typography
            variant="caption"
            color="text.secondary"
            title={location}
            sx={{ display: "block", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}
          >
            {location}
          </Typography>
        ) : null}
        <Typography variant="caption" color="text.secondary" sx={{ display: "block" }}>
          {missing ? "подпись не проверяется" : verified ? "подпись проверена" : "без подписи"}
        </Typography>
        <Typography variant="caption" color="text.secondary" sx={{ display: "block" }}>
          {generatedAtMs ? `обновлён ${formatDate(generatedAtMs)}` : "не загружен"}
        </Typography>
      </Box>
    </Box>
  );
}
