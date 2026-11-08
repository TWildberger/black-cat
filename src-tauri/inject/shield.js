// Black Cat in-page shield. Injected into every frame before page scripts run.
// Runs inside the wrapper built in browser.rs, which provides `BLOCKED` (domain
// list) and `disguise` (from prelude.js). No globals are exposed to the page.
//
// Blocks script-initiated requests to tracker domains (fetch, XHR, beacons,
// WebSockets, dynamically-inserted <script>/<img>/<iframe>, etc.).
// Limitation: resources hard-coded in the initial HTML can be fetched by the
// engine's preload scanner before this runs. The native content-blocker
// (WKContentRuleList) on the roadmap closes that gap.
{

  const domains = new Set(BLOCKED);
  const stats = { blocked: 0, hosts: {} };

  function hostOf(raw) {
    try {
      return new URL(String(raw), location.href).hostname.toLowerCase();
    } catch (_) {
      return "";
    }
  }

  function isBlocked(raw) {
    let host = hostOf(raw);
    while (host) {
      if (domains.has(host)) return true;
      const i = host.indexOf(".");
      if (i < 0) return false;
      host = host.slice(i + 1);
    }
    return false;
  }

  function note(raw) {
    stats.blocked++;
    const h = hostOf(raw);
    stats.hosts[h] = (stats.hosts[h] || 0) + 1;
  }

  // fetch
  const realFetch = window.fetch;
  if (realFetch) {
    window.fetch = disguise(function fetch(input, init) {
      const url = input && typeof input === "object" && "url" in input ? input.url : input;
      if (isBlocked(url)) {
        note(url);
        return Promise.reject(new TypeError("Failed to fetch"));
      }
      return realFetch.call(this, input, init);
    }, realFetch);
  }

  // XMLHttpRequest
  const XHR = window.XMLHttpRequest && XMLHttpRequest.prototype;
  if (XHR) {
    const realOpen = XHR.open;
    const realSend = XHR.send;
    const flagged = new WeakSet();
    XHR.open = disguise(function open(method, url) {
      if (isBlocked(url)) {
        note(url);
        flagged.add(this);
        return realOpen.call(this, method, "about:blank");
      }
      flagged.delete(this);
      return realOpen.apply(this, arguments);
    }, realOpen);
    XHR.send = disguise(function send() {
      if (flagged.has(this)) {
        const xhr = this;
        setTimeout(() => xhr.dispatchEvent(new ProgressEvent("error")), 0);
        return;
      }
      return realSend.apply(this, arguments);
    }, realSend);
  }

  // sendBeacon
  if (navigator.sendBeacon) {
    const realBeacon = navigator.sendBeacon;
    navigator.sendBeacon = disguise(function sendBeacon(url, data) {
      if (isBlocked(url)) {
        note(url);
        return true; // pretend success so pages don't retry
      }
      return realBeacon.call(navigator, url, data);
    }, realBeacon);
  }

  // WebSocket / EventSource
  for (const name of ["WebSocket", "EventSource"]) {
    const Real = window[name];
    if (!Real) continue;
    const Wrapped = disguise(function (url, opts) {
      if (isBlocked(url)) {
        note(url);
        throw new DOMException("Blocked by Black Cat", "SecurityError");
      }
      return opts === undefined ? new Real(url) : new Real(url, opts);
    }, Real);
    Wrapped.prototype = Real.prototype;
    Object.setPrototypeOf(Wrapped, Real);
    window[name] = Wrapped;
  }

  // src/href setters on resource-loading elements
  const SRC_PROPS = [
    ["HTMLScriptElement", "src"],
    ["HTMLImageElement", "src"],
    ["HTMLIFrameElement", "src"],
    ["HTMLSourceElement", "src"],
    ["HTMLLinkElement", "href"],
    ["HTMLEmbedElement", "src"],
  ];
  for (const [ctor, prop] of SRC_PROPS) {
    const proto = window[ctor] && window[ctor].prototype;
    const desc = proto && Object.getOwnPropertyDescriptor(proto, prop);
    if (!desc || !desc.set) continue;
    Object.defineProperty(proto, prop, {
      configurable: true,
      enumerable: desc.enumerable,
      get: desc.get,
      set: disguise(function (value) {
        if (isBlocked(value)) {
          note(value);
          return;
        }
        desc.set.call(this, value);
      }, desc.set),
    });
  }

  const realSetAttribute = Element.prototype.setAttribute;
  Element.prototype.setAttribute = disguise(function setAttribute(name, value) {
    const n = String(name).toLowerCase();
    if ((n === "src" || n === "href" || n === "srcset") && this.tagName !== "A" && isBlocked(value)) {
      note(value);
      return;
    }
    return realSetAttribute.call(this, name, value);
  }, realSetAttribute);

  // Neuter blocked elements that arrive via HTML parsing / innerHTML.
  function sweep(node) {
    if (node.nodeType !== 1) return;
    const els = node.matches("script[src],img[src],iframe[src],embed[src],link[href]")
      ? [node]
      : [];
    for (const el of node.querySelectorAll ? node.querySelectorAll("script[src],img[src],iframe[src],embed[src],link[href]") : []) {
      els.push(el);
    }
    for (const el of els) {
      const url = el.getAttribute("src") || el.getAttribute("href");
      if (url && el.tagName !== "A" && isBlocked(url)) {
        note(url);
        if (el.tagName === "SCRIPT") el.type = "javascript/blocked";
        el.remove();
      }
    }
  }
  new MutationObserver((records) => {
    for (const r of records) for (const n of r.addedNodes) sweep(n);
  }).observe(document.documentElement || document, { childList: true, subtree: true });

  // Popups to tracker domains
  const realOpen = window.open;
  window.open = disguise(function open(url) {
    if (url && isBlocked(url)) {
      note(url);
      return null;
    }
    return realOpen.apply(window, arguments);
  }, realOpen);
}
