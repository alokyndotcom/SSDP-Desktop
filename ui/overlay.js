// Overlay for picking a region of the whole virtual desktop (all monitors
// combined), like the Windows Snipping Tool. The page is prewarmed hidden and
// shown by the Rust side when the shortcut is pressed.

const tauri = window.__TAURI__;

const img = document.getElementById("shot");
const sel = document.getElementById("sel");
const sizeTag = document.getElementById("sizeTag");
const hint = document.getElementById("hint");
const shadeTop = document.getElementById("shadeTop");
const shadeBottom = document.getElementById("shadeBottom");
const shadeLeft = document.getElementById("shadeLeft");
const shadeRight = document.getElementById("shadeRight");

let start = null;
let dragging = false;
let finished = true;
let showToken = 0;

function clamp(value, min, max) {
  return Math.min(Math.max(value, min), max);
}

function setFullShade() {
  shadeTop.style.left = "0px";
  shadeTop.style.top = "0px";
  shadeTop.style.width = "100vw";
  shadeTop.style.height = "100vh";
  shadeBottom.style.width = "0px";
  shadeBottom.style.height = "0px";
  shadeLeft.style.width = "0px";
  shadeLeft.style.height = "0px";
  shadeRight.style.width = "0px";
  shadeRight.style.height = "0px";
}

function applySelection(x, y, w, h) {
  const vw = window.innerWidth;
  const vh = window.innerHeight;

  const right = clamp(x + w, 0, vw);
  const bottom = clamp(y + h, 0, vh);
  x = clamp(x, 0, vw);
  y = clamp(y, 0, vh);
  w = Math.max(0, right - x);
  h = Math.max(0, bottom - y);

  sel.style.display = w > 0 && h > 0 ? "block" : "none";
  sel.style.left = `${x}px`;
  sel.style.top = `${y}px`;
  sel.style.width = `${w}px`;
  sel.style.height = `${h}px`;

  // Dim everything outside the selection.
  shadeTop.style.left = "0px";
  shadeTop.style.top = "0px";
  shadeTop.style.width = `${vw}px`;
  shadeTop.style.height = `${y}px`;

  shadeBottom.style.left = "0px";
  shadeBottom.style.top = `${y + h}px`;
  shadeBottom.style.width = `${vw}px`;
  shadeBottom.style.height = `${Math.max(0, vh - (y + h))}px`;

  shadeLeft.style.left = "0px";
  shadeLeft.style.top = `${y}px`;
  shadeLeft.style.width = `${x}px`;
  shadeLeft.style.height = `${h}px`;

  shadeRight.style.left = `${x + w}px`;
  shadeRight.style.top = `${y}px`;
  shadeRight.style.width = `${Math.max(0, vw - (x + w))}px`;
  shadeRight.style.height = `${h}px`;

  if (w >= 4 && h >= 4) {
    sizeTag.textContent = `${Math.round(w)} × ${Math.round(h)}`;
    sizeTag.style.display = "block";

    const tagWidth = 90;
    const tagLeft = clamp(x + w / 2 - tagWidth / 2, 6, vw - tagWidth - 6);
    const above = y - 30;
    sizeTag.style.left = `${tagLeft}px`;
    sizeTag.style.top = `${above >= 6 ? above : clamp(y + 8, 6, vh - 28)}px`;
  } else {
    sizeTag.style.display = "none";
  }
}

function currentRect(clientX, clientY) {
  const x1 = clamp(start.x, 0, window.innerWidth);
  const y1 = clamp(start.y, 0, window.innerHeight);
  const x2 = clamp(clientX, 0, window.innerWidth);
  const y2 = clamp(clientY, 0, window.innerHeight);
  return {
    x: Math.min(x1, x2),
    y: Math.min(y1, y2),
    w: Math.abs(x2 - x1),
    h: Math.abs(y2 - y1),
  };
}

async function cancel() {
  if (finished) return;
  finished = true;
  dragging = false;
  try {
    if (tauri) await tauri.core.invoke("cancel_selection");
  } catch (err) {
    console.error("cancel_selection failed", err);
  }
}

async function complete(x, y, w, h) {
  if (finished) return;
  finished = true;
  dragging = false;
  let result = null;
  try {
    if (!tauri) throw new Error("Overlay not connected to Tauri");
    result = await tauri.core.invoke("complete_selection", {
      x,
      y,
      w,
      h,
      viewportW: window.innerWidth,
      viewportH: window.innerHeight,
    });
  } catch (err) {
    console.error("complete_selection failed", err);
    return;
  }
  if (!result || !result.image_base64) return;
  void (async () => {
    try {
      const uploaded = await ssdpUploadImage(
        result.image_base64,
        result.width,
        result.height,
        result.mime_type || "image/png",
      );
      if (!uploaded) return;
      await tauri.core.invoke("copy_text", { text: uploaded.url });
      try {
        await tauri.event.emit("screenshot-uploaded", {
          url: uploaded.url,
          viewerUrl: uploaded.viewerUrl || null,
        });
      } catch {
        // settings window may be closed; clipboard is the source of truth
      }
    } catch (err) {
      console.error("upload failed", err);
      let savedOffline = false;
      try {
        await tauri.core.invoke("save_offline_copy", { imageBase64: result.image_base64 });
        savedOffline = true;
      } catch (saveErr) {
        console.error("offline fallback failed", saveErr);
      }
      if (!savedOffline && tauri) {
        tauri.event
          .emit("screenshot-upload-error", (err && err.message) || String(err))
          .catch(() => {});
      }
    }
  })();
}

async function loadSnapshot(token) {
  try {
    if (!tauri) return;
    const dataUrl = await tauri.core.invoke("get_overlay_snapshot");
    if (token !== showToken || finished) return;
    img.src = dataUrl;
  } catch (err) {
    // "No screenshot available" just means no selection is active.
    console.debug("snapshot not available", err);
  }
}

function resetForShow() {
  showToken += 1;
  const token = showToken;
  finished = false;
  dragging = false;
  start = null;
  sel.style.display = "none";
  sizeTag.style.display = "none";
  hint.classList.remove("hidden");
  setFullShade();
  loadSnapshot(token);
}

if (tauri) {
  tauri.event.listen("overlay-show", () => resetForShow());
  // Fallback: if the overlay was triggered before this page finished loading.
  loadSnapshot(showToken);
} else {
  hint.textContent = "This window must be opened by SSDP";
}

window.addEventListener("mousedown", (event) => {
  if (event.button !== 0 || finished) return;
  dragging = true;
  start = { x: event.clientX, y: event.clientY };
  hint.classList.add("hidden");
  applySelection(event.clientX, event.clientY, 0, 0);
});

window.addEventListener("mousemove", (event) => {
  if (!dragging || !start) return;
  const rect = currentRect(event.clientX, event.clientY);
  applySelection(rect.x, rect.y, rect.w, rect.h);
});

window.addEventListener("mouseup", (event) => {
  if (!dragging || !start || event.button !== 0) return;
  dragging = false;
  const rect = currentRect(event.clientX, event.clientY);
  if (rect.w < 4 || rect.h < 4) {
    cancel();
    return;
  }
  complete(rect.x, rect.y, rect.w, rect.h);
});

window.addEventListener("keydown", (event) => {
  if (event.key === "Escape") {
    event.preventDefault();
    cancel();
  }
});

window.addEventListener("contextmenu", (event) => {
  event.preventDefault();
  cancel();
});

setFullShade();
