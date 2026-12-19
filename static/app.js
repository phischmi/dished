// Theme handling: "system" (default) follows the device's light/dark
// setting live, "light" and "dark" override it. Loaded in <head> to avoid
// flashing.
(function () {
  var KEY = "dished-theme";
  var AUTO = '<svg class="icon-auto" viewBox="0 0 16 16" aria-hidden="true"><circle cx="8" cy="8" r="6.25" fill="none" stroke="currentColor" stroke-width="1.5"/><path d="M8 1.75a6.25 6.25 0 0 0 0 12.5z" fill="currentColor"/></svg>';
  var ICON = { system: AUTO, light: "☀︎", dark: "☾" };
  var BAR = { light: "#fbfaf6", dark: "#171a16" };
  var root = document.documentElement;
  var media = window.matchMedia("(prefers-color-scheme: dark)");

  function mode() {
    var m = null;
    try { m = localStorage.getItem(KEY); } catch (e) {}
    return m === "light" || m === "dark" ? m : "system";
  }
  function effective(m) {
    return m === "system" ? (media.matches ? "dark" : "light") : m;
  }

  // The theme-color metas carry media queries for the system scheme; an
  // explicit mode overrides both so the status bar matches the page.
  function syncBar(m) {
    var metas = document.querySelectorAll('meta[name="theme-color"]');
    for (var i = 0; i < metas.length; i++) {
      var meta = metas[i];
      if (!meta.dataset.color) meta.dataset.color = meta.getAttribute("content");
      meta.setAttribute("content", m === "system" ? meta.dataset.color : BAR[m]);
    }
  }

  function apply(m) {
    if (m === "system") root.removeAttribute("data-theme");
    else root.setAttribute("data-theme", m);
    syncBar(m);
    var btn = document.getElementById("theme-toggle");
    if (btn) {
      btn.innerHTML = ICON[m];
      var label = btn.getAttribute("aria-label").split(":")[0] + ": " + (btn.dataset["label" + m.charAt(0).toUpperCase() + m.slice(1)] || m);
      btn.title = label;
      btn.setAttribute("aria-label", label);
    }
    var choices = document.querySelectorAll("[data-theme-choice]");
    for (var i = 0; i < choices.length; i++) {
      var on = choices[i].getAttribute("data-theme-choice") === m;
      choices[i].classList.toggle("primary", on);
      choices[i].setAttribute("aria-pressed", on ? "true" : "false");
    }
  }

  function choose(m) {
    try {
      if (m === "system") localStorage.removeItem(KEY);
      else localStorage.setItem(KEY, m);
    } catch (e) {}
    apply(m);
  }

  apply(mode());
  // Switching the theme in another tab, or the device switching between day
  // and night, updates this page too.
  window.addEventListener("storage", function (e) { if (e.key === KEY) apply(mode()); });
  if (media.addEventListener) media.addEventListener("change", function () { apply(mode()); });

  document.addEventListener("DOMContentLoaded", function () {
    apply(mode());
    var btn = document.getElementById("theme-toggle");
    if (btn) btn.addEventListener("click", function () {
      // system -> the opposite of what the system shows -> the other one -> system
      var m = mode(), sys = effective("system");
      var other = sys === "dark" ? "light" : "dark";
      choose(m === "system" ? other : m === other ? sys : "system");
    });
    document.addEventListener("click", function (e) {
      var c = e.target.closest && e.target.closest("[data-theme-choice]");
      if (c) choose(c.getAttribute("data-theme-choice"));
    });
  });
})();

// Small helpers for forms. Everything works without JavaScript too; this
// only makes it quicker on a phone.
(function () {
  // Photos are scaled down in the browser before upload: a phone photo of
  // 4–12 MB becomes a JPEG of a few hundred KB, plenty for a recipe page.
  var MAX_SIDE = 2000;
  var QUALITY = 0.85;

  function shrink(file) {
    if (!file.type || file.type.indexOf("image/") !== 0 || !window.createImageBitmap) {
      return Promise.resolve(file);
    }
    return createImageBitmap(file, { imageOrientation: "from-image" }).then(function (bmp) {
      var scale = Math.min(1, MAX_SIDE / Math.max(bmp.width, bmp.height));
      if (scale === 1 && file.type === "image/jpeg" && file.size < 1500000) return file;
      var c = document.createElement("canvas");
      c.width = Math.round(bmp.width * scale);
      c.height = Math.round(bmp.height * scale);
      c.getContext("2d").drawImage(bmp, 0, 0, c.width, c.height);
      return new Promise(function (resolve) {
        c.toBlob(function (blob) {
          resolve(blob ? new File([blob], "photo.jpg", { type: "image/jpeg" }) : file);
        }, "image/jpeg", QUALITY);
      });
    }).catch(function () { return file; });
  }

  function resize(input) {
    if (!input.files || !input.files.length || !window.DataTransfer) return Promise.resolve();
    return Promise.all(Array.prototype.map.call(input.files, shrink)).then(function (files) {
      var dt = new DataTransfer();
      files.forEach(function (f) { dt.items.add(f); });
      input.files = dt.files;
    });
  }

  // "Add row": copy the <template> with a fresh index.
  function addRow(containerId) {
    var box = document.getElementById(containerId);
    var tpl = document.getElementById(containerId.replace(/s$/, "") + "-template");
    if (!box || !tpl) return;
    var next = box.children.length;
    while (box.querySelector('[name$="_' + next + '"]')) next++;
    var wrap = document.createElement("div");
    wrap.innerHTML = tpl.innerHTML.replace(/__i__/g, String(next)).trim();
    var row = wrap.firstElementChild;
    box.appendChild(row);
    var first = row.querySelector("input");
    if (first) first.focus();
  }

  document.addEventListener("change", function (e) {
    var input = e.target;
    if (!input.matches) return;
    if (input.matches("input[type=file][data-resize]")) {
      var form = input.form;
      if (form) form.classList.add("busy");
      resize(input).then(function () { if (form) form.classList.remove("busy"); });
    }
    if (input.matches("[data-auto-submit]") && input.form) input.form.submit();
  });

  // Recipe list in select mode: count the picked cards, "Select all".
  function countPicked(form) {
    var out = form && form.querySelector("[data-selected-count]");
    var n = form ? form.querySelectorAll("input.pick:checked").length : 0;
    if (out) out.textContent = n;
    // Nothing picked: the actions wait.
    var acts = form ? form.querySelectorAll(".bulk-actions button") : [];
    for (var i = 0; i < acts.length; i++) acts[i].disabled = n === 0;
  }
  document.addEventListener("change", function (e) {
    if (e.target.matches && e.target.matches("input.pick")) countPicked(e.target.form);
  });
  // pageshow also covers a page restored with its ticks by "Back".
  window.addEventListener("pageshow", function () {
    var f = document.querySelector("form.bulk-form");
    if (f) countPicked(f);
  });

  document.addEventListener("click", function (e) {
    var t = e.target.closest && e.target.closest("[data-add-row]");
    if (t) addRow(t.getAttribute("data-add-row"));
    var all = e.target.closest && e.target.closest("[data-select-all]");
    if (all && all.form) {
      var picks = all.form.querySelectorAll("input.pick");
      var none = all.form.querySelectorAll("input.pick:checked").length < picks.length;
      for (var i = 0; i < picks.length; i++) picks[i].checked = none;
      countPicked(all.form);
    }
  });

  document.addEventListener("submit", function (e) {
    var f = e.target;
    // htmx forms ask with hx-confirm and have handled the event already.
    if (e.defaultPrevented) return;
    // A button may ask for itself (bulk delete next to bulk edit).
    var msg = (e.submitter && e.submitter.getAttribute("data-confirm")) || f.getAttribute("data-confirm");
    if (msg && !window.confirm(msg)) {
      e.preventDefault();
      return;
    }
    if (f.hasAttribute("data-busy")) f.classList.add("busy");
  });

  // Shopping list: Enter adds the item (Shift+Enter for another line), and
  // the field empties once htmx has added it.
  document.addEventListener("keydown", function (e) {
    var ta = e.target;
    if (e.key !== "Enter" || e.shiftKey || e.isComposing || !ta.matches || !ta.matches("form[data-reset-on-success] textarea")) return;
    e.preventDefault();
    if (ta.value.trim() && ta.form.requestSubmit) ta.form.requestSubmit();
  });
  document.addEventListener("htmx:afterRequest", function (e) {
    var f = e.detail && e.detail.elt;
    if (f && f.matches && f.matches("form[data-reset-on-success]") && e.detail.successful) {
      f.reset();
      var ta = f.querySelector("textarea");
      if (ta) ta.focus();
    }
  });

  // Installed app: register the service worker (it caches nothing).
  if ("serviceWorker" in navigator) {
    window.addEventListener("load", function () {
      navigator.serviceWorker.register("/sw.js").catch(function () {});
    });
  }
})();
