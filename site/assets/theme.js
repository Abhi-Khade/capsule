/* Apply saved theme before paint (externalized for strict CSP without unsafe-inline). */
(function () {
  try {
    var t = localStorage.getItem("capsule-theme");
    if (t === "dark" || t === "light") {
      document.documentElement.setAttribute("data-theme", t);
    }
  } catch (_) {}
})();
