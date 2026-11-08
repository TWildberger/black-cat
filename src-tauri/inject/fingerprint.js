// Black Cat fingerprint hardening. Runs in every frame before page scripts.
// Strategy: make every Black Cat user look the same where possible (uniform
// values), and add small per-session noise where uniformity would break sites
// (canvas, audio). A new session = a new tab, since tabs are ephemeral.
{
  // Per-tab-session seed; never leaves the page.
  const seed = crypto.getRandomValues(new Uint32Array(1))[0];
  function prng(n) {
    let x = (seed ^ (n * 0x9e3779b9)) >>> 0;
    x ^= x << 13; x >>>= 0;
    x ^= x >>> 17;
    x ^= x << 5; x >>>= 0;
    return x;
  }

  // --- Navigator: uniform, common values --------------------------------
  const NavProto = Object.getPrototypeOf(navigator);
  defineGetter(NavProto, "hardwareConcurrency", 8);
  if ("deviceMemory" in navigator) defineGetter(NavProto, "deviceMemory", 8);
  defineGetter(NavProto, "languages", Object.freeze(["en-US", "en"]));
  defineGetter(NavProto, "language", "en-US");
  defineGetter(NavProto, "doNotTrack", "1");
  defineGetter(NavProto, "globalPrivacyControl", true);
  defineGetter(NavProto, "maxTouchPoints", 0);
  if ("getBattery" in navigator) defineGetter(NavProto, "getBattery", undefined);
  if ("connection" in navigator) defineGetter(NavProto, "connection", undefined);

  // --- Screen: report the window size, not the monitor ------------------
  const ScreenProto = Object.getPrototypeOf(screen);
  const bucket = (v) => Math.max(100, Math.round(v / 100) * 100);
  defineGetter(ScreenProto, "width", () => bucket(window.innerWidth));
  defineGetter(ScreenProto, "height", () => bucket(window.innerHeight));
  defineGetter(ScreenProto, "availWidth", () => bucket(window.innerWidth));
  defineGetter(ScreenProto, "availHeight", () => bucket(window.innerHeight));
  defineGetter(ScreenProto, "colorDepth", 24);
  defineGetter(ScreenProto, "pixelDepth", 24);

  // --- WebRTC: remove to prevent local/public IP leaks ------------------
  for (const name of ["RTCPeerConnection", "webkitRTCPeerConnection", "RTCDataChannel", "RTCSessionDescription", "RTCIceCandidate"]) {
    try {
      delete window[name];
      Object.defineProperty(window, name, { value: undefined, configurable: true });
    } catch (_) {}
  }
  if (navigator.mediaDevices) {
    const md = navigator.mediaDevices;
    if (md.enumerateDevices) {
      const real = md.enumerateDevices;
      md.enumerateDevices = disguise(function enumerateDevices() {
        return Promise.resolve([]);
      }, real);
    }
  }

  // --- Canvas: per-session noise on readback ----------------------------
  function noisify(ctx, w, h) {
    if (!ctx || !w || !h) return;
    try {
      const img = realGetImageData.call(ctx, 0, 0, w, h);
      const d = img.data;
      for (let i = 0; i < d.length; i += 4) {
        if (prng(i) % 13 === 0) d[i] = d[i] ^ 1; // flip LSB of red, invisible
      }
      ctx.putImageData(img, 0, 0);
    } catch (_) {}
  }
  const C2D = window.CanvasRenderingContext2D && CanvasRenderingContext2D.prototype;
  const realGetImageData = C2D && C2D.getImageData;
  if (C2D) {
    C2D.getImageData = disguise(function getImageData(sx, sy, sw, sh) {
      const img = realGetImageData.apply(this, arguments);
      const d = img.data;
      for (let i = 0; i < d.length; i += 4) {
        if (prng(i + sx * 7 + sy * 13) % 13 === 0) d[i] = d[i] ^ 1;
      }
      return img;
    }, realGetImageData);
  }
  const HCE = window.HTMLCanvasElement && HTMLCanvasElement.prototype;
  if (HCE) {
    for (const method of ["toDataURL", "toBlob"]) {
      const real = HCE[method];
      if (!real) continue;
      HCE[method] = disguise(function () {
        try {
          // Draw onto a scratch copy so the visible canvas is untouched.
          const copy = document.createElement("canvas");
          copy.width = this.width;
          copy.height = this.height;
          const ctx = copy.getContext("2d");
          if (ctx && this.width && this.height) {
            ctx.drawImage(this, 0, 0);
            noisify(ctx, copy.width, copy.height);
            return real.apply(copy, arguments);
          }
        } catch (_) {}
        return real.apply(this, arguments);
      }, real);
    }
  }

  // --- WebGL: hide the real GPU -----------------------------------------
  const UNMASKED_VENDOR = 0x9245;
  const UNMASKED_RENDERER = 0x9246;
  for (const ctor of ["WebGLRenderingContext", "WebGL2RenderingContext"]) {
    const proto = window[ctor] && window[ctor].prototype;
    if (!proto) continue;
    const real = proto.getParameter;
    proto.getParameter = disguise(function getParameter(p) {
      if (p === UNMASKED_VENDOR) return "Apple Inc.";
      if (p === UNMASKED_RENDERER) return "Apple GPU";
      return real.apply(this, arguments);
    }, real);
  }

  // --- Audio: tiny per-session noise on analysis readback ---------------
  const AB = window.AudioBuffer && AudioBuffer.prototype;
  if (AB && AB.getChannelData) {
    const real = AB.getChannelData;
    const touched = new WeakSet();
    AB.getChannelData = disguise(function getChannelData(ch) {
      const data = real.apply(this, arguments);
      if (!touched.has(data)) {
        touched.add(data);
        for (let i = 0; i < data.length; i += 100) data[i] += ((prng(i + ch) % 1000) - 500) * 1e-9;
      }
      return data;
    }, real);
  }
}
