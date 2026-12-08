chrome.action.onClicked.addListener(async (tab) => {
  if (!tab?.id) return;
  try {
    await chrome.scripting.executeScript({
      target: { tabId: tab.id },
      files: ["content.js"],
    });
    chrome.tabs.sendMessage(tab.id, { type: "FIGCRAFT_CAPTURE", mode: "pick" });
  } catch {
    // Restricted chrome:// or extension pages cannot be scripted
  }
});

chrome.runtime.onMessage.addListener((msg, sender, sendResponse) => {
  if (msg.type === "FIGCRAFT_CAPTURE_VISIBLE_TAB") {
    const windowId = sender?.tab?.windowId ?? null;
    chrome.tabs.captureVisibleTab(windowId, { format: "png" }, (dataUrl) => {
      if (chrome.runtime.lastError || !dataUrl) {
        sendResponse({ ok: false });
      } else {
        sendResponse({ ok: true, dataUrl });
      }
    });
    return true;
  }

  if (msg.type !== "FIGCRAFT_FETCH_ASSET" || !msg.url) return;

  (async () => {
    try {
      const res = await fetch(msg.url);
      if (!res.ok) {
        sendResponse({ ok: false });
        return;
      }
      const contentType = (res.headers.get("content-type") || "").toLowerCase();
      if (contentType.includes("image/svg") || msg.url.toLowerCase().endsWith(".svg")) {
        const svgText = await res.text();
        sendResponse({ ok: true, kind: "svg", text: svgText });
        return;
      }
      const buf = await res.arrayBuffer();
      const bytes = new Uint8Array(buf);
      let binary = "";
      const chunk = 0x8000;
      for (let i = 0; i < bytes.length; i += chunk) {
        binary += String.fromCharCode.apply(null, bytes.subarray(i, i + chunk));
      }
      const mime = contentType.split(";")[0] || "image/png";
      sendResponse({ ok: true, kind: "dataUrl", dataUrl: `data:${mime};base64,${btoa(binary)}` });
    } catch {
      sendResponse({ ok: false });
    }
  })();

  return true;
});
