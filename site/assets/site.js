/* Progressive-enhancement JS for Capsule docs: theme toggle, drawer, copy, search, scroll-spy TOC, click-to-play demo. */
(function () {
  "use strict";

  // 1. Theme toggle with crisp SVG icon + clear state label.
  var themeBtn = document.getElementById("theme-toggle");
  var sunSvg = '<svg class="theme-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M4.93 19.07l1.41-1.41M17.66 6.34l1.41-1.41"/></svg>';
  var moonSvg = '<svg class="theme-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z"/></svg>';

  function currentTheme() {
    var attr = document.documentElement.getAttribute("data-theme");
    if (attr === "light" || attr === "dark") return attr;
    return window.matchMedia && window.matchMedia("(prefers-color-scheme: dark)").matches
      ? "dark"
      : "light";
  }
  function updateThemeLabel() {
    if (!themeBtn) return;
    var cur = currentTheme();
    var next = cur === "dark" ? "light" : "dark";
    themeBtn.innerHTML = (cur === "dark" ? moonSvg : sunSvg) + "<span>" + (cur === "dark" ? "Dark" : "Light") + "</span>";
    themeBtn.setAttribute("aria-label", "Theme: " + cur + ". Switch to " + next + " theme");
    themeBtn.setAttribute("title", "Switch to " + next + " theme");
  }
  if (themeBtn) {
    updateThemeLabel();
    themeBtn.addEventListener("click", function () {
      var next = currentTheme() === "dark" ? "light" : "dark";
      document.documentElement.setAttribute("data-theme", next);
      try { localStorage.setItem("capsule-theme", next); } catch (_) {}
      updateThemeLabel();
    });
  }

  // 2. Mobile navigation drawer.
  var menuBtn = document.getElementById("menu-toggle");
  var sidebar = document.getElementById("sidebar");
  var backdrop = document.getElementById("drawer-backdrop");
  function setDrawer(open) {
    if (!sidebar || !backdrop || !menuBtn) return;
    sidebar.classList.toggle("open", open);
    backdrop.hidden = !open;
    menuBtn.setAttribute("aria-expanded", String(open));
  }
  if (menuBtn) {
    menuBtn.addEventListener("click", function () {
      setDrawer(!sidebar.classList.contains("open"));
    });
  }
  if (backdrop) {
    backdrop.addEventListener("click", function () { setDrawer(false); });
  }
  document.addEventListener("keydown", function (e) {
    if (e.key === "Escape") {
      setDrawer(false);
      if (resultsEl) resultsEl.hidden = true;
    }
  });

  // 3. Copy buttons (strips leading "$ " shell prompts).
  document.querySelectorAll(".copy-btn").forEach(function (btn) {
    btn.addEventListener("click", function () {
      var block = btn.closest(".code-block");
      if (!block) return;
      var code = block.querySelector("pre code");
      if (!code) return;
      var text = code.innerText
        .split("\n")
        .map(function (line) { return line.replace(/^\$\s+/, ""); })
        .join("\n")
        .trim();
      var done = function () {
        var prev = btn.textContent;
        btn.textContent = "Copied \u2713";
        btn.classList.add("copied");
        setTimeout(function () {
          btn.textContent = prev || "Copy";
          btn.classList.remove("copied");
        }, 1500);
      };
      if (navigator.clipboard && navigator.clipboard.writeText) {
        navigator.clipboard.writeText(text).then(done).catch(function () {});
      }
    });
  });

  // 4. Scroll-spy highlighting for right-hand "On this page" TOC.
  var tocLinks = Array.prototype.slice.call(document.querySelectorAll(".toc a[href^='#']"));
  if (tocLinks.length > 0 && "IntersectionObserver" in window) {
    var linkById = {};
    var headings = [];
    tocLinks.forEach(function (a) {
      var id = a.getAttribute("href").slice(1);
      var h = document.getElementById(id);
      if (h) {
        linkById[id] = a;
        headings.push(h);
      }
    });
    function setActive(id) {
      tocLinks.forEach(function (a) {
        var match = a.getAttribute("href") === "#" + id;
        a.classList.toggle("active", match);
        if (match) a.setAttribute("aria-current", "location");
        else a.removeAttribute("aria-current");
      });
    }
    if (headings.length > 0) setActive(headings[0].id);

    var observer = new IntersectionObserver(
      function (entries) {
        var visible = entries.filter(function (e) { return e.isIntersecting; });
        if (visible.length > 0) {
          visible.sort(function (a, b) { return a.boundingClientRect.top - b.boundingClientRect.top; });
          setActive(visible[0].target.id);
        }
      },
      { rootMargin: "-72px 0px -65% 0px", threshold: 0 }
    );
    headings.forEach(function (h) { observer.observe(h); });
  }

  // 5. Live client-side search backed by /search-index.json.
  var input = document.getElementById("site-search");
  var resultsEl = document.getElementById("search-results");
  var indexCache = null;

  var basePath = document.documentElement.getAttribute("data-base") || "";

  function loadIndex() {
    if (indexCache) return Promise.resolve(indexCache);
    return fetch(basePath + "/search-index.json")
      .then(function (r) { return r.json(); })
      .then(function (data) { indexCache = data; return data; })
      .catch(function () { return []; });
  }

  function renderResults(items, q) {
    if (!resultsEl) return;
    resultsEl.innerHTML = "";
    if (!q) { resultsEl.hidden = true; return; }
    var ql = q.toLowerCase();
    var hits = items.filter(function (it) {
      return (
        it.title.toLowerCase().indexOf(ql) !== -1 ||
        it.description.toLowerCase().indexOf(ql) !== -1 ||
        it.keywords.toLowerCase().indexOf(ql) !== -1
      );
    }).slice(0, 8);

    if (hits.length === 0) {
      var empty = document.createElement("div");
      empty.className = "search-empty";
      empty.textContent = "No matching pages.";
      resultsEl.appendChild(empty);
    } else {
      hits.forEach(function (it) {
        var a = document.createElement("a");
        a.className = "search-result-item";
        a.href = it.url;
        var t = document.createElement("span");
        t.className = "search-result-title";
        t.textContent = it.title;
        var d = document.createElement("span");
        d.className = "search-result-desc";
        d.textContent = it.description;
        a.appendChild(t);
        a.appendChild(d);
        resultsEl.appendChild(a);
      });
    }
    resultsEl.hidden = false;
  }

  if (input && resultsEl) {
    input.addEventListener("input", function () {
      var q = input.value.trim();
      if (!q) { resultsEl.hidden = true; return; }
      loadIndex().then(function (items) { renderResults(items, q); });
    });
    document.addEventListener("click", function (e) {
      if (!e.target.closest(".search-wrap")) resultsEl.hidden = true;
    });
  }

  // 6. Accessible selectable tabs (e.g., Linux distro dependency tabs).
  document.querySelectorAll(".tabs").forEach(function (group) {
    var btns = Array.prototype.slice.call(group.querySelectorAll('[role="tab"]'));
    var panels = Array.prototype.slice.call(group.querySelectorAll('[role="tabpanel"]'));
    if (btns.length === 0 || panels.length === 0) return;

    function select(idx, focusBtn) {
      btns.forEach(function (b, i) {
        var active = i === idx;
        b.setAttribute("aria-selected", String(active));
        b.setAttribute("tabindex", active ? "0" : "-1");
        if (panels[i]) panels[i].hidden = !active;
      });
      if (focusBtn && btns[idx]) btns[idx].focus();
    }

    btns.forEach(function (btn, idx) {
      btn.addEventListener("click", function () { select(idx, false); });
      btn.addEventListener("keydown", function (e) {
        if (e.key === "ArrowRight") {
          e.preventDefault();
          select((idx + 1) % btns.length, true);
        } else if (e.key === "ArrowLeft") {
          e.preventDefault();
          select((idx - 1 + btns.length) % btns.length, true);
        }
      });
    });

    select(0, false);
    group.classList.add("tabs-ready");
  });

  // 7. Optional click-to-play terminal demo (starts ONLY on click, with pause).
  var demoBtn = document.getElementById("demo-play");
  var demoOut = document.getElementById("demo-screen");
  if (demoBtn && demoOut) {
    var lines = (demoOut.getAttribute("data-lines") || "").split("\n");
    var timer = null;
    var pos = 0;
    var running = false;
    function stop() {
      running = false;
      if (timer) { clearInterval(timer); timer = null; }
      demoBtn.textContent = pos >= lines.length ? "Replay" : "Play demo";
    }
    demoBtn.addEventListener("click", function () {
      if (running) { stop(); return; }
      if (pos >= lines.length || pos === 0) { pos = 0; demoOut.textContent = ""; }
      running = true;
      demoBtn.textContent = "Pause";
      timer = setInterval(function () {
        if (pos >= lines.length) { stop(); return; }
        demoOut.textContent += (pos > 0 ? "\n" : "") + lines[pos];
        pos += 1;
      }, 90);
    });
  }
})();
