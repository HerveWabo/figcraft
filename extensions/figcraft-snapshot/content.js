(() => {
  if (window.__figcraftSnapshotLoaded) return;
  window.__figcraftSnapshotLoaded = true;

  const STYLE_PROPS = [
    "display", "flex-direction", "flex-wrap", "gap", "row-gap", "column-gap",
    "grid-template-columns", "justify-content", "align-items",
    "padding-top", "padding-right", "padding-bottom", "padding-left",
    "background-color",
    "border-top-left-radius", "border-top-right-radius",
    "border-bottom-right-radius", "border-bottom-left-radius",
    "box-shadow", "opacity", "color",
    "font-size", "font-weight", "font-style", "font-family", "text-align",
    "line-height", "letter-spacing", "text-transform", "text-decoration-line",
    "overflow"
  ];

  const ASSET_CACHE_MAX = 200;
  const assetCache = new Map();
  let cachedTabBitmap = null;

  function escAttr(s) {
    return String(s)
      .replace(/&/g, "&amp;")
      .replace(/"/g, "&quot;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;");
  }

  let topBarTimer = null;

  function ensureTopBarStyle() {
    if (document.getElementById("__figcraft_topbar_style")) return;
    const st = document.createElement("style");
    st.id = "__figcraft_topbar_style";
    st.textContent =
      "@keyframes __fc_spin{to{transform:rotate(360deg)}}" +
      "#__figcraft_topbar{position:fixed;top:14px;left:50%;transform:translateX(-50%);z-index:2147483647;" +
      "display:flex;align-items:center;gap:10px;padding:8px 14px;border-radius:11px;" +
      "background:rgba(22,22,25,0.94);color:#f4f4f5;border:1px solid rgba(255,255,255,0.12);" +
      "box-shadow:0 10px 30px rgba(0,0,0,0.38);backdrop-filter:blur(12px);" +
      "font:500 12.5px/1.3 -apple-system,BlinkMacSystemFont,'SF Pro Text','Inter',sans-serif;" +
      "letter-spacing:-0.01em;pointer-events:none;white-space:nowrap;}" +
      "#__figcraft_topbar kbd{display:inline-flex;align-items:center;justify-content:center;" +
      "min-width:20px;height:20px;padding:0 5px;margin:0 2px;border-radius:5px;" +
      "background:rgba(255,255,255,0.09);border:1px solid rgba(255,255,255,0.14);" +
      "color:#ffffff;font:500 11px/1 ui-monospace,'SF Mono',Menlo,monospace;}" +
      "#__figcraft_topbar .__fc_dot{color:rgba(255,255,255,0.3);margin:0 2px;}" +
      "#__figcraft_topbar .__fc_spin{width:15px;height:15px;border:2px solid rgba(2,218,150,0.28);" +
      "border-top-color:#02da96;border-radius:50%;animation:__fc_spin 0.65s linear infinite;flex-shrink:0;}";
    (document.head || document.documentElement).appendChild(st);
  }

  function showTopBar(mode, message) {
    ensureTopBarStyle();
    if (topBarTimer) {
      clearTimeout(topBarTimer);
      topBarTimer = null;
    }
    let bar = document.getElementById("__figcraft_topbar");
    if (!bar) {
      bar = document.createElement("div");
      bar.id = "__figcraft_topbar";
      document.body.appendChild(bar);
    }
    bar.style.display = "flex";

    const brandMark =
      '<svg width="16" height="16" viewBox="0 0 16 16" fill="none" style="flex-shrink:0">' +
      '<rect width="16" height="16" rx="4" fill="#02da96"/>' +
      '<path d="M4.5 4.5h7v2.2h-4.6v1.4h3.6v2.1h-3.6v2.3H4.5V4.5z" fill="#042f22"/></svg>';

    if (mode === "pick") {
      bar.innerHTML =
        brandMark +
        '<span>Click or <kbd>↵</kbd> to capture</span>' +
        '<span class="__fc_dot">·</span>' +
        '<span><kbd>←</kbd><kbd>→</kbd> parent / child</span>' +
        '<span class="__fc_dot">·</span>' +
        '<span><kbd>Esc</kbd> to cancel</span>';
    } else if (mode === "loading") {
      bar.innerHTML = `<span class="__fc_spin"></span><span>${escAttr(message || "Capturing element…")}</span>`;
    } else if (mode === "ok") {
      const check =
        '<svg width="16" height="16" viewBox="0 0 16 16" fill="none" style="flex-shrink:0">' +
        '<circle cx="8" cy="8" r="8" fill="#02da96"/>' +
        '<path d="M4.6 8.2l2.2 2.2 4.6-4.8" stroke="#042f22" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>';
      bar.innerHTML = `${check}<span>${escAttr(message || "Copied to clipboard — press ⌘V in FigCraft")}</span>`;
      topBarTimer = setTimeout(hideTopBar, 2600);
    } else {
      bar.innerHTML = `${brandMark}<span style="color:#fca5a5">${escAttr(message || "Capture cancelled")}</span>`;
      topBarTimer = setTimeout(hideTopBar, 1800);
    }
  }

  function hideTopBar() {
    if (topBarTimer) {
      clearTimeout(topBarTimer);
      topBarTimer = null;
    }
    const bar = document.getElementById("__figcraft_topbar");
    if (bar) bar.remove();
  }

  async function copyInPage(text) {
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch {
      const ta = document.createElement("textarea");
      ta.value = text;
      ta.style.position = "fixed";
      ta.style.opacity = "0";
      document.body.appendChild(ta);
      ta.select();
      const ok = document.execCommand("copy");
      ta.remove();
      return ok;
    }
  }

  function decodeDataSvg(url) {
    if (url.startsWith("data:image/svg+xml;base64,")) {
      try {
        return atob(url.slice("data:image/svg+xml;base64,".length));
      } catch {
        return null;
      }
    }
    const comma = url.indexOf(",");
    if (url.startsWith("data:image/svg+xml") && comma !== -1) {
      try {
        return decodeURIComponent(url.slice(comma + 1));
      } catch {
        return url.slice(comma + 1);
      }
    }
    return null;
  }

  async function fetchAssetViaBg(url) {
    if (!url) return { ok: false };
    if (url.startsWith("data:image/svg+xml")) {
      const svg = decodeDataSvg(url);
      return svg ? { ok: true, kind: "svg", text: svg } : { ok: false };
    }
    if (url.startsWith("data:")) return { ok: true, kind: "dataUrl", dataUrl: url };
    if (assetCache.has(url)) return assetCache.get(url);
    try {
      const res = await chrome.runtime.sendMessage({ type: "FIGCRAFT_FETCH_ASSET", url });
      if (assetCache.size >= ASSET_CACHE_MAX) {
        const oldest = assetCache.keys().next().value;
        if (oldest !== undefined) assetCache.delete(oldest);
      }
      assetCache.set(url, res || { ok: false });
      return res || { ok: false };
    } catch {
      return { ok: false };
    }
  }

  async function getTabImage() {
    if (cachedTabBitmap) return cachedTabBitmap;
    // Hide our own top bar before screenshotting so it never leaks into crops
    const bar = document.getElementById("__figcraft_topbar");
    if (bar) bar.style.display = "none";
    try {
      const res = await chrome.runtime.sendMessage({ type: "FIGCRAFT_CAPTURE_VISIBLE_TAB" });
      if (!res?.ok || !res.dataUrl) return null;
      const img = new Image();
      await new Promise((resolve, reject) => {
        img.onload = resolve;
        img.onerror = reject;
        img.src = res.dataUrl;
      });
      cachedTabBitmap = img;
      return img;
    } catch {
      return null;
    } finally {
      if (bar) bar.style.display = "flex";
    }
  }

  async function cropFromVisibleTab(rect) {
    if (rect.width < 1 || rect.height < 1) return null;
    // Element must intersect the current viewport to be cropped
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    if (rect.right <= 0 || rect.bottom <= 0 || rect.left >= vw || rect.top >= vh) return null;
    const img = await getTabImage();
    if (!img) return null;
    const dpr = img.naturalWidth / Math.max(1, vw);
    const sx = Math.max(0, Math.round(rect.left * dpr));
    const sy = Math.max(0, Math.round(rect.top * dpr));
    const sw = Math.min(img.naturalWidth - sx, Math.round(rect.width * dpr));
    const sh = Math.min(img.naturalHeight - sy, Math.round(rect.height * dpr));
    if (sw < 1 || sh < 1) return null;
    const c = document.createElement("canvas");
    c.width = sw;
    c.height = sh;
    const ctx = c.getContext("2d");
    if (!ctx) return null;
    ctx.drawImage(img, sx, sy, sw, sh, 0, 0, sw, sh);
    try {
      return c.toDataURL("image/png");
    } catch {
      return null;
    }
  }

  function isCanvasMostlyBlank(canvas) {
    try {
      const probe = document.createElement("canvas");
      probe.width = 16;
      probe.height = 16;
      const ctx = probe.getContext("2d");
      if (!ctx) return true;
      ctx.drawImage(canvas, 0, 0, 16, 16);
      const data = ctx.getImageData(0, 0, 16, 16).data;
      for (let i = 3; i < data.length; i += 4) {
        if (data[i] > 4) return false;
      }
      return true;
    } catch {
      return true;
    }
  }

  async function captureOpaqueVisualAsDataUrl(el, tag, rect) {
    if (tag === "canvas") {
      try {
        if (!isCanvasMostlyBlank(el)) {
          const url = el.toDataURL("image/png");
          if (url && url.length > 64) return url;
        }
      } catch {
        // Cross-origin tainted canvas -> fall through to visible tab crop
      }
      return await cropFromVisibleTab(rect);
    }

    if (tag === "video") {
      try {
        if (el.readyState >= 2 && el.videoWidth > 0 && el.videoHeight > 0) {
          const c = document.createElement("canvas");
          c.width = Math.min(el.videoWidth, 1600);
          c.height = Math.round((c.width / el.videoWidth) * el.videoHeight);
          const ctx = c.getContext("2d");
          if (ctx) {
            ctx.drawImage(el, 0, 0, c.width, c.height);
            return c.toDataURL("image/png");
          }
        }
      } catch {
        // Cross-origin video -> fall through
      }
      if (el.poster) {
        const asset = await fetchAssetViaBg(el.poster);
        if (asset?.ok && asset.dataUrl) return asset.dataUrl;
      }
      return await cropFromVisibleTab(rect);
    }

    // <iframe>, <model-viewer>, <object>, <embed>, CSS 3D / clip-path / backdrop-filter
    return await cropFromVisibleTab(rect);
  }

  function needsRasterFallback(tag, cs) {
    if (["canvas", "video", "iframe", "model-viewer", "object", "embed"].includes(tag)) {
      return true;
    }
    const tf = cs.transform || "";
    if (tf.startsWith("matrix3d(")) return true;
    const clip = cs.clipPath || "";
    if (clip && clip !== "none") return true;
    const mask = cs.maskImage || cs.webkitMaskImage || "";
    if (mask && mask !== "none") return true;
    return false;
  }

  function resolveEffectiveRootBackground(el) {
    if (!el || el.nodeType !== Node.ELEMENT_NODE) return { bgCol: null, bgImg: null };
    const ownCs = window.getComputedStyle(el);
    // Out-of-flow overlays (fixed/absolute/sticky headers, navbars, badges, modals) are
    // intentionally transparent over whatever sits behind them — never inherit body/ancestor bg.
    if (ownCs.position === "fixed" || ownCs.position === "absolute" || ownCs.position === "sticky") {
      return { bgCol: null, bgImg: null };
    }

    const ancestors = new Set();
    let p = el.parentElement;
    while (p) {
      ancestors.add(p);
      p = p.parentElement;
    }

    const r = el.getBoundingClientRect();
    const visLeft = Math.max(0, r.left);
    const visRight = Math.min(window.innerWidth, r.right);
    const visTop = Math.max(0, r.top);
    const visBottom = Math.min(window.innerHeight, r.bottom);
    if (visRight <= visLeft || visBottom <= visTop) {
      return { bgCol: null, bgImg: null };
    }

    const cx = (visLeft + visRight) / 2;
    const cy = (visTop + visBottom) / 2;
    const stack = document.elementsFromPoint(cx, cy);
    const elIdx = stack.indexOf(el);
    if (elIdx === -1) return { bgCol: null, bgImg: null };

    for (const layer of stack.slice(elIdx + 1)) {
      // If a non-ancestor sibling (e.g. a hero <img> or gradient scrim) sits directly behind `el`,
      // any ancestor/body background further back is occluded — keep `el` transparent.
      if (!ancestors.has(layer)) {
        return { bgCol: null, bgImg: null };
      }
      const s = window.getComputedStyle(layer);
      const bgCol = s.backgroundColor;
      const bgImg = s.backgroundImage;
      const hasColor = bgCol && bgCol !== "transparent" && bgCol !== "rgba(0, 0, 0, 0)";
      const hasImg = bgImg && bgImg !== "none";
      if (hasColor || hasImg) {
        return { bgCol: hasColor ? bgCol : null, bgImg: hasImg ? bgImg : null };
      }
    }
    return { bgCol: null, bgImg: null };
  }

  function extractCssUrl(bgImage) {
    if (!bgImage || bgImage === "none") return null;
    const m = bgImage.match(/url\(["']?([^"')]+)["']?\)/i);
    return m ? m[1] : null;
  }

  async function serializeBackgroundAsset(cs, rw, rh) {
    const url = extractCssUrl(cs.backgroundImage);
    if (!url) return { bgAttr: "", iconChild: "" };
    const asset = await fetchAssetViaBg(url);
    if (!asset?.ok) return { bgAttr: "", iconChild: "" };

    const bgSize = cs.backgroundSize || "";
    const isCoverOrContain = bgSize === "cover" || bgSize === "contain" || bgSize === "100% 100%";

    if (asset.kind === "svg" && asset.text) {
      const sizeNums = bgSize.match(/(\d+(?:\.\d+)?)px/g);
      const iw = sizeNums?.[0] ? parseFloat(sizeNums[0]) : Math.min(16, rh * 0.5);
      const ih = sizeNums?.[1] ? parseFloat(sizeNums[1]) : iw;
      const posX = parseFloat(cs.backgroundPositionX) || 12;
      const posY = cs.backgroundPositionY.includes("%")
        ? (rh - ih) * (parseFloat(cs.backgroundPositionY) / 100)
        : (parseFloat(cs.backgroundPositionY) || (rh - ih) / 2);
      const iconChild = `<div data-fc-x="${Math.round(posX * 10) / 10}" data-fc-y="${Math.round(posY * 10) / 10}" data-fc-w="${iw}" data-fc-h="${ih}" style="width:${iw}px;height:${ih}px">${asset.text}</div>`;
      return { bgAttr: "", iconChild };
    }

    if (asset.kind === "dataUrl" && asset.dataUrl) {
      if (isCoverOrContain || rw > 64) {
        return { bgAttr: ` data-fc-bg-img="${escAttr(asset.dataUrl)}"`, iconChild: "" };
      }
      const sizeNums = bgSize.match(/(\d+(?:\.\d+)?)px/g);
      const iw = sizeNums?.[0] ? parseFloat(sizeNums[0]) : 16;
      const ih = sizeNums?.[1] ? parseFloat(sizeNums[1]) : iw;
      const posX = parseFloat(cs.backgroundPositionX) || 12;
      const posY = (rh - ih) / 2;
      const iconChild = `<img data-fc-x="${Math.round(posX * 10) / 10}" data-fc-y="${Math.round(posY * 10) / 10}" data-fc-w="${iw}" data-fc-h="${ih}" src="${escAttr(asset.dataUrl)}" style="width:${iw}px;height:${ih}px" />`;
      return { bgAttr: "", iconChild };
    }

    return { bgAttr: "", iconChild: "" };
  }

  async function serializePseudo(el, pseudo, parentRect) {
    const ps = window.getComputedStyle(el, pseudo);
    if (!ps || ps.content === "none" || ps.display === "none" || ps.visibility === "hidden") return "";
    const url = extractCssUrl(ps.backgroundImage);
    if (!url) return "";
    const asset = await fetchAssetViaBg(url);
    if (!asset?.ok) return "";
    const pw = parseFloat(ps.width) || 16;
    const ph = parseFloat(ps.height) || 16;
    const px = parseFloat(ps.left) || 12;
    const py = parseFloat(ps.top) || Math.max(0, (parentRect.height - ph) / 2);
    if (asset.kind === "svg" && asset.text) {
      return `<div data-fc-x="${Math.round(px * 10) / 10}" data-fc-y="${Math.round(py * 10) / 10}" data-fc-w="${pw}" data-fc-h="${ph}" style="width:${pw}px;height:${ph}px">${asset.text}</div>`;
    }
    if (asset.kind === "dataUrl" && asset.dataUrl) {
      return `<img data-fc-x="${Math.round(px * 10) / 10}" data-fc-y="${Math.round(py * 10) / 10}" data-fc-w="${pw}" data-fc-h="${ph}" src="${escAttr(asset.dataUrl)}" style="width:${pw}px;height:${ph}px" />`;
    }
    return "";
  }

  function resolveSvgMarkup(el, cs) {
    let html = el.outerHTML;
    const color = cs.color || "#000000";
    html = html.replace(/currentColor/gi, color);
    html = html.replace(
      /translate3d\(\s*([^,]+),\s*([^,]+),\s*[^)]+\)/gi,
      (_m, x, y) => `translate(${parseFloat(x) || 0}, ${parseFloat(y) || 0})`
    );
    html = html.replace(
      /translate\(\s*([^,)]+?)(?:,\s*([^)]+))?\)/gi,
      (_m, x, y) =>
        y !== undefined
          ? `translate(${parseFloat(x) || 0}, ${parseFloat(y) || 0})`
          : `translate(${parseFloat(x) || 0})`
    );
    return html;
  }

  function sortByPaintOrder(childNodes) {
    const items = Array.from(childNodes).map((node, domIndex) => {
      let z = 0;
      if (node.nodeType === Node.ELEMENT_NODE) {
        const cs = window.getComputedStyle(node);
        const parsed = parseInt(cs.zIndex, 10);
        if (!Number.isNaN(parsed)) z = parsed;
      }
      return { node, domIndex, z };
    });
    items.sort((a, b) => (a.z !== b.z ? a.z - b.z : a.domIndex - b.domIndex));
    return items.map((x) => x.node);
  }

  function serializeTextNodeWithRange(textNode, parentRect) {
    const text = textNode.textContent;
    if (!text || !text.trim()) return "";
    try {
      const range = document.createRange();
      range.selectNodeContents(textNode);
      const r = range.getBoundingClientRect();
      if (r.width > 0.5 && r.height > 0.5 && parentRect) {
        const rx = Math.round((r.left - parentRect.left) * 10) / 10;
        const ry = Math.round((r.top - parentRect.top) * 10) / 10;
        const rw = Math.round(r.width * 10) / 10;
        const rh = Math.round(r.height * 10) / 10;
        return `<span data-fc-x="${rx}" data-fc-y="${ry}" data-fc-w="${rw}" data-fc-h="${rh}" style="width:${rw}px;height:${rh}px">${escAttr(text.trim())}</span>`;
      }
    } catch {
      // Fall back to raw text
    }
    return escAttr(text.trim());
  }

  async function serializeChildren(el, rect) {
    const out = [];
    const rawNodes = el.shadowRoot ? el.shadowRoot.childNodes : el.childNodes;
    const significant = Array.from(rawNodes).filter((n) => {
      if (n.nodeType === Node.TEXT_NODE) return Boolean(n.textContent && n.textContent.trim());
      return n.nodeType === Node.ELEMENT_NODE;
    });
    const hasMixedChildren =
      significant.length > 1 && significant.some((n) => n.nodeType === Node.ELEMENT_NODE);
    const ordered = sortByPaintOrder(significant);

    for (const child of ordered) {
      if (child.nodeType === Node.TEXT_NODE) {
        if (hasMixedChildren) {
          out.push(serializeTextNodeWithRange(child, rect));
        } else if (child.textContent && child.textContent.trim()) {
          out.push(escAttr(child.textContent.trim()));
        }
      } else {
        const s = await serializeNode(child, rect);
        if (s) out.push(s);
      }
    }
    return out.join("");
  }

  async function serializeNode(el, parentRect) {
    if (el.nodeType === Node.TEXT_NODE) {
      return el.textContent && el.textContent.trim() ? escAttr(el.textContent.trim()) : "";
    }
    if (el.nodeType !== Node.ELEMENT_NODE) return "";

    const tag = el.tagName.toLowerCase();
    if (["script", "style", "noscript", "meta", "link"].includes(tag)) return "";

    const cs = window.getComputedStyle(el);
    if (cs.display === "none") return "";
    if (parentRect && (cs.visibility === "hidden" || parseFloat(cs.opacity) === 0)) return "";

    if (cs.display === "contents") {
      return await serializeChildren(el, parentRect);
    }

    const rect = el.getBoundingClientRect();
    const rw = Math.round(rect.width * 10) / 10;
    const rh = Math.round(rect.height * 10) / 10;

    // Unwrap zero-size wrapper elements that still contain visible descendants
    if (rw < 0.5 && rh < 0.5) {
      if (el.childNodes.length > 0 || el.shadowRoot) {
        return await serializeChildren(el, parentRect);
      }
      return "";
    }

    const rx = parentRect ? Math.round((rect.left - parentRect.left) * 10) / 10 : 0;
    const ry = parentRect ? Math.round((rect.top - parentRect.top) * 10) / 10 : 0;
    const geomAttrs = `data-fc-x="${rx}" data-fc-y="${ry}" data-fc-w="${rw}" data-fc-h="${rh}"`;

    if (tag === "svg") {
      return `<div ${geomAttrs} style="width:${rw}px;height:${rh}px">${resolveSvgMarkup(el, cs)}</div>`;
    }

    // Tier-3 Raster Fallback: 3D <canvas>, <video>, <iframe>, CSS 3D / clip-path / mask
    if (needsRasterFallback(tag, cs)) {
      const dataUrl = await captureOpaqueVisualAsDataUrl(el, tag, rect);
      if (dataUrl) {
        const radii = `border-top-left-radius:${escAttr(cs.borderTopLeftRadius)};border-top-right-radius:${escAttr(cs.borderTopRightRadius)};border-bottom-right-radius:${escAttr(cs.borderBottomRightRadius)};border-bottom-left-radius:${escAttr(cs.borderBottomLeftRadius)}`;
        return `<img ${geomAttrs} src="${escAttr(dataUrl)}" style="width:${rw}px;height:${rh}px;${radii};object-fit:fill" />`;
      }
    }

    if (tag === "img") {
      const src = el.currentSrc || el.src || "";
      const asset = await fetchAssetViaBg(src);
      if (asset?.ok && asset.kind === "svg" && asset.text) {
        return `<div ${geomAttrs} style="width:${rw}px;height:${rh}px">${asset.text}</div>`;
      }
      const dataUrl = asset?.ok && asset.dataUrl ? asset.dataUrl : src;
      const objFit = cs.objectFit && cs.objectFit !== "fill" ? `;object-fit:${escAttr(cs.objectFit)}` : "";
      const radii = `border-top-left-radius:${escAttr(cs.borderTopLeftRadius)};border-top-right-radius:${escAttr(cs.borderTopRightRadius)};border-bottom-right-radius:${escAttr(cs.borderBottomRightRadius)};border-bottom-left-radius:${escAttr(cs.borderBottomLeftRadius)}`;
      return `<img ${geomAttrs} src="${escAttr(dataUrl)}" style="width:${rw}px;height:${rh}px;${radii}${objFit}" />`;
    }

    const stylePairs = [];
    for (const prop of STYLE_PROPS) {
      const val = cs.getPropertyValue(prop);
      if (val && val !== "none" && val !== "normal" && val !== "0px" && val !== "rgba(0, 0, 0, 0)") {
        stylePairs.push(`${prop}:${val}`);
      }
    }

    // If the user picked an inner section whose own background is transparent,
    // inherit the nearest visible ancestor/page background so the recreation matches what's on screen.
    let effectiveBgImage = cs.backgroundImage;
    if (!parentRect) {
      const hasOwnBgColor = cs.backgroundColor && cs.backgroundColor !== "transparent" && cs.backgroundColor !== "rgba(0, 0, 0, 0)";
      const hasOwnBgImg = effectiveBgImage && effectiveBgImage !== "none";
      if (!hasOwnBgColor && !hasOwnBgImg) {
        const inheritedBg = resolveEffectiveRootBackground(el);
        if (inheritedBg.bgCol) {
          stylePairs.push(`background-color:${inheritedBg.bgCol}`);
        }
        if (inheritedBg.bgImg) {
          effectiveBgImage = inheritedBg.bgImg;
        }
      }
    }

    // Preserve CSS linear-gradient / radial-gradient in background-image
    if (effectiveBgImage && effectiveBgImage.includes("gradient(")) {
      stylePairs.push(`background-image:${effectiveBgImage}`);
    }

    // Capture real borders on any side (not just border-top)
    const sides = [
      ["top", cs.borderTopWidth, cs.borderTopStyle, cs.borderTopColor],
      ["right", cs.borderRightWidth, cs.borderRightStyle, cs.borderRightColor],
      ["bottom", cs.borderBottomWidth, cs.borderBottomStyle, cs.borderBottomColor],
      ["left", cs.borderLeftWidth, cs.borderLeftStyle, cs.borderLeftColor],
    ];
    const activeBorders = sides.filter(([, w, st]) => (parseFloat(w) || 0) > 0 && st && st !== "none");
    if (activeBorders.length === 4 && activeBorders.every(([, w, , c]) => w === activeBorders[0][1] && c === activeBorders[0][3])) {
      stylePairs.push(`border:${activeBorders[0][1]} ${activeBorders[0][2]} ${activeBorders[0][3]}`);
    } else {
      for (const [side, w, st, c] of activeBorders) {
        stylePairs.push(`border-${side}:${w} ${st} ${c}`);
      }
    }

    if (rw > 0) stylePairs.push(`width:${rw}px`);
    if (rh > 0) stylePairs.push(`height:${rh}px`);

    const bgCs = effectiveBgImage !== cs.backgroundImage
      ? { backgroundImage: effectiveBgImage, backgroundSize: "cover", backgroundPositionX: "0px", backgroundPositionY: "0px" }
      : cs;
    const { bgAttr, iconChild } = await serializeBackgroundAsset(bgCs, rw, rh);
    const beforeHtml = await serializePseudo(el, "::before", rect);
    const afterHtml = await serializePseudo(el, "::after", rect);

    let extraAttrs = bgAttr;
    if (tag === "input" || tag === "textarea") {
      if (el.placeholder) extraAttrs += ` placeholder="${escAttr(el.placeholder)}"`;
      if (el.value) extraAttrs += ` value="${escAttr(el.value)}"`;
    }

    const childrenHtml = beforeHtml + iconChild + (await serializeChildren(el, rect)) + afterHtml;
    return `<${tag} ${geomAttrs}${extraAttrs} style="${escAttr(stylePairs.join(";"))}">${childrenHtml}</${tag}>`;
  }

  const MEDIA_OR_CONTROL_TAGS = new Set([
    "img", "svg", "canvas", "video", "iframe", "model-viewer", "object", "embed",
    "input", "textarea", "select", "button", "hr"
  ]);

  function isEmptyOverlayElement(el) {
    if (!el || el.nodeType !== Node.ELEMENT_NODE) return false;
    const tag = el.tagName.toLowerCase();
    if (MEDIA_OR_CONTROL_TAGS.has(tag)) return false;
    if (el.textContent && el.textContent.trim().length > 0) return false;
    if (el.querySelector("img, svg, canvas, video, iframe, model-viewer, input, textarea, select, button")) {
      return false;
    }
    return true;
  }

  function hasMeaningfulSiblings(el, parent) {
    for (const child of parent.children) {
      if (child === el) continue;
      const cs = window.getComputedStyle(child);
      if (cs.display === "none" || cs.visibility === "hidden" || parseFloat(cs.opacity) === 0) continue;
      const r = child.getBoundingClientRect();
      if (r.width < 1 || r.height < 1) continue;
      if (!isEmptyOverlayElement(child)) return true;
    }
    return false;
  }

  function resolvePickTarget(rawEl) {
    let cur = rawEl;
    // Promote empty full-bleed overlays / scrims / stretched-links to their enclosing container
    // when the parent holds real sibling content (e.g. hero image + overlay + text container).
    while (cur && cur.parentElement && cur.parentElement !== document.body && cur.parentElement !== document.documentElement) {
      if (!isEmptyOverlayElement(cur)) break;
      const parent = cur.parentElement;
      const r = cur.getBoundingClientRect();
      const pr = parent.getBoundingClientRect();
      const cs = window.getComputedStyle(cur);
      const isPositioned = cs.position === "absolute" || cs.position === "fixed";
      const areaRatio = pr.width * pr.height > 0 ? (r.width * r.height) / (pr.width * pr.height) : 0;
      const sameBounds =
        Math.abs(r.left - pr.left) <= 6 &&
        Math.abs(r.top - pr.top) <= 6 &&
        Math.abs(r.width - pr.width) <= 12 &&
        Math.abs(r.height - pr.height) <= 12;

      if ((sameBounds || (isPositioned && areaRatio >= 0.65)) && hasMeaningfulSiblings(cur, parent)) {
        cur = parent;
        continue;
      }
      break;
    }
    return cur;
  }

  function formatElementLabel(el) {
    const tag = el.tagName.toLowerCase();
    const id = el.id ? `#${el.id}` : "";
    let cls = "";
    if (typeof el.className === "string" && el.className.trim()) {
      const firstTwo = el.className.trim().split(/\s+/).slice(0, 2).join(".");
      cls = `.${firstTwo}`;
    }
    const r = el.getBoundingClientRect();
    return `${tag}${id || cls} · ${Math.round(r.width)}×${Math.round(r.height)}`;
  }

  function firstVisibleChild(el) {
    if (!el) return null;
    for (const child of el.children) {
      const cs = window.getComputedStyle(child);
      if (cs.display === "none" || cs.visibility === "hidden" || parseFloat(cs.opacity) === 0) continue;
      const r = child.getBoundingClientRect();
      if (r.width >= 1 && r.height >= 1) return child;
    }
    return null;
  }

  function pickElement() {
    return new Promise((resolve) => {
      const overlay = document.createElement("div");
      overlay.id = "__figcraft_picker_overlay";
      overlay.style.cssText =
        "position:fixed;pointer-events:none;border:1.5px solid #02da96;background:rgba(2,218,150,0.08);" +
        "z-index:2147483647;border-radius:2px;box-sizing:border-box;";
      document.body.appendChild(overlay);

      const badge = document.createElement("div");
      badge.id = "__figcraft_picker_badge";
      badge.style.cssText =
        "position:fixed;pointer-events:none;z-index:2147483647;padding:3px 7px;border-radius:5px;" +
        "font:600 11px/1.35 -apple-system,BlinkMacSystemFont,'SF Pro Text',sans-serif;" +
        "font-variant-numeric:tabular-nums;background:#02da96;color:#042f22;" +
        "box-shadow:0 2px 8px rgba(0,0,0,0.22);white-space:nowrap;display:none;letter-spacing:-0.01em;";
      document.body.appendChild(badge);

      let currentTarget = null;
      let historyStack = [];

      showTopBar("pick");

      const updateHighlight = (target) => {
        if (!target || target === overlay || target === badge || target.closest?.("#__figcraft_topbar")) return;
        currentTarget = target;
        const r = target.getBoundingClientRect();
        overlay.style.left = r.left + "px";
        overlay.style.top = r.top + "px";
        overlay.style.width = r.width + "px";
        overlay.style.height = r.height + "px";

        badge.textContent = formatElementLabel(target);
        badge.style.display = "block";
        const bx = Math.max(8, Math.min(window.innerWidth - badge.offsetWidth - 8, r.left));
        const by = r.top >= 30 ? r.top - 26 : Math.min(window.innerHeight - 30, r.top + 6);
        badge.style.left = bx + "px";
        badge.style.top = by + "px";
      };

      const cleanup = () => {
        document.removeEventListener("mousemove", onMove, true);
        document.removeEventListener("click", onClick, true);
        window.removeEventListener("keydown", onKeyDown, true);
        overlay.remove();
        badge.remove();
      };

      const onMove = (e) => {
        const raw = document.elementFromPoint(e.clientX, e.clientY);
        if (!raw || raw === overlay || raw === badge) return;
        const resolved = resolvePickTarget(raw);
        if (resolved !== currentTarget) {
          historyStack = [];
          updateHighlight(resolved);
        }
      };

      const onKeyDown = (e) => {
        if (e.key === "Escape") {
          e.preventDefault();
          e.stopPropagation();
          e.stopImmediatePropagation();
          cleanup();
          resolve(null);
        } else if (e.key === "Enter" && currentTarget) {
          e.preventDefault();
          e.stopPropagation();
          e.stopImmediatePropagation();
          const chosen = currentTarget;
          cleanup();
          resolve(chosen);
        } else if (e.key === "ArrowLeft") {
          e.preventDefault();
          e.stopPropagation();
          e.stopImmediatePropagation();
          if (currentTarget?.parentElement && currentTarget.parentElement !== document.documentElement) {
            historyStack.push(currentTarget);
            updateHighlight(currentTarget.parentElement);
          }
        } else if (e.key === "ArrowRight") {
          e.preventDefault();
          e.stopPropagation();
          e.stopImmediatePropagation();
          if (historyStack.length > 0) {
            updateHighlight(historyStack.pop());
          } else {
            const child = firstVisibleChild(currentTarget);
            if (child) updateHighlight(child);
          }
        }
      };

      const onClick = (e) => {
        e.preventDefault();
        e.stopPropagation();
        e.stopImmediatePropagation();
        const chosen = currentTarget || resolvePickTarget(e.target);
        cleanup();
        resolve(chosen);
      };

      document.addEventListener("mousemove", onMove, true);
      document.addEventListener("click", onClick, true);
      window.addEventListener("keydown", onKeyDown, true);
    });
  }

  async function collectEmbeddedFonts(rootEl) {
    const usedFamilies = new Set();
    const walk = (el) => {
      if (!el || el.nodeType !== Node.ELEMENT_NODE) return;
      const ff = window.getComputedStyle(el).fontFamily || "";
      const primary = ff.split(",")[0]?.trim().replace(/^["']|["']$/g, "").toLowerCase();
      if (primary) usedFamilies.add(primary);
      for (const c of el.children) walk(c);
    };
    walk(rootEl);
    if (usedFamilies.size === 0) return "";

    const fontUrls = new Set();
    for (const sheet of Array.from(document.styleSheets)) {
      let rules;
      try {
        rules = sheet.cssRules;
      } catch {
        continue;
      }
      if (!rules) continue;
      const base = sheet.href || window.location.href;
      for (const rule of Array.from(rules)) {
        if (rule.type !== CSSRule.FONT_FACE_RULE) continue;
        const fam = (rule.style.getPropertyValue("font-family") || "")
          .trim()
          .replace(/^["']|["']$/g, "")
          .toLowerCase();
        if (!usedFamilies.has(fam)) continue;
        // Skip non-Latin unicode-range subsets so they never hijack a text family
        const ur = (rule.style.getPropertyValue("unicode-range") || "").toUpperCase();
        if (ur && !ur.includes("U+0000") && !ur.includes("U+0020") && !ur.includes("U+0041") && !ur.includes("U+0-")) {
          continue;
        }
        const src = rule.style.getPropertyValue("src") || "";
        const re = /url\(["']?([^"')]+)["']?\)/gi;
        let m;
        while ((m = re.exec(src)) !== null) {
          const rawUrl = m[1];
          if (/\.(ttf|otf)(\?|#|$)/i.test(rawUrl)) {
            try {
              fontUrls.add(new URL(rawUrl, base).href);
            } catch {
              // ignore malformed url
            }
          }
        }
      }
    }

    const tags = [];
    let count = 0;
    for (const url of fontUrls) {
      if (count >= 6) break;
      const asset = await fetchAssetViaBg(url);
      if (asset?.ok && asset.dataUrl && asset.dataUrl.length < 2_000_000) {
        tags.push(`<span data-fc-font-src="${escAttr(asset.dataUrl)}" style="display:none"></span>`);
        count += 1;
      }
    }
    return tags.join("");
  }

  chrome.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
    if (msg.type !== "FIGCRAFT_CAPTURE") return;
    (async () => {
      cachedTabBitmap = null;
      if (msg.mode === "pick") {
        const target = await pickElement();
        if (!target) {
          showTopBar("err", "Capture cancelled");
          sendResponse({ html: "", ok: false, cancelled: true });
          return;
        }
        showTopBar("loading", "Capturing assets & layout…");
        // Yield one frame so the highlight overlay is gone before any captureVisibleTab call
        await new Promise((r) => requestAnimationFrame(r));
        const [fontTags, nodeHtml] = await Promise.all([
          collectEmbeddedFonts(target),
          serializeNode(target, null),
        ]);
        if (!nodeHtml || !nodeHtml.trim()) {
          showTopBar("err", "Nothing visible to capture");
          sendResponse({ html: "", ok: false });
          return;
        }
        const html = fontTags + nodeHtml;
        const ok = await copyInPage(html);
        if (ok) {
          showTopBar("ok", "Copied to clipboard — press ⌘V in FigCraft");
        } else {
          showTopBar("err", "Failed to copy to clipboard");
        }
        sendResponse({ html, ok });
      } else {
        const [fontTags, nodeHtml] = await Promise.all([
          collectEmbeddedFonts(document.body),
          serializeNode(document.body, null),
        ]);
        sendResponse({ html: fontTags + nodeHtml });
      }
      cachedTabBitmap = null;
    })();
    return true;
  });
})();
