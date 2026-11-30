(() => {
  const key = "kringkring.theme";
  const paletteKey = "kringkring.palette";
  const root = document.documentElement;
  try {
    const saved = localStorage.getItem(key);
    if (saved === "light" || saved === "dark") root.dataset.theme = saved;
    // Applied before first paint so the picked palette never flashes.
    const palette = localStorage.getItem(paletteKey);
    if (palette) root.dataset.palette = palette;
  } catch {
    // The system theme still works if this browser blocks storage.
  }

  const store = (name, value) => {
    try {
      if (value === undefined) localStorage.removeItem(name);
      else localStorage.setItem(name, value);
    } catch {
      // Still switch for the current page.
    }
  };

  document.addEventListener("DOMContentLoaded", () => {
    const picker = document.querySelector(".theme-picker");
    if (!picker) return;
    const mode = picker.querySelector("[data-theme-mode]");
    const palette = picker.querySelector("[data-theme-palette]");
    mode.value = root.dataset.theme ?? "system";
    if ([...palette.options].some((option) => option.value === root.dataset.palette)) palette.value = root.dataset.palette;
    root.dataset.palette = palette.value;
    picker.hidden = false;

    mode.addEventListener("change", () => {
      if (mode.value === "system") delete root.dataset.theme;
      else root.dataset.theme = mode.value;
      store(key, mode.value === "system" ? undefined : mode.value);
    });
    palette.addEventListener("change", () => {
      root.dataset.palette = palette.value;
      store(paletteKey, palette.value);
    });
    picker.addEventListener("keydown", (event) => {
      if (event.key === "Escape" && picker.open) {
        picker.open = false;
        picker.querySelector("summary").focus();
      }
    });
    document.addEventListener("pointerdown", (event) => {
      if (picker.open && !picker.contains(event.target)) picker.open = false;
    });
  });
})();
