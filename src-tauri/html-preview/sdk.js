// Playdown preview helper. Injected at the top of every HTML page shown in the
// HTML preview (see src/html_preview.rs). The page runs in a sandboxed iframe
// with an opaque origin; this script only talks to the Playdown window that
// holds the iframe, through postMessage:
//   to Playdown:   ready, pick (annotate), open (links), scroll, key
//   from Playdown: mode, marks, reveal, restore
// Plain ES2017, no dependencies. Must never contain a closing script tag.
(function () {
  "use strict";
  if (window.__pdSdk) return;
  window.__pdSdk = true;
  // Opened outside the preview frame: there is no Playdown to talk to.
  if (window.parent === window) return;

  var annotate = false;
  var hoverEl = null;
  var lastMarks = [];
  var restoreY = null;
  var scrollTimer = 0;

  function send(msg) {
    msg.pd = 1;
    try {
      window.parent.postMessage(msg, "*");
    } catch (e) {
      /* the frame is going away */
    }
  }

  var style = document.createElement("style");
  style.textContent =
    "[data-pd-hover]{outline:2px solid #2f81f7 !important;outline-offset:2px !important;cursor:pointer !important}" +
    "[data-pd-mark]{outline:2px dashed #d29922 !important;outline-offset:2px !important}" +
    "[data-pd-flash]{outline:3px solid #2f81f7 !important;outline-offset:3px !important}";
  (document.head || document.documentElement).appendChild(style);

  function elementOf(t) {
    if (t && t.nodeType === 3) t = t.parentElement;
    if (!t || t.nodeType !== 1) return null;
    var tag = t.tagName;
    if (tag === "HTML" || tag === "HEAD" || tag === "BODY") return null;
    return t;
  }

  function setHover(el) {
    if (hoverEl === el) return;
    if (hoverEl) hoverEl.removeAttribute("data-pd-hover");
    hoverEl = el;
    if (el) el.setAttribute("data-pd-hover", "");
  }

  function squash(s, max) {
    s = String(s || "").replace(/\s+/g, " ").trim();
    return s.length > max ? s.slice(0, max) + "…" : s;
  }

  // Source line of the element's start tag (added by Playdown), or of the
  // nearest parent's for elements a script created.
  function lineOf(el) {
    var n = el.closest("[data-pd-line]");
    var v = n ? Number(n.getAttribute("data-pd-line")) : 0;
    return isFinite(v) ? v : 0;
  }

  function quoteOf(el) {
    var sel = window.getSelection ? window.getSelection() : null;
    if (sel && !sel.isCollapsed) {
      var picked = squash(sel.toString(), 300);
      if (picked) return picked;
    }
    var text = squash(el.innerText || el.textContent, 200);
    if (text) return text;
    return (
      el.getAttribute("alt") ||
      el.getAttribute("aria-label") ||
      el.getAttribute("title") ||
      el.tagName.toLowerCase()
    );
  }

  function cssEscape(s) {
    if (window.CSS && CSS.escape) return CSS.escape(s);
    return String(s).replace(/[^a-zA-Z0-9_-]/g, "\\$&");
  }

  function uniqueId(el) {
    if (!el.id) return null;
    var sel = "#" + cssEscape(el.id);
    try {
      return document.querySelectorAll(sel).length === 1 ? sel : null;
    } catch (e) {
      return null;
    }
  }

  // Shortest path up to a unique id or <body>, at most 8 steps.
  function selectorOf(el) {
    var parts = [];
    var node = el;
    for (var depth = 0; node && node.nodeType === 1 && depth < 8; depth++) {
      var byId = uniqueId(node);
      if (byId) {
        parts.unshift(byId);
        break;
      }
      var tag = node.tagName.toLowerCase();
      var parent = node.parentElement;
      if (tag === "body" || tag === "html" || !parent) {
        parts.unshift(tag);
        break;
      }
      var same = 0;
      var index = 0;
      for (var c = parent.firstElementChild; c; c = c.nextElementSibling) {
        if (c.tagName === node.tagName) {
          same++;
          if (c === node) index = same;
        }
      }
      parts.unshift(same > 1 ? tag + ":nth-of-type(" + index + ")" : tag);
      node = parent;
    }
    return parts.join(" > ");
  }

  function describe(el) {
    var d = el.tagName.toLowerCase();
    if (el.id) d += "#" + el.id;
    var cls = typeof el.className === "string" ? el.className : el.getAttribute("class") || "";
    cls
      .trim()
      .split(/\s+/)
      .filter(Boolean)
      .slice(0, 2)
      .forEach(function (c) {
        d += "." + c;
      });
    return d;
  }

  function find(selector, line) {
    var el = null;
    if (selector) {
      try {
        el = document.querySelector(selector);
      } catch (e) {
        el = null;
      }
    }
    if (!el && typeof line === "number" && isFinite(line)) {
      el = document.querySelector('[data-pd-line="' + line + '"]');
    }
    return el;
  }

  function applyMarks(items) {
    lastMarks = Array.isArray(items) ? items : [];
    var old = document.querySelectorAll("[data-pd-mark]");
    for (var i = 0; i < old.length; i++) old[i].removeAttribute("data-pd-mark");
    lastMarks.forEach(function (it) {
      var el = it && find(it.selector, it.line);
      if (el) el.setAttribute("data-pd-mark", "");
    });
  }

  function reveal(selector, line) {
    var el = find(selector, line);
    if (!el) return;
    el.scrollIntoView({ block: "center", behavior: "smooth" });
    el.setAttribute("data-pd-flash", "");
    setTimeout(function () {
      el.removeAttribute("data-pd-flash");
    }, 1200);
  }

  document.addEventListener(
    "mouseover",
    function (e) {
      if (annotate) setHover(elementOf(e.target));
    },
    true
  );
  document.addEventListener(
    "mouseout",
    function (e) {
      if (!e.relatedTarget) setHover(null);
    },
    true
  );

  // Capture phase, so the page's own handlers don't act on an annotate click.
  document.addEventListener(
    "click",
    function (e) {
      var mod = e.metaKey || e.ctrlKey;
      if (annotate && !mod) {
        var el = elementOf(e.target);
        if (!el) return;
        e.preventDefault();
        e.stopPropagation();
        e.stopImmediatePropagation();
        send({
          type: "pick",
          line: lineOf(el),
          quote: quoteOf(el),
          selector: selectorOf(el),
          tag: describe(el),
        });
        return;
      }
      var a = e.target && e.target.closest ? e.target.closest("a[href]") : null;
      if (!a) return;
      var raw = a.getAttribute("href") || "";
      // In-page jumps stay in the page; javascript: links are the page's own.
      if (raw.charAt(0) === "#" || /^\s*javascript:/i.test(raw)) return;
      var href;
      try {
        href = new URL(raw, location.href).href;
      } catch (err) {
        return;
      }
      // Playdown decides: the system browser for the web, a tab for a file.
      e.preventDefault();
      send({ type: "open", href: href });
    },
    true
  );

  // App shortcuts don't reach Playdown while the page has focus. Editing keys
  // (copy, paste, select all, undo) stay with the page.
  var OWN = { a: 1, c: 1, v: 1, x: 1, z: 1, y: 1 };
  var APP = { e: 1, p: 1, w: 1 };
  document.addEventListener(
    "keydown",
    function (e) {
      if (!e.metaKey && !e.ctrlKey) return;
      var k = String(e.key || "").toLowerCase();
      if (!e.shiftKey && !e.altKey && OWN[k]) return;
      send({
        type: "key",
        key: e.key,
        code: e.code,
        metaKey: e.metaKey,
        ctrlKey: e.ctrlKey,
        shiftKey: e.shiftKey,
        altKey: e.altKey,
      });
      if ((e.shiftKey && k === "a") || (!e.shiftKey && APP[k])) e.preventDefault();
    },
    true
  );

  window.addEventListener(
    "scroll",
    function () {
      if (scrollTimer) return;
      scrollTimer = setTimeout(function () {
        scrollTimer = 0;
        send({ type: "scroll", y: window.scrollY });
      }, 200);
    },
    { passive: true }
  );

  // Only the Playdown window can send these: the page cannot pose as its parent.
  window.addEventListener("message", function (e) {
    if (e.source !== window.parent) return;
    var d = e.data;
    if (!d || d.pd !== 1) return;
    if (d.type === "mode") {
      annotate = !!d.annotate;
      if (!annotate) setHover(null);
    } else if (d.type === "marks") {
      applyMarks(d.items);
    } else if (d.type === "reveal") {
      reveal(d.selector, d.line);
    } else if (d.type === "restore" && typeof d.y === "number") {
      restoreY = d.y;
      window.scrollTo(0, d.y);
    }
  });

  // Images and scripts that finish later can move content: mark and scroll again.
  window.addEventListener("load", function () {
    applyMarks(lastMarks);
    if (restoreY !== null) window.scrollTo(0, restoreY);
    restoreY = null;
  });

  function ready() {
    send({ type: "ready" });
  }
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", ready);
  } else {
    ready();
  }
})();
