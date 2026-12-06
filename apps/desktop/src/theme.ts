import { createTheme } from "@mui/material/styles";

export type ColorMode = "light" | "dark";

const fontStack = [
  "Roboto",
  "-apple-system",
  "BlinkMacSystemFont",
  "Segoe UI",
  "Inter",
  "system-ui",
  "sans-serif",
].join(", ");

/**
 * Material Design 3 в трактовке MUI.
 *
 * Токены подобраны под десктоп: увеличенные радиусы (16 для карточек, 28 для пилюль),
 * тональные поверхности вместо резких теней, спокойный primary.
 */
export function buildTheme(mode: ColorMode) {
  const isDark = mode === "dark";

  return createTheme({
    palette: {
      mode,
      primary: isDark
        ? { main: "#A8C7FA", contrastText: "#00315C" }
        : { main: "#0B57D0", contrastText: "#FFFFFF" },
      secondary: isDark
        ? { main: "#CAC4D0", contrastText: "#1D1B20" }
        : { main: "#565E71", contrastText: "#FFFFFF" },
      background: {
        default: isDark ? "#131316" : "#F7F8FB",
        paper: isDark ? "#1D1B20" : "#FFFFFF",
      },
      divider: isDark ? "rgba(255,255,255,0.12)" : "rgba(0,0,0,0.10)",
      text: {
        primary: isDark ? "#E6E1E5" : "#1B1B1F",
        secondary: isDark ? "#CAC4D0" : "#49454F",
      },
    },
    shape: { borderRadius: 16 },
    typography: {
      fontFamily: fontStack,
      h5: { fontWeight: 600, letterSpacing: "-0.01em" },
      h6: { fontWeight: 600, letterSpacing: "-0.01em" },
      subtitle1: { fontWeight: 500 },
      button: { textTransform: "none", fontWeight: 600, letterSpacing: 0 },
    },
    components: {
      MuiCssBaseline: {
        styleOverrides: {
          body: { backgroundColor: isDark ? "#131316" : "#F7F8FB" },
        },
      },
      MuiButton: {
        defaultProps: { disableElevation: true },
        styleOverrides: {
          root: { borderRadius: 20, paddingInline: 18 },
        },
      },
      MuiCard: {
        defaultProps: { elevation: 0 },
        styleOverrides: {
          root: {
            borderRadius: 16,
            border: `1px solid ${isDark ? "rgba(255,255,255,0.10)" : "rgba(0,0,0,0.08)"}`,
            transition: "box-shadow 160ms ease, transform 160ms ease",
          },
        },
      },
      MuiCardActionArea: {
        styleOverrides: { root: { borderRadius: 16 } },
      },
      MuiChip: {
        styleOverrides: { root: { borderRadius: 8, fontWeight: 500 } },
      },
      MuiListItemButton: {
        styleOverrides: { root: { borderRadius: 28, marginInline: 8 } },
      },
      MuiTextField: {
        defaultProps: { size: "small" },
      },
      MuiTooltip: {
        defaultProps: { arrow: true, enterDelay: 500 },
      },
      MuiAppBar: {
        defaultProps: { elevation: 0, color: "transparent" },
      },
    },
  });
}
