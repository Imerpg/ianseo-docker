(function () {
  "use strict";

  var STORAGE_KEY = "ianseo-overlay-theme";
  var root = document.documentElement;

  function applyTheme(theme) {
    if (theme === "dark") {
      root.setAttribute("data-ianseo-theme", "dark");
    } else {
      root.removeAttribute("data-ianseo-theme");
    }
  }

  try {
    var saved = window.localStorage.getItem(STORAGE_KEY);
    if (saved === "dark") {
      applyTheme("dark");
    }
  } catch (_) {
    // Ignore storage errors in private/restricted browsers
  }

  function mountToggle() {
    // Skip embedded frames/popups and avoid duplicate buttons
    if (window.self !== window.top) return;
    if (!document.body || document.getElementById("ianseo-overlay-toggle")) return;

    var btn = document.createElement("button");
    btn.id = "ianseo-overlay-toggle";
    btn.type = "button";

    function syncLabel() {
      var isDark = root.getAttribute("data-ianseo-theme") === "dark";
      btn.setAttribute("aria-pressed", isDark ? "true" : "false");
      btn.textContent = isDark ? "Thème clair" : "Thème sombre";
      btn.title = isDark
        ? "Revenir au thème clair d'Ianseo (surcouche locale)"
        : "Activer le thème sombre d'Ianseo (surcouche locale, sans effet sur l'impression)";
    }

    btn.addEventListener("click", function () {
      var next = root.getAttribute("data-ianseo-theme") === "dark" ? "light" : "dark";
      applyTheme(next);
      try {
        window.localStorage.setItem(STORAGE_KEY, next);
      } catch (_) {
        // Ignore storage errors
      }
      syncLabel();
    });

    syncLabel();
    document.body.appendChild(btn);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", mountToggle, { once: true });
  } else {
    mountToggle();
  }
})();
