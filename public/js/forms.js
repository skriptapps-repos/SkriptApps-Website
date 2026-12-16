/* Skript Draft 3.0 — Select (portail body, haut/bas, feuille mobile <= 640px, clavier) + uploads directs Supabase Storage */
(function () {
  "use strict";
  var $ = function (s, r) { return (r || document).querySelector(s); };
  var $$ = function (s, r) { return Array.prototype.slice.call((r || document).querySelectorAll(s)); };
  function el(t, c, a) { var e = document.createElement(t); if (c) e.className = c; if (a) for (var k in a) e.setAttribute(k, a[k]); return e; }

  /* ---------- Select ---------- */
  $$("[data-select]").forEach(function (root) {
    var options = JSON.parse(root.getAttribute("data-options") || "[]");
    var placeholder = root.getAttribute("data-placeholder") || "Choisir…";
    var listId = root.getAttribute("data-list-id");
    var input = $("input[type=hidden]", root), btn = $(".ac-select-btn", root);
    var value = input.value, open = false, mounted = false, closing = false, active = -1, pos = null, sheet = false, timer = 0;
    var backdrop = null, list = null;

    function current() { for (var i = 0; i < options.length; i++) if (options[i].value === value) return options[i]; return null; }
    function idx() { for (var i = 0; i < options.length; i++) if (options[i].value === value) return i; return -1; }
    function paintBtn() {
      var c = current(), s = $("span", btn);
      s.className = c ? "" : "ph"; s.textContent = c ? c.label : placeholder;
      root.classList.toggle("open", open);
      btn.setAttribute("aria-expanded", String(open));
    }
    function place() {
      var r = btn.getBoundingClientRect();
      var below = window.innerHeight - r.bottom;
      var up = below < 240 && r.top > below;
      pos = up ? { left: r.left, width: r.width, bottom: window.innerHeight - r.top + 6, maxH: Math.min(260, r.top - 16) }
               : { left: r.left, width: r.width, top: r.bottom + 6, maxH: Math.min(260, below - 16) };
      paintList();
    }
    function paintList() {
      if (!mounted || !(sheet || pos)) return;
      if (!list) {
        if (sheet) { backdrop = el("div", "ac-sheet-backdrop"); backdrop.addEventListener("click", function () { setOpen(false); }); document.body.appendChild(backdrop); }
        list = el("ul", "", { id: listId, role: "listbox" });
        options.forEach(function (o, i) {
          var li = el("li", "", { role: "option" });
          li.textContent = o.label;
          li.addEventListener("mouseenter", function () { active = i; paintItems(); });
          li.addEventListener("mousedown", function (e) { e.preventDefault(); choose(o.value); });
          li.addEventListener("click", function () { if (sheet) choose(o.value); });
          list.appendChild(li);
        });
        document.body.appendChild(list);
      }
      var up = pos && pos.bottom !== undefined;
      list.className = "ac-select-list" + (sheet ? " sheet" : up ? " up" : "") + (closing ? " closing" : "");
      if (backdrop) backdrop.className = "ac-sheet-backdrop" + (closing ? " closing" : "");
      if (sheet || !pos) list.removeAttribute("style");
      else {
        list.style.left = pos.left + "px"; list.style.width = pos.width + "px"; list.style.maxHeight = pos.maxH + "px";
        list.style.top = pos.top !== undefined ? pos.top + "px" : ""; list.style.bottom = pos.bottom !== undefined ? pos.bottom + "px" : "";
      }
      paintItems();
    }
    function paintItems() {
      if (!list) return;
      $$("li", list).forEach(function (li, i) {
        var sel = options[i].value === value;
        li.setAttribute("aria-selected", String(sel));
        li.className = ((sel ? "sel" : "") + (i === active ? " act" : "")).trim();
      });
    }
    function unmount() { if (list) list.remove(); if (backdrop) backdrop.remove(); list = backdrop = null; mounted = false; closing = false; }
    function onDoc(e) {
      var t = e.target;
      if (btn.contains(t) || (list && list.contains(t))) return;
      if (t.classList && t.classList.contains("ac-sheet-backdrop")) return;
      setOpen(false);
    }
    function setOpen(v) {
      if (v === open) return;
      open = v; paintBtn();
      if (open) {
        clearTimeout(timer); mounted = true; closing = false;
        if (!sheet) place(); else paintList();
        document.addEventListener("mousedown", onDoc);
        window.addEventListener("resize", place); window.addEventListener("scroll", place, true);
      } else {
        document.removeEventListener("mousedown", onDoc);
        window.removeEventListener("resize", place); window.removeEventListener("scroll", place, true);
        if (!mounted) return;
        closing = true; paintList();
        timer = setTimeout(unmount, sheet ? 280 : 180);
      }
    }
    function choose(v) { value = v; input.value = v; setOpen(false); paintBtn(); btn.focus(); }
    btn.addEventListener("click", function () {
      sheet = window.matchMedia("(max-width: 640px)").matches;
      active = idx();
      setOpen(!open);
      if (open) paintItems();
    });
    btn.addEventListener("keydown", function (e) {
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        var base = open ? active : idx();
        setOpen(true);
        active = Math.min(options.length - 1, Math.max(0, base + (e.key === "ArrowDown" ? 1 : -1)));
        paintItems();
      } else if (e.key === "Enter" && open && active >= 0) { e.preventDefault(); choose(options[active].value); }
      else if (e.key === "Escape") setOpen(false);
    });
  });

  /* ---------- Uploads Storage ---------- */
  var MAX = 5 * 1024 * 1024;
  var TYPES = { "image/png": "png", "image/jpeg": "jpg", "image/webp": "webp", "image/gif": "gif" };
  function origin(u) { try { return new URL((u || "").trim()).origin; } catch (e) { return ""; } }
  function uuid() { return crypto.randomUUID(); }
  function upload(base, key, bucket, name, file) {
    return fetch(base + "/storage/v1/object/" + bucket + "/" + name, { method: "POST", headers: { apikey: key, Authorization: "Bearer " + key, "Content-Type": file.type }, body: file })
      .then(function (r) { if (!r.ok) throw new Error(String(r.status)); });
  }

  $$("[data-shot-input]").forEach(function (root) {
    var base = origin(root.getAttribute("data-sb-url")), key = (root.getAttribute("data-sb-key") || "").trim();
    var hidden = $("input[name=screenshot_path]", root), input = $("input[type=file]", root), nameEl = $(".ac-file-name", root), file = $(".ac-file", root);
    var msgEl = null, prevEl = null, rmBtn = null, preview = "";
    function setMsg(state, text, extra) {
      if (!text) { if (msgEl) { msgEl.remove(); msgEl = null; } return; }
      if (!msgEl) { msgEl = el("small", "", { role: "status" }); root.appendChild(msgEl); }
      msgEl.className = "ac-shot-msg " + state; msgEl.textContent = text + (extra || "");
      if (prevEl) root.appendChild(prevEl);
    }
    function clearPreview() { if (preview) URL.revokeObjectURL(preview); preview = ""; if (prevEl) { prevEl.remove(); prevEl = null; } }
    function reset() {
      input.value = ""; nameEl.textContent = "Aucun fichier choisi"; hidden.value = ""; clearPreview(); setMsg("idle", "");
      if (rmBtn) { rmBtn.remove(); rmBtn = null; }
    }
    input.addEventListener("change", function () {
      var f = input.files && input.files[0];
      if (!f) return reset();
      var ext = TYPES[f.type];
      if (!ext) { input.value = ""; setMsg("error", "Format non pris en charge (PNG, JPEG, WebP ou GIF)."); return; }
      if (f.size > MAX) { input.value = ""; setMsg("error", "Image trop lourde (5 Mo maximum)."); return; }
      if (!base || !key) { setMsg("error", "Envoi d’images indisponible."); return; }
      nameEl.textContent = f.name;
      if (!rmBtn) { rmBtn = el("button", "btn ac-btn-danger", { type: "button" }); rmBtn.textContent = "Retirer"; rmBtn.addEventListener("click", reset); file.appendChild(rmBtn); }
      clearPreview(); hidden.value = "";
      setMsg("uploading", "Envoi de la capture…", " Attends la fin avant d’envoyer le rapport.");
      var name = uuid() + "." + ext;
      upload(base, key, "bug-screenshots", name, f).then(function () {
        hidden.value = name; preview = URL.createObjectURL(f);
        prevEl = el("img", "ac-shot-preview", { alt: "Aperçu de la capture jointe", src: preview });
        setMsg("done", "Capture jointe.");
      }).catch(function () { input.value = ""; setMsg("error", "Échec de l’envoi de la capture. Réessaie ou envoie le rapport sans image."); });
    });
  });

  $$("[data-evidence-input]").forEach(function (root) {
    var base = origin(root.getAttribute("data-sb-url")), key = (root.getAttribute("data-sb-key") || "").trim();
    var hidden = $("input[name=evidence_paths]", root), input = $("input[type=file]", root), nameEl = $(".ac-file-name", root);
    var items = [], busy = false, msgEl = null, listEl = null, MAX_FILES = 5;
    function sync() {
      hidden.value = items.map(function (i) { return i.path; }).join(",");
      nameEl.textContent = items.length ? items.length + " fichier(s)" : "Aucun fichier choisi";
      if (listEl) { listEl.remove(); listEl = null; }
      if (items.length) {
        listEl = el("ul", "ac-evidence-list");
        items.forEach(function (i) {
          var li = el("li"), s = el("span", "ac-file-name"), b = el("button", "btn ac-btn-danger", { type: "button" });
          s.textContent = i.label; b.textContent = "Retirer";
          b.addEventListener("click", function () { items = items.filter(function (x) { return x.path !== i.path; }); sync(); });
          li.appendChild(s); li.appendChild(b); listEl.appendChild(li);
        });
        root.appendChild(listEl);
      }
      if (msgEl) root.appendChild(msgEl);
    }
    function setMsg(t, extra) {
      if (!t) { if (msgEl) { msgEl.remove(); msgEl = null; } return; }
      if (!msgEl) { msgEl = el("small", "ac-shot-msg", { role: "status" }); root.appendChild(msgEl); }
      msgEl.textContent = t + (extra || "");
    }
    input.addEventListener("change", function () {
      var files = Array.prototype.slice.call(input.files || []);
      input.value = "";
      if (!files.length) return;
      if (items.length + files.length > MAX_FILES) return setMsg(MAX_FILES + " captures maximum.");
      if (!base || !key) return setMsg("Envoi d’images indisponible.");
      busy = true; setMsg("Envoi en cours…", " Attends la fin avant d’envoyer.");
      var added = [], error = "";
      files.reduce(function (p, f) {
        return p.then(function () {
          var ext = TYPES[f.type];
          if (!ext) { error = "Format non pris en charge (PNG, JPEG, WebP ou GIF)."; return; }
          if (f.size > MAX) { error = "Image trop lourde (5 Mo maximum)."; return; }
          var name = uuid() + "." + ext;
          return upload(base, key, "ban-evidence", name, f).then(function () { added.push({ path: name, label: f.name }); }).catch(function () { error = "Échec de l’envoi d’une capture."; });
        });
      }, Promise.resolve()).then(function () {
        items = items.concat(added); busy = false; sync();
        setMsg(error || (added.length ? added.length + " capture(s) jointe(s)." : ""));
      });
    });
  });
})();
