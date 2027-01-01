/* Skript Draft 3.0 — JS vanilla : reproduit les composants interactifs de la version Next.js 2.9.
   Non encore portés : Select, ScreenshotInput, EvidenceInput (voir README / suivi de migration). */
(function () {
  "use strict";
  var $ = function (s, r) { return (r || document).querySelector(s); };
  var $$ = function (s, r) { return Array.prototype.slice.call((r || document).querySelectorAll(s)); };
  function el(tag, cls, attrs) {
    var e = document.createElement(tag);
    if (cls) e.className = cls;
    if (attrs) for (var k in attrs) e.setAttribute(k, attrs[k]);
    return e;
  }
  function store(get, key, val) {
    try { if (get) return localStorage.getItem(key); localStorage.setItem(key, val); } catch (e) { /* stockage indisponible */ }
    return null;
  }

  /* ---------- AuthHashHandler ---------- */
  (function () {
    var h = window.location.hash;
    if (h.indexOf("access_token=") !== -1 && h.indexOf("type=recovery") !== -1 && window.location.pathname !== "/reset-password") {
      window.location.replace("/reset-password" + h);
    }
  })();

  /* ---------- AnnouncementBar (skript-ann-dismissed) ---------- */
  (function () {
    var bar = $("[data-ann]");
    if (!bar) return;
    var dismissed = [];
    try { dismissed = JSON.parse(store(true, "skript-ann-dismissed") || "[]"); } catch (e) { dismissed = []; }
    function refresh() { if (!$$(".ann", bar).length) bar.remove(); }
    $$(".ann", bar).forEach(function (a) {
      if (a.getAttribute("data-ann-level") !== "high" && dismissed.indexOf(a.getAttribute("data-ann-id")) !== -1) a.remove();
    });
    refresh();
    bar.addEventListener("click", function (e) {
      var b = e.target.closest(".ann-x");
      if (!b) return;
      var a = b.closest(".ann");
      dismissed = dismissed.concat([a.getAttribute("data-ann-id")]).slice(-50);
      store(false, "skript-ann-dismissed", JSON.stringify(dismissed));
      a.remove();
      refresh();
    });
  })();

  /* ---------- ThemeSwitch (skript-mode) ---------- */
  $$("[data-theme-switch]").forEach(function (root) {
    function sync() {
      var m = document.documentElement.dataset.mode || "light";
      $$("button.seg", root).forEach(function (b) { b.classList.toggle("on", b.getAttribute("data-mode") === m); });
    }
    root.addEventListener("click", function (e) {
      var b = e.target.closest("button.seg");
      if (!b) return;
      var m = b.getAttribute("data-mode");
      document.documentElement.dataset.mode = m;
      store(false, "skript-mode", m);
      sync();
    });
    sync();
  });

  /* ---------- Notice flottante (TabBar) ---------- */
  var tabNotice = { text: null, node: null, a: 0, b: 0 };
  function showTabNotice(text) {
    if (tabNotice.text === text) return;
    clearTimeout(tabNotice.a); clearTimeout(tabNotice.b);
    if (tabNotice.node) tabNotice.node.remove();
    var n = el("span", "rb-notice", { role: "status" });
    n.textContent = "🔒 " + text;
    document.body.appendChild(n);
    tabNotice.text = text; tabNotice.node = n;
    tabNotice.a = setTimeout(function () { n.classList.add("leaving"); }, 4200);
    tabNotice.b = setTimeout(function () { n.remove(); tabNotice.text = null; tabNotice.node = null; }, 4500);
  }

  /* ---------- TabBar : pastille glissante ---------- */
  $$("[data-tabbar]").forEach(function (nav) {
    var pill = $(".rb-pill", nav);
    var inTopbar = !!nav.closest(".rb-tab-host");
    var key = "skript-pill:" + (nav.getAttribute("aria-label") || "");
    function apply(x, w, anim) {
      pill.style.width = w + "px";
      pill.style.opacity = w ? "1" : "0";
      pill.style.transform = "translateX(" + (x - 3) + "px)";
      pill.style.transition = anim ? "" : "none";
    }
    function current() {
      var a = $(".rb-tab.on", nav);
      if (a && nav.scrollWidth > nav.clientWidth) nav.scrollLeft = a.offsetLeft - (nav.clientWidth - a.offsetWidth) / 2;
      return a ? { x: a.offsetLeft, w: a.offsetWidth } : { x: 0, w: 0 };
    }
    // Navigation entre pages (rechargement complet) : on repart de l'ancienne position pour que la pastille glisse comme dans l'appli
    var prev = null;
    try {
      var raw = sessionStorage.getItem(key);
      var sameSection = inTopbar;
      if (!inTopbar && document.referrer) {
        var r = new URL(document.referrer);
        sameSection = r.origin === location.origin && r.pathname.split("/")[1] === location.pathname.split("/")[1];
      }
      if (raw && sameSection) prev = JSON.parse(raw);
    } catch (e) { prev = null; }
    var cur = current();
    if (prev && prev.w && cur.w && (prev.x !== cur.x || prev.w !== cur.w)) {
      apply(prev.x, prev.w, false);
      void pill.offsetWidth;
      requestAnimationFrame(function () { requestAnimationFrame(function () { apply(cur.x, cur.w, true); }); });
    } else {
      apply(cur.x, cur.w, false);
      requestAnimationFrame(function () { pill.style.transition = ""; });
    }
    try { sessionStorage.setItem(key, JSON.stringify(cur)); } catch (e) { /* ignore */ }
    window.addEventListener("resize", function () { var c = current(); apply(c.x, c.w, false); });
    if (document.fonts && document.fonts.ready) document.fonts.ready.then(function () { var c = current(); apply(c.x, c.w, false); try { sessionStorage.setItem(key, JSON.stringify(c)); } catch (e) { /* ignore */ } });
    nav.addEventListener("click", function (e) {
      var b = e.target.closest("button.rb-tab.is-disabled");
      if (b) showTabNotice(b.getAttribute("data-notice") || "Indisponible pour le moment.");
    });
  });

  /* ---------- Menu « Applications » (bureau) ---------- */
  (function () {
    var tbtn = $("[data-apps-toggle]"), menu = $("[data-apps-menu]");
    if (!tbtn || !menu) return;
    var isOpen = false, closeTimer = 0;
    var reduce = window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    /* ouverture et fermeture en glissement + fondu (la fermeture attend la fin de l'animation avant de masquer le menu) */
    function setMenu(v) {
      if (v === isOpen) return;
      isOpen = v;
      clearTimeout(closeTimer);
      tbtn.setAttribute("aria-expanded", String(v));
      tbtn.classList.toggle("menu-open", v);
      if (v) { menu.classList.remove("closing"); menu.hidden = false; return; }
      if (reduce) { menu.hidden = true; return; }
      menu.classList.add("closing");
      closeTimer = setTimeout(function () { menu.hidden = true; menu.classList.remove("closing"); }, 190);
    }
    tbtn.addEventListener("click", function (e) { e.stopPropagation(); setMenu(!isOpen); });
    document.addEventListener("click", function (e) { if (isOpen && !menu.contains(e.target) && !tbtn.contains(e.target)) setMenu(false); });
    document.addEventListener("keydown", function (e) { if (e.key === "Escape" && isOpen) { setMenu(false); tbtn.focus(); } });
    menu.addEventListener("click", function (e) { if (e.target.closest("a")) setMenu(false); });
  })();

  /* ---------- MobileNav ---------- */
  $$("[data-mnav]").forEach(function (root) {
    var items = [], actions = [];
    try { items = JSON.parse(root.getAttribute("data-items") || "[]"); actions = JSON.parse(root.getAttribute("data-actions") || "[]"); } catch (e) { /* ignore */ }
    var btn = $(".mnav-btn", root);
    var open = false, mounted = false, closing = false, closeTimer = 0, noticeText = "", noticeA = 0, noticeB = 0;
    var backdrop = null, panel = null, noticeEl = null;
    var path = location.pathname;
    var OPEN_ICON = "M6 6l12 12M18 6L6 18", CLOSED_ICON = "M4 7h16M4 12h16M4 17h16";

    function isActive(i) {
      if ((i.prefixes || []).some(function (p) { return path.indexOf(p) === 0; })) return true;
      return i.exact ? path === i.href : path === i.href || path.indexOf(i.href + "/") === 0;
    }
    function setNotice(t) {
      if (t === noticeText) return;
      clearTimeout(noticeA); clearTimeout(noticeB);
      noticeText = t;
      renderNotice(false);
      if (!t) return;
      noticeA = setTimeout(function () { renderNotice(true); }, 4200);
      noticeB = setTimeout(function () { noticeText = ""; renderNotice(false); }, 4500);
    }
    function renderNotice(leaving) {
      if (!panel) return;
      if (noticeEl) { noticeEl.remove(); noticeEl = null; }
      if (!noticeText) return;
      noticeEl = el("p", "mnav-notice" + (leaving ? " leaving" : ""), { role: "status" });
      noticeEl.textContent = "🔒 " + noticeText;
      panel.insertBefore(noticeEl, $(".mnav-actions", panel));
    }
    function build() {
      backdrop = el("div", "mnav-backdrop");
      backdrop.addEventListener("click", function () { setOpen(false); });
      panel = el("div", "mnav-panel", { id: "mnav-panel", role: "dialog", "aria-label": "Navigation principale" });
      var nav = el("nav"), ul = el("ul", "mnav-list");
      items.forEach(function (i, idx) {
        var li = el("li"); li.style.setProperty("--i", idx);
        if (i.disabled) {
          var b = el("button", "mnav-link is-disabled", { type: "button", "aria-disabled": "true" });
          b.appendChild(document.createTextNode(i.label + " "));
          b.appendChild(el("span", "rb-dot-inline", { "aria-hidden": "true" }));
          b.addEventListener("click", function () { setNotice(i.notice || "Indisponible pour le moment."); });
          li.appendChild(b);
        } else if (i.children && i.children.length) {
          /* « Applications » : liste dépliable de toutes les applications, groupées par catégorie */
          li.className = "mnav-group" + (isActive(i) ? " open" : "");
          var tg = el("button", "mnav-link" + (isActive(i) ? " on" : ""), { type: "button", "aria-expanded": String(isActive(i)) });
          tg.appendChild(document.createTextNode(i.label));
          var caret = el("span", "mnav-caret", { "aria-hidden": "true" }); caret.textContent = "▾"; tg.appendChild(caret);
          tg.addEventListener("click", function () { var o = li.classList.toggle("open"); tg.setAttribute("aria-expanded", String(o)); });
          li.appendChild(tg);
          var sub = el("ul", "mnav-sub");
          var all = el("li"); var allA = el("a", "", { href: i.href }); allA.textContent = "Toutes les applications →"; all.appendChild(allA); sub.appendChild(all);
          var lastCat = "";
          i.children.forEach(function (c) {
            if (c.cat !== lastCat) { lastCat = c.cat; var h = el("li", "mnav-sub-cat"); h.textContent = c.cat; sub.appendChild(h); }
            var cl = el("li"); var ca = el("a", "", { href: c.href });
            var im = el("img", "", { src: c.icon, alt: "", width: "26", height: "26", loading: "lazy" });
            ca.appendChild(im); ca.appendChild(document.createTextNode(c.label));
            if (c.badge || c.soon) { var sm = el("small"); sm.textContent = c.badge || "Bientôt"; if (c.badge) sm.className = "mnav-beta"; ca.appendChild(sm); }
            cl.appendChild(ca); sub.appendChild(cl);
          });
          li.appendChild(sub);
        } else {
          var a = el("a", "mnav-link" + (isActive(i) ? " on" : ""), { href: i.href });
          if (isActive(i)) a.setAttribute("aria-current", "page");
          a.textContent = i.label;
          li.appendChild(a);
        }
        ul.appendChild(li);
      });
      nav.appendChild(ul); panel.appendChild(nav);
      var act = el("div", "mnav-actions"); act.style.setProperty("--i", items.length);
      actions.forEach(function (a) {
        if (a.locked) {
          var s = el("span", "top-btn mnav-action is-locked", { "aria-disabled": "true" }); s.textContent = a.label; act.appendChild(s);
        } else {
          var l = el("a", "top-btn mnav-action" + (a.kind === "primary" ? " ai-top-btn" : "") + (a.kind === "admin" ? " admin-flow" : ""), { href: a.href });
          l.textContent = a.label; act.appendChild(l);
        }
      });
      panel.appendChild(act);
      document.body.appendChild(backdrop); document.body.appendChild(panel);
      renderNotice(false);
    }
    function destroy() { if (backdrop) backdrop.remove(); if (panel) panel.remove(); backdrop = panel = noticeEl = null; mounted = false; closing = false; }
    function onKey(e) { if (e.key === "Escape") setOpen(false); }
    function setOpen(v) {
      if (v === open) return;
      open = v;
      btn.setAttribute("aria-expanded", String(open));
      $("path", btn).setAttribute("d", open ? OPEN_ICON : CLOSED_ICON);
      if (open) {
        clearTimeout(closeTimer);
        if (!mounted) { build(); mounted = true; }
        closing = false;
        backdrop.classList.remove("closing"); panel.classList.remove("closing");
        document.addEventListener("keydown", onKey);
        document.body.style.overflow = "hidden";
      } else {
        document.removeEventListener("keydown", onKey);
        document.body.style.overflow = "";
        if (!mounted) return;
        closing = true;
        backdrop.classList.add("closing"); panel.classList.add("closing");
        closeTimer = setTimeout(destroy, 240);
      }
    }
    btn.addEventListener("click", function () { setOpen(!open); });
  });

  /* ---------- retour arrière (bfcache) : un lien de vote visiteur ne doit pas rester « activé » ---------- */
  window.addEventListener("pageshow", function () {
    var a = document.activeElement;
    if (a && a.classList && a.classList.contains("is-guest")) a.blur();
  });

  /* ---------- <details data-anim-details> : ouverture et fermeture en glissement + fondu ---------- */
  $$("details[data-anim-details]").forEach(function (d) {
    var sum = $(":scope > summary", d);
    if (!sum) return;
    var body = el("div", "d-body");
    Array.prototype.slice.call(d.childNodes).forEach(function (n) { if (n !== sum) body.appendChild(n); });
    d.appendChild(body);
    var anim = null, closing = false;
    var reduce = window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    function done() { anim = null; closing = false; body.style.overflow = ""; }
    function play(from, to, ms, easing, end) {
      if (anim) { anim.onfinish = anim.oncancel = null; anim.cancel(); }
      body.style.overflow = "hidden"; /* rogné seulement pendant l'animation : les listes déroulantes internes ne sont jamais coupées */
      anim = body.animate([from, to], { duration: ms, easing: easing });
      anim.onfinish = function () { done(); if (end) end(); };
      anim.oncancel = function () { body.style.overflow = ""; };
    }
    var HIDDEN = { height: "0px", opacity: 0, transform: "translateY(-10px)" };
    sum.addEventListener("click", function (e) {
      e.preventDefault();
      if (reduce || !body.animate) { d.open = !d.open; return; }
      if (!d.open || closing) {
        /* ouverture (ou réouverture pendant une fermeture) */
        var wasClosing = closing; closing = false;
        var startH = wasClosing ? body.offsetHeight : 0;
        var startO = wasClosing ? parseFloat(getComputedStyle(body).opacity) || 0 : 0;
        d.open = true;
        var h = body.scrollHeight;
        play({ height: startH + "px", opacity: startO, transform: wasClosing ? "none" : HIDDEN.transform }, { height: h + "px", opacity: 1, transform: "none" }, 340, "cubic-bezier(0.22, 0.8, 0.28, 1)");
      } else {
        closing = true;
        var h2 = body.offsetHeight;
        play({ height: h2 + "px", opacity: 1, transform: "none" }, HIDDEN, 240, "cubic-bezier(0.4, 0, 0.8, 0.4)", function () { d.open = false; });
      }
    });
  });

  /* ---------- FAQ de l'application : même recherche (globale et par catégorie) que dans Skript Draft ---------- */
  $$("[data-faq]").forEach(function (root) {
    function norm(t) { return String(t || "").normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/\u2019/g, "'").toLowerCase(); }
    var cats = $$("details.faq-cat", root);
    var globalBox = $('[data-faq-search="all"]', root);
    var globalNone = $('[data-faq-none="all"]', root);
    function title(d) { return $(":scope > summary", d).textContent; }
    function filter(list, query) {
      var words = norm(query).split(/\s+/).filter(Boolean), total = 0;
      list.forEach(function (cat) {
        var inCat = 0;
        $$("details.faq-sub", cat).forEach(function (sub) {
          var inSub = 0;
          $$("details.faq-q", sub).forEach(function (q) {
            var text = norm(title(cat) + " " + title(sub) + " " + q.textContent);
            var show = words.every(function (w) { return text.indexOf(w) >= 0; });
            q.hidden = !show;
            if (show) inSub++;
          });
          sub.hidden = !inSub;
          if (words.length) sub.open = inSub > 0;
          inCat += inSub;
        });
        if (words.length && inCat) cat.open = true;
        total += inCat;
      });
      return total;
    }
    globalBox.addEventListener("input", function () {
      cats.forEach(function (cat) {
        var local = $('[data-faq-search="cat"]', cat);
        local.value = ""; local.hidden = !!globalBox.value;
        $('[data-faq-none="cat"]', cat).hidden = true;
      });
      globalNone.hidden = filter(cats, globalBox.value) > 0;
      cats.forEach(function (cat) {
        cat.hidden = !!globalBox.value && !$$("details.faq-q", cat).some(function (q) { return !q.hidden; });
        if (!globalBox.value) [cat].concat($$("details", cat)).forEach(function (d) { d.open = false; });
      });
    });
    cats.forEach(function (cat) {
      var local = $('[data-faq-search="cat"]', cat);
      local.addEventListener("input", function () {
        $('[data-faq-none="cat"]', cat).hidden = filter([cat], local.value) > 0;
        if (!local.value) $$("details.faq-sub, details.faq-q", cat).forEach(function (d) { d.open = false; });
      });
    });
  });

  /* ---------- Téléchargements (panel admin) : menus déroulants et graphique ---------- */
  $$("[data-dl-stats]").forEach(function (root) {
    var data = JSON.parse(root.getAttribute("data-dl-stats"));
    var choice = { period: "24h", app: "", os: "", kind: "" };
    var box = $("[data-dl-chart]", root);

    function wanted(key) {
      var p = key.split("|");
      return (!choice.app || p[0] === choice.app) && (!choice.os || p[1] === choice.os) && (!choice.kind || p[2] === choice.kind);
    }
    function svg(tag, attrs, text) {
      var n = document.createElementNS("http://www.w3.org/2000/svg", tag);
      Object.keys(attrs).forEach(function (k) { n.setAttribute(k, attrs[k]); });
      if (text !== undefined) n.textContent = text;
      return n;
    }
    function draw() {
      var period = data.periods[choice.period];
      var values = period.labels.map(function () { return 0; });
      Object.keys(period.series).filter(wanted).forEach(function (k) { period.series[k].forEach(function (n, i) { values[i] += n; }); });
      var total = Object.keys(data.totals).filter(wanted).reduce(function (sum, k) { return sum + data.totals[k]; }, 0);
      var inPeriod = values.reduce(function (a, b) { return a + b; }, 0);
      $("[data-dl-total]", root).textContent = total.toLocaleString("fr-FR");
      $("[data-dl-period]", root).textContent = inPeriod.toLocaleString("fr-FR");
      // largeur réelle : le texte garde sa taille, sur téléphone comme sur grand écran
      var W = Math.max(280, box.clientWidth), H = 240, left = 34, bottom = 24, top = 18;
      var max = Math.max(4, Math.ceil(Math.max.apply(null, values) / 4) * 4);
      var chart = svg("svg", { width: W, height: H, viewBox: "0 0 " + W + " " + H });
      for (var g = 0; g <= 4; g++) {
        var y = top + (H - top - bottom) * (1 - g / 4);
        chart.appendChild(svg("line", { x1: left, x2: W, y1: y, y2: y, class: "dl-grid" }));
        chart.appendChild(svg("text", { x: left - 6, y: y + 4, "text-anchor": "end" }, String(max * g / 4)));
      }
      var step = (W - left) / values.length, every = Math.ceil(46 / step);
      values.forEach(function (v, i) {
        var h = (H - top - bottom) * v / max, x = left + step * i + step * 0.18;
        var bar = svg("rect", { x: x, y: H - bottom - h, width: step * 0.64, height: h, rx: 4, class: "dl-bar" });
        bar.appendChild(svg("title", {}, period.labels[i] + " : " + v));
        chart.appendChild(bar);
        if (v) chart.appendChild(svg("text", { x: x + step * 0.32, y: H - bottom - h - 5, "text-anchor": "middle", class: "dl-value" }, String(v)));
        if ((values.length - 1 - i) % every === 0) chart.appendChild(svg("text", { x: x + step * 0.32, y: H - 6, "text-anchor": "middle" }, period.labels[i]));
      });
      box.replaceChildren(chart);
      box.setAttribute("aria-label", "Téléchargements sur la période : " + inPeriod + ". " + period.labels.map(function (l, i) { return l + " " + values[i]; }).join(", "));
    }

    var menus = $$("[data-dd]", root);
    function close(dd) { dd.classList.remove("open"); $(".dd-btn", dd).setAttribute("aria-expanded", "false"); }
    menus.forEach(function (dd) {
      var button = $(".dd-btn", dd), items = $$("[data-value]", dd);
      function open() {
        menus.forEach(close);
        dd.classList.add("open");
        button.setAttribute("aria-expanded", "true");
        (items.filter(function (i) { return i.getAttribute("aria-selected") === "true"; })[0] || items[0]).focus({ preventScroll: true });
      }
      function pick(item) {
        items.forEach(function (i) { i.setAttribute("aria-selected", String(i === item)); });
        $("span", button).textContent = item.textContent;
        choice[dd.getAttribute("data-dd")] = item.getAttribute("data-value");
        close(dd);
        button.focus();
        draw();
      }
      button.addEventListener("click", function () { if (dd.classList.contains("open")) close(dd); else open(); });
      items.forEach(function (item, n) {
        item.addEventListener("click", function () { pick(item); });
        item.addEventListener("keydown", function (e) {
          if (e.key === "Enter" || e.key === " ") { e.preventDefault(); pick(item); }
          else if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); items[(n + (e.key === "ArrowDown" ? 1 : items.length - 1)) % items.length].focus(); }
        });
      });
      dd.addEventListener("keydown", function (e) { if (e.key === "Escape") { close(dd); button.focus(); } });
      dd.addEventListener("focusout", function (e) { if (e.relatedTarget && !dd.contains(e.relatedTarget)) close(dd); });
    });
    document.addEventListener("click", function (e) { menus.forEach(function (dd) { if (!dd.contains(e.target)) close(dd); }); });
    window.addEventListener("resize", draw);
    draw();
  });

  /* ---------- Gallery (lightbox) ---------- */
  $$("[data-gallery]").forEach(function (root) {
    var buttons = $$("button.shot", root);
    var shots = buttons.map(function (b) { return { src: b.getAttribute("data-src"), alt: b.getAttribute("data-alt"), caption: b.getAttribute("data-caption") }; });
    var n = shots.length, st = null, box = null, stage = null, cap = null, timer = 0;
    function close() {
      st = null; clearTimeout(timer);
      if (box) box.remove(); box = null;
      document.removeEventListener("keydown", onKey);
      document.body.style.overflow = "";
    }
    function paint() {
      var cur = shots[st.i];
      box.setAttribute("aria-label", cur.caption);
      stage.innerHTML = "";
      if (st.prev !== null) {
        var o = el("img", "lb-img " + (st.dir > 0 ? "out-left" : "out-right"), { src: shots[st.prev].src, alt: "", "aria-hidden": "true" });
        stage.appendChild(o);
      }
      var m = el("img", "lb-img" + (st.moved ? (st.dir > 0 ? " in-right" : " in-left") : ""), { src: cur.src, alt: cur.alt });
      stage.appendChild(m);
      var fig = stage.parentNode;
      if (cap) cap.remove();
      cap = el("figcaption");
      cap.appendChild(document.createTextNode(cur.caption + " "));
      var sp = el("span", "muted"); sp.textContent = (st.i + 1) + " / " + n; cap.appendChild(sp);
      fig.appendChild(cap);
      clearTimeout(timer);
      if (st.prev !== null) timer = setTimeout(function () { st.prev = null; var out = $(".lb-img.out-left, .lb-img.out-right", stage); if (out) out.remove(); }, 480);
    }
    function step(d) { st = { i: (st.i + d + n) % n, prev: st.i, dir: d, moved: true }; paint(); }
    function onKey(e) {
      if (e.key === "Escape") close();
      if (e.key === "ArrowRight") step(1);
      if (e.key === "ArrowLeft") step(-1);
    }
    function openAt(i) {
      st = { i: i, prev: null, dir: 1, moved: false };
      box = el("div", "lightbox", { role: "dialog", "aria-modal": "true" });
      box.addEventListener("click", close);
      var fig = el("figure"); fig.addEventListener("click", function (e) { e.stopPropagation(); });
      stage = el("div", "lb-stage"); fig.appendChild(stage); box.appendChild(fig);
      function mk(cls, label, txt, fn) { var b = el("button", "lb-btn " + cls, { type: "button", "aria-label": label }); b.textContent = txt; b.addEventListener("click", function (e) { e.stopPropagation(); fn(); }); box.appendChild(b); }
      if (n > 1) mk("prev", "Précédente", "‹", function () { step(-1); });
      if (n > 1) mk("next", "Suivante", "›", function () { step(1); });
      mk("close", "Fermer", "×", close);
      root.parentNode.insertBefore(box, root.nextSibling);
      cap = null; paint();
      document.addEventListener("keydown", onKey);
      document.body.style.overflow = "hidden";
    }
    buttons.forEach(function (b, i) { b.addEventListener("click", function () { openAt(i); }); });
  });

  /* ---------- Accordéons : ChangelogList (versions) et LatestNotes (catégories) ---------- */
  function setCat(c, open) { c.classList.toggle("open", open); $(".cat-head", c).setAttribute("aria-expanded", String(open)); $(":scope > .acc", c).inert = !open; }
  function setVer(a, open) { a.classList.toggle("open", open); $(".cl-head", a).setAttribute("aria-expanded", String(open)); $(":scope > .acc", a).inert = !open; }
  $$("[data-acc-tools]").forEach(function (tools) {
    var root = tools.nextElementSibling;
    if (!root || !root.hasAttribute("data-acc-root")) return;
    var btn = $("[data-toggle-all]", tools);
    var versions = tools.getAttribute("data-acc-tools") === "versions";
    var arts = versions ? $$(":scope > article[data-v]", root) : [];
    var cats = $$("section.cat[data-cat]", root);
    function allOpen() { return cats.every(function (c) { return c.classList.contains("open"); }) && arts.every(function (a) { return a.classList.contains("open"); }); }
    function label() { btn.textContent = allOpen() ? "Tout replier" : "Tout déplier"; }
    btn.addEventListener("click", function () {
      var target = !allOpen();
      cats.forEach(function (c) { setCat(c, target); });
      arts.forEach(function (a) { setVer(a, target); });
      label();
    });
    root.addEventListener("click", function (e) {
      var ch = e.target.closest(".cat-head");
      if (ch && root.contains(ch)) { var c = ch.closest("section.cat"); setCat(c, !c.classList.contains("open")); label(); return; }
      var vh = e.target.closest(".cl-head");
      if (vh && versions) {
        var a = vh.closest("article[data-v]"), was = a.classList.contains("open");
        if (!was) $$("section.cat", a).forEach(function (c) { setCat(c, true); }); // on rouvre aussi ses catégories
        setVer(a, !was); label();
      }
    });
    label();
  });

  /* ---------- Collapsible ---------- */
  $$("[data-collapsible]").forEach(function (root) {
    var btn = $(".ac-coll-btn", root), box = $(".ac-collapse", root);
    var label = root.getAttribute("data-label") || "Lire la suite", closeLabel = root.getAttribute("data-close-label") || "Réduire";
    btn.addEventListener("click", function () {
      var open = btn.getAttribute("aria-expanded") !== "true";
      btn.setAttribute("aria-expanded", String(open));
      box.classList.toggle("open", open);
      box.setAttribute("aria-hidden", String(!open));
      btn.firstChild.nodeValue = open ? closeLabel : label;
    });
  });

  /* ---------- Flash (notifications flottantes) ---------- */
  $$("template[data-flash]").forEach(function (t) {
    var ok = (t.getAttribute("data-ok") || "").slice(0, 300), err = (t.getAttribute("data-error") || "").slice(0, 300);
    if (!ok && !err) return;
    var wrap = el("div", "ac-toasts");
    function toast(cls, role, text) {
      var d = el("div", "ac-toast " + cls, { role: role });
      var s = el("span"); s.textContent = text;
      var b = el("button", "", { type: "button", "aria-label": "Fermer" }); b.textContent = "×";
      b.addEventListener("click", function () { wrap.remove(); });
      d.appendChild(s); d.appendChild(b); wrap.appendChild(d);
    }
    if (ok) toast("ok", "status", ok);
    if (err) toast("err", "alert", err);
    document.body.appendChild(wrap);
    setTimeout(function () { wrap.remove(); }, err ? 12000 : 7000);
  });

  /* ---------- PasswordInput ---------- */
  var RULES = [
    ["len", "8 caractères minimum", function (p) { return p.length >= 8; }],
    ["upper", "Une majuscule", function (p) { return /\p{Lu}/u.test(p); }],
    ["lower", "Une minuscule", function (p) { return /\p{Ll}/u.test(p); }],
    ["digit", "Un chiffre", function (p) { return /\d/.test(p); }],
    ["special", "Un caractère spécial (ex. ! ? # @ $ %)", function (p) { return /[^\p{L}\p{N}\s]/u.test(p); }]
  ];
  $$("[data-pw]").forEach(function (root) {
    var input = $("input", root), btn = $(".ac-pw-btn", root), rules = $(".ac-rules", root.parentNode);
    var EYE = btn.innerHTML, OFF = '<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M17.94 17.94A10.07 10.07 0 0 1 12 20c-7 0-11-8-11-8a18.45 18.45 0 0 1 5.06-5.94M9.9 4.24A9.12 9.12 0 0 1 12 4c7 0 11 8 11 8a18.5 18.5 0 0 1-2.16 3.19m-6.72-1.07a3 3 0 1 1-4.24-4.24"></path><path d="M1 1l22 22"></path></svg>';
    btn.addEventListener("click", function () {
      var shown = input.type === "password";
      input.type = shown ? "text" : "password";
      var l = shown ? "Masquer le mot de passe" : "Afficher le mot de passe";
      btn.setAttribute("aria-label", l); btn.setAttribute("title", l); btn.setAttribute("aria-pressed", String(shown));
      btn.innerHTML = shown ? OFF : EYE;
    });
    function paintRules() {
      if (!rules) return;
      $$("li", rules).forEach(function (li, i) {
        var ok = RULES[i][2](input.value);
        li.className = ok ? "ok" : "";
        li.firstChild.textContent = ok ? "✓" : "•";
      });
    }
    input.addEventListener("input", paintRules);
  });

  /* ---------- BetaDownloadLink (fenêtre d'avertissement) ---------- */
  $$("a[data-beta-dl]").forEach(function (a) {
    a.addEventListener("click", function (e) {
      e.preventDefault();
      var href = a.getAttribute("href");
      var back = el("div", "ac-modal-backdrop");
      var modal = el("div", "ac-modal", { role: "alertdialog", "aria-modal": "true", "aria-labelledby": "beta-warn-title" });
      modal.addEventListener("click", function (ev) { ev.stopPropagation(); });
      var h = el("h3", "", { id: "beta-warn-title" }); h.textContent = "⚠️ Version bêta – Avertissement";
      var p = el("p", "ac-modal-text"); p.textContent = "Cette version est en cours de développement et peut présenter des instabilités. L’utilisation de ce logiciel se fait à vos propres risques : Skript Apps décline toute responsabilité en cas d’altération ou de perte de données. Nous vous recommandons d’effectuer une sauvegarde préalable de vos fichiers.";
      var act = el("div", "ac-modal-actions");
      var cancel = el("button", "btn", { type: "button" }); cancel.textContent = "Annuler";
      var go = el("a", "btn btn-primary", { href: href, rel: "noopener noreferrer" }); go.textContent = "Télécharger quand même";
      function close() { back.remove(); document.removeEventListener("keydown", onKey); document.body.style.overflow = ""; }
      function onKey(ev) { if (ev.key === "Escape") close(); }
      cancel.addEventListener("click", close); go.addEventListener("click", close); back.addEventListener("click", close);
      act.appendChild(cancel); act.appendChild(go);
      modal.appendChild(h); modal.appendChild(p); modal.appendChild(act); back.appendChild(modal);
      document.body.appendChild(back);
      document.addEventListener("keydown", onKey);
      document.body.style.overflow = "hidden";
      cancel.focus();
    });
  });

  /* ---------- RecoveryBridge ---------- */
  $$("[data-recovery]").forEach(function (p) {
    var params = new URLSearchParams(window.location.hash.replace(/^#/, ""));
    var access = params.get("access_token"), refresh = params.get("refresh_token");
    var expires = Number(params.get("expires_in") || "3600");
    if (!access || !refresh) { p.textContent = "Lien invalide ou expiré."; return; }
    fetch("/api/auth/session", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ access_token: access, refresh_token: refresh, expires_in: expires }) })
      .then(function (r) { if (r.ok) window.location.replace("/reset-password"); else p.textContent = "Lien expiré ou déjà utilisé. Redemande un e-mail de réinitialisation."; })
      .catch(function () { p.textContent = "Erreur réseau. Réessaie."; });
  });
})();

// Ouverture et fermeture en glissement + fondu des blocs <details class="ac-anim">
document.addEventListener('click', (e) => {
  const summary = e.target.closest('details.ac-anim > summary');
  if (!summary || matchMedia('(prefers-reduced-motion: reduce)').matches) return;
  e.preventDefault();
  const box = summary.parentElement, body = summary.nextElementSibling;
  if (box.dataset.busy) return;
  const opening = !box.open;
  if (opening) box.open = true;
  const full = body.offsetHeight + 'px';
  const closed = { height: '0px', opacity: 0, transform: 'translateY(-10px)' };
  const shown = { height: full, opacity: 1, transform: 'none' };
  box.dataset.busy = '1';
  body.style.overflow = 'hidden';
  body.animate(opening ? [closed, shown] : [shown, closed], { duration: 260, easing: 'cubic-bezier(.22,.8,.28,1)' }).onfinish = () => {
    if (!opening) box.open = false;
    body.style.overflow = '';
    delete box.dataset.busy;
  };
});



/* ---------- Admin > Restrictions : une recherche par application, limitée à ses fonctionnalités ---------- */
(function () {
  var form = document.querySelector("form[data-locks]");
  if (!form) return;
  var $$ = function (s, r) { return Array.prototype.slice.call(r.querySelectorAll(s)); };
  var norm = function (s) { return (s || "").normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/’/g, "'").toLowerCase(); };
  function recount() {
    $$("details.lock-cat", form).forEach(function (b) {
      var n = $$("input[name]:checked", b).length;
      b.classList.toggle("has-on", n > 0);
      $$(".lock-cat-n", b)[0].textContent = n ? n + " bloquée" + (n > 1 ? "s" : "") : "";
    });
  }
  $$("[data-app-feats]", form).forEach(function (zone) {
    var search = zone.querySelector("[data-lock-search]"), only = zone.querySelector("[data-lock-only]"), count = zone.querySelector("[data-lock-count]");
    var boxes = $$("details.lock-node", zone), opened = null;
    var rows = $$(".ac-lock, .feat-row", zone).map(function (label) {
      var text = label.textContent, parents = [];
      for (var p = label.parentElement; p && p !== zone; p = p.parentElement) {
        if (p.tagName === "DETAILS") { parents.push(p); text += " " + p.querySelector(":scope > summary b").textContent; }
      }
      return { label: label, input: label.querySelector("input"), parents: parents, text: norm(text) };
    });
    function filter() {
      var words = norm(search.value).split(/\s+/).filter(Boolean), active = words.length > 0 || only.checked, n = 0, used = new Set();
      if (active && !opened) opened = boxes.map(function (b) { return b.open; });
      rows.forEach(function (r) {
        var show = words.every(function (w) { return r.text.indexOf(w) >= 0; }) && (!only.checked || r.input.checked);
        r.label.hidden = !show;
        if (show) { n++; r.parents.forEach(function (p) { used.add(p); }); }
      });
      boxes.forEach(function (b, i) {
        b.hidden = active && !used.has(b);
        if (active) b.open = used.has(b);
        else if (opened) b.open = opened[i];
      });
      if (!active) opened = null;
      count.textContent = active ? n + " résultat" + (n > 1 ? "s" : "") : "";
      $$("[data-lock-bulk]", zone).forEach(function (b) { b.hidden = !active || !n; });
    }
    function set(list, on) {
      list.forEach(function (r) { if (!r.input.disabled) r.input.checked = on; });
      recount();
    }
    search.addEventListener("input", filter);
    search.addEventListener("keydown", function (e) { if (e.key === "Enter") e.preventDefault(); });
    only.addEventListener("change", filter);
    zone.addEventListener("click", function (e) {
      var bulk = e.target.closest("[data-lock-bulk]"), cat = e.target.closest("[data-cat-all]");
      if (bulk) set(rows.filter(function (r) { return !r.label.hidden; }), bulk.getAttribute("data-lock-bulk") === "on");
      if (cat) { var box = cat.closest("details"); set(rows.filter(function (r) { return r.parents.indexOf(box) >= 0 && !r.label.hidden; }), cat.getAttribute("data-cat-all") === "on"); }
    });
  });
  form.addEventListener("change", function (e) { if (e.target.name) recount(); });
})();
