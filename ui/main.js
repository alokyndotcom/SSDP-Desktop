const tauri = window.__TAURI__;

const saveBtn = document.getElementById("saveBtn");
const shortcutError = document.getElementById("shortcutError");
const versionEl = document.getElementById("version");
const authStateEl = document.getElementById("authState");
const accountSubEl = document.getElementById("accountSub");
const heartbeatMetaEl = document.getElementById("heartbeatMeta");
const expirySelect = document.getElementById("expiry");
const accountError = document.getElementById("accountError");
const connectBtn = document.getElementById("connectBtn");
const disconnectBtn = document.getElementById("disconnectBtn");
const offlineDirInput = document.getElementById("offlineDir");
const saveOfflineBtn = document.getElementById("saveOfflineBtn");
const offlineError = document.getElementById("offlineError");
const supportBtn = document.getElementById("supportBtn");
const toastEl = document.getElementById("toast");
const contentEl = document.querySelector(".content");

const shortcutDisplay = document.getElementById("shortcutDisplay");
const shortcutValue = document.getElementById("shortcutValue");
const shortcutMeta = document.getElementById("shortcutMeta");
const recordShortcutBtn = document.getElementById("recordShortcutBtn");
const cloudShortcutDisplay = document.getElementById("cloudShortcutDisplay");
const cloudShortcutValue = document.getElementById("cloudShortcutValue");
const cloudShortcutMeta = document.getElementById("cloudShortcutMeta");
const recordCloudShortcutBtn = document.getElementById("recordCloudShortcutBtn");
const clearCloudShortcutBtn = document.getElementById("clearCloudShortcutBtn");
const saveCloudShortcutBtn = document.getElementById("saveCloudShortcutBtn");
const cloudShortcutError = document.getElementById("cloudShortcutError");

const autostartToggle = document.getElementById("autostartToggle");
const autostartError = document.getElementById("autostartError");
const cloudSendingToggle = document.getElementById("cloudSendingToggle");
const adminCard = document.getElementById("adminCard");
const restartAdminBtn = document.getElementById("restartAdminBtn");
const adminError = document.getElementById("adminError");

const updateStatus = document.getElementById("updateStatus");
const updateNotes = document.getElementById("updateNotes");
const updateAutoNote = document.getElementById("updateAutoNote");
const checkUpdatesBtn = document.getElementById("checkUpdatesBtn");
const installUpdateBtn = document.getElementById("installUpdateBtn");
const restartAppBtn = document.getElementById("restartAppBtn");
const updateProgress = document.getElementById("updateProgress");
const updateProgressBar = document.getElementById("updateProgressBar");

let toastTimer = null;
let pollTimer = null;
let connecting = false;
let disconnecting = false;
let pollFailures = 0;

let loggedIn = false;
let accountEmail = "";
let connection = "offline";
let lastHeartbeatAt = null;
let heartbeatTimer = null;
let heartbeatInFlight = false;
let heartbeatGeneration = 0;
const HEARTBEAT_INTERVAL_MS = 30 * 60 * 1000;

let savedShortcut = "PrintScreen";
let savedCloudShortcut = "";
let recorder = null;
let cloudRecorder = null;
let autostartEnabled = false;
let autostartBusy = false;
let cloudSending = true;
let cloudSendingBusy = false;
let offlinePickBusy = false;
let runtimeStatus = { is_windows: false, is_elevated: false };
let restartAdminBusy = false;

let smoothTarget = null;
let smoothRaf = 0;
let smoothWheelBound = false;

function enableSmoothWheelScroll() {
  if (!contentEl || smoothWheelBound) return;
  if (window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  smoothWheelBound = true;

  const stop = () => {
    if (smoothRaf) {
      cancelAnimationFrame(smoothRaf);
      smoothRaf = 0;
    }
    smoothTarget = null;
  };

  const step = () => {
    if (!contentEl || smoothTarget === null) {
      smoothRaf = 0;
      return;
    }
    const current = contentEl.scrollTop;
    const max = Math.max(0, contentEl.scrollHeight - contentEl.clientHeight);
    const clampedTarget = Math.max(0, Math.min(max, smoothTarget));
    const diff = clampedTarget - current;
    if (Math.abs(diff) < 0.5) {
      contentEl.scrollTop = clampedTarget;
      smoothRaf = 0;
      smoothTarget = null;
      return;
    }
    contentEl.scrollTop = current + diff * 0.26;
    smoothRaf = requestAnimationFrame(step);
  };

  contentEl.addEventListener(
    "wheel",
    (event) => {
      if (event.ctrlKey || !event.deltaY) return;
      const max = contentEl.scrollHeight - contentEl.clientHeight;
      if (max <= 0) return;
      let delta = event.deltaY;
      if (event.deltaMode === 1) delta *= 16;
      else if (event.deltaMode === 2) delta *= contentEl.clientHeight;
      if (!delta) return;
      event.preventDefault();
      const base = smoothTarget === null ? contentEl.scrollTop : smoothTarget;
      smoothTarget = Math.max(0, Math.min(max, base + delta));
      if (!smoothRaf) smoothRaf = requestAnimationFrame(step);
    },
    { passive: false },
  );

  contentEl.addEventListener("pointerdown", stop);
  contentEl.addEventListener("touchstart", stop, { passive: true });
  window.addEventListener("keydown", stop);
}

function showToast(message, kind = "") {
  toastEl.textContent = message;
  toastEl.className = `toast show ${kind}`.trim();
  if (toastTimer) clearTimeout(toastTimer);
  toastTimer = setTimeout(() => {
    toastEl.className = "toast";
  }, 3000);
}

function clockLabel(date) {
  return date.toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hour12: false,
  });
}

function shortcutRecordersBusy() {
  return Boolean(
    (recorder && (recorder.isRecording() || recorder.isBusy())) ||
      (cloudRecorder && (cloudRecorder.isRecording() || cloudRecorder.isBusy())),
  );
}

function syncSaveButtons() {
  const busy = shortcutRecordersBusy();
  saveBtn.disabled = connecting || busy;
  if (saveCloudShortcutBtn) saveCloudShortcutBtn.disabled = connecting || busy;
  if (saveOfflineBtn) saveOfflineBtn.disabled = connecting;
}

function renderAccount() {
  authStateEl.classList.remove("status-on", "status-off");
  if (!loggedIn) {
    authStateEl.textContent = "Logged out";
    authStateEl.classList.add("status-off");
    accountSubEl.textContent = "Sign in with your browser to connect this app.";
    heartbeatMetaEl.textContent = "Offline saving - connect to upload automatically.";
  } else if (connection === "online") {
    authStateEl.textContent = "Connected";
    authStateEl.classList.add("status-on");
    accountSubEl.textContent = `${accountEmail} - ${cloudSending ? "Online saving" : "Cloud sending off"}`;
    heartbeatMetaEl.textContent = lastHeartbeatAt
      ? `Heartbeat OK at ${clockLabel(lastHeartbeatAt)}`
      : cloudSending
        ? "Online saving"
        : "Connected - cloud sending is off";
  } else if (connection === "offline") {
    authStateEl.textContent = "Offline";
    authStateEl.classList.add("status-off");
    accountSubEl.textContent = `${accountEmail} - Offline saving`;
    heartbeatMetaEl.textContent = lastHeartbeatAt
      ? `Cannot reach ssdp.cc - last check ${clockLabel(lastHeartbeatAt)}`
      : "Cannot reach ssdp.cc - retrying...";
  } else {
    authStateEl.textContent = "Checking...";
    authStateEl.classList.add("status-off");
    accountSubEl.textContent = accountEmail || "Connected";
    heartbeatMetaEl.textContent = "Checking connection...";
  }
  connectBtn.classList.toggle("hidden", loggedIn);
  disconnectBtn.classList.toggle("hidden", !loggedIn);
  if (loggedIn) {
    stopConnecting();
  }
}

function stopHeartbeat() {
  heartbeatGeneration += 1;
  heartbeatInFlight = false;
  if (heartbeatTimer) {
    clearTimeout(heartbeatTimer);
    heartbeatTimer = null;
  }
}

function scheduleHeartbeat(delay) {
  if (!tauri || !loggedIn) return;
  if (heartbeatTimer) clearTimeout(heartbeatTimer);
  heartbeatTimer = setTimeout(() => {
    heartbeatTimer = null;
    void runHeartbeat();
  }, delay);
}

async function runHeartbeat() {
  if (!tauri || !loggedIn) return;
  const generation = ++heartbeatGeneration;
  heartbeatInFlight = true;
  try {
    await ssdpHeartbeat();
    if (generation !== heartbeatGeneration || !loggedIn) return;
    connection = "online";
    lastHeartbeatAt = new Date();
    renderAccount();
    scheduleHeartbeat(HEARTBEAT_INTERVAL_MS);
  } catch (err) {
    if (generation !== heartbeatGeneration || !loggedIn) return;
    if (err && err.code === "auth") {
      const settings = await tauri.core.invoke("get_settings").catch(() => null);
      if (generation !== heartbeatGeneration) return;
      if (!settings || !settings.logged_in) {
        stopHeartbeat();
        setAuthState(false);
        showToast("Session expired - disconnected", "error");
        return;
      }
    }
    connection = "offline";
    lastHeartbeatAt = new Date();
    renderAccount();
    scheduleHeartbeat(HEARTBEAT_INTERVAL_MS);
  } finally {
    if (generation === heartbeatGeneration) heartbeatInFlight = false;
  }
}

function startHeartbeat() {
  if (!tauri || !loggedIn) return;
  stopHeartbeat();
  connection = "checking";
  lastHeartbeatAt = null;
  renderAccount();
  void runHeartbeat();
}

function markConnection(online) {
  if (!tauri || !loggedIn) return;
  stopHeartbeat();
  connection = online ? "online" : "offline";
  lastHeartbeatAt = new Date();
  renderAccount();
  scheduleHeartbeat(HEARTBEAT_INTERVAL_MS);
}

function setAuthState(nextLoggedIn, email = "") {
  const nextEmail = nextLoggedIn ? email || accountEmail || "" : "";
  const identityChanged = nextLoggedIn !== loggedIn || (nextLoggedIn && nextEmail !== accountEmail);
  loggedIn = !!nextLoggedIn;
  accountEmail = nextEmail;

  if (!loggedIn) {
    connection = "offline";
    lastHeartbeatAt = null;
    stopHeartbeat();
    renderAccount();
    return;
  }

  if (identityChanged) {
    startHeartbeat();
  } else {
    renderAccount();
    if (!heartbeatTimer && !heartbeatInFlight) startHeartbeat();
  }
}

function renderShortcutError(err) {
  if (err) {
    shortcutError.textContent = err;
    shortcutError.classList.remove("hidden");
  } else {
    shortcutError.textContent = "";
    shortcutError.classList.add("hidden");
  }
}

function renderCloudShortcutError(err) {
  if (err) {
    cloudShortcutError.textContent = err;
    cloudShortcutError.classList.remove("hidden");
  } else {
    cloudShortcutError.textContent = "";
    cloudShortcutError.classList.add("hidden");
  }
}

function renderOfflineError(err) {
  if (err) {
    offlineError.textContent = err;
    offlineError.classList.remove("hidden");
  } else {
    offlineError.textContent = "";
    offlineError.classList.add("hidden");
  }
}

function renderAutostartError(err) {
  if (err) {
    autostartError.textContent = err;
    autostartError.classList.remove("hidden");
  } else {
    autostartError.textContent = "";
    autostartError.classList.add("hidden");
  }
}

function renderAutostart() {
  autostartToggle.setAttribute("aria-checked", autostartEnabled ? "true" : "false");
  autostartToggle.disabled = autostartBusy || connecting;
}

function renderCloudSending() {
  cloudSendingToggle.setAttribute("aria-checked", cloudSending ? "true" : "false");
  cloudSendingToggle.disabled = cloudSendingBusy || connecting;
}

function renderAdminError(err) {
  if (err) {
    adminError.textContent = err;
    adminError.classList.remove("hidden");
  } else {
    adminError.textContent = "";
    adminError.classList.add("hidden");
  }
}

function renderAdminCard() {
  const needsAdmin = runtimeStatus.is_windows && !runtimeStatus.is_elevated;
  adminCard.classList.toggle("hidden", !needsAdmin);
  restartAdminBtn.disabled = restartAdminBusy || connecting;
  restartAdminBtn.textContent = restartAdminBusy ? "Restarting..." : "Restart as administrator";
}

async function loadRuntimeStatus() {
  if (!tauri) return;
  try {
    runtimeStatus = await tauri.core.invoke("get_runtime_status");
  } catch {
    runtimeStatus = { is_windows: false, is_elevated: false };
  }
  renderAdminCard();
}

async function restartAsAdmin() {
  if (!tauri || restartAdminBusy) return;
  restartAdminBusy = true;
  renderAdminError(null);
  renderAdminCard();
  try {
    await tauri.core.invoke("restart_as_admin");
  } catch (err) {
    const message = typeof err === "string" ? err : (err && err.message) || String(err);
    renderAdminError(message);
    showToast("Could not restart as administrator", "error");
    restartAdminBusy = false;
    renderAdminCard();
  }
}

async function toggleCloudSending() {
  if (!tauri || cloudSendingBusy) return;
  const next = !cloudSending;
  cloudSending = next;
  cloudSendingBusy = true;
  renderCloudSending();
  const ok = await savePreferences({
    usePendingShortcut: false,
    preserveShortcutPending: true,
    usePendingCloudShortcut: false,
    preserveCloudPending: true,
    silent: true,
  });
  cloudSendingBusy = false;
  if (ok) {
    showToast(next ? "Cloud sending on" : "Cloud sending off - captures stay local", "ok");
  } else {
    cloudSending = !next;
    showToast("Could not update cloud sending", "error");
  }
  renderCloudSending();
}

async function loadAutostart() {
  if (!tauri) return;
  try {
    autostartEnabled = await tauri.core.invoke("get_autostart");
    renderAutostartError(null);
  } catch (err) {
    renderAutostartError(typeof err === "string" ? err : (err && err.message) || String(err));
  }
  renderAutostart();
}

async function toggleAutostart() {
  if (!tauri || autostartBusy) return;
  const next = !autostartEnabled;
  autostartBusy = true;
  renderAutostartError(null);
  renderAutostart();
  try {
    autostartEnabled = await tauri.core.invoke("set_autostart", { enabled: next });
    showToast(
      autostartEnabled ? "SSDP will start when you sign in" : "SSDP will not start automatically",
      "ok",
    );
  } catch (err) {
    renderAutostartError(typeof err === "string" ? err : (err && err.message) || String(err));
    showToast("Could not update startup setting", "error");
  } finally {
    autostartBusy = false;
    renderAutostart();
  }
}

function renderAccountError(err) {
  if (err) {
    accountError.textContent = err;
    accountError.classList.remove("hidden");
  } else {
    accountError.textContent = "";
    accountError.classList.add("hidden");
  }
}

function setConnecting(value) {
  connecting = value;
  connectBtn.disabled = value;
  connectBtn.textContent = value ? "Waiting for approval…" : "Connect with SSDP";
  syncSaveButtons();
  renderAutostart();
  renderCloudSending();
  renderAdminCard();
}

function stopPolling() {
  if (pollTimer) {
    clearTimeout(pollTimer);
    pollTimer = null;
  }
}

function stopConnecting(message) {
  stopPolling();
  pollFailures = 0;
  if (connecting) setConnecting(false);
  if (message) {
    renderAccountError(message);
    showToast(message, "error");
  }
}

function applySettings(
  settings,
  { preserveShortcutPending = false, preserveCloudPending = false } = {},
) {
  savedShortcut = settings.shortcut || "PrintScreen";
  savedCloudShortcut = settings.cloud_sending_shortcut || "";
  recorder.setCurrent(savedShortcut, { preservePending: preserveShortcutPending });
  cloudRecorder.setCurrent(savedCloudShortcut, { preservePending: preserveCloudPending });
  expirySelect.value = settings.expiry || "never";
  cloudSending = settings.cloud_sending !== false;
  renderCloudSending();
  if (offlineDirInput) offlineDirInput.value = settings.offline_save_dir || "";
  versionEl.textContent = `v${settings.version || "0.3.19"}`;
  renderShortcutError(settings.shortcut_error);
  renderCloudShortcutError(null);
  renderOfflineError(null);
  setAuthState(!!settings.logged_in, settings.account_email || "");
}

async function loadSettings() {
  if (!tauri) {
    renderShortcutError("Tauri bridge not available - open this window through the app.");
    return false;
  }
  try {
    const settings = await tauri.core.invoke("get_settings");
    applySettings(settings);
    await loadAutostart();
    await loadRuntimeStatus();
    return true;
  } catch (err) {
    renderShortcutError(String(err));
    return false;
  }
}

async function chooseOfflineFolder() {
  if (!tauri || offlinePickBusy) return;
  offlinePickBusy = true;
  renderOfflineError(null);
  try {
    const picked = await tauri.core.invoke("pick_offline_folder");
    if (picked) {
      if (offlineDirInput) offlineDirInput.value = picked;
      await savePreferences({
        usePendingShortcut: false,
        preserveShortcutPending: true,
        usePendingCloudShortcut: false,
        preserveCloudPending: true,
        successToast: "Offline folder saved",
      });
    }
  } catch (err) {
    const message = typeof err === "string" ? err : (err && err.message) || String(err);
    renderOfflineError(message);
    showToast("Could not open folder picker", "error");
  } finally {
    offlinePickBusy = false;
  }
}

async function savePreferences(options = {}) {
  if (!tauri) return false;
  if (shortcutRecordersBusy()) return false;
  renderShortcutError(null);
  renderCloudShortcutError(null);
  renderOfflineError(null);

  const usePendingShortcut = options.usePendingShortcut !== false;
  const shortcut = usePendingShortcut ? recorder.shortcutToSave() : savedShortcut;
  const usePendingCloudShortcut = options.usePendingCloudShortcut !== false;
  const cloudSendingShortcut = usePendingCloudShortcut
    ? cloudRecorder.shortcutToSave()
    : savedCloudShortcut;
  const offline_save_dir = offlineDirInput ? offlineDirInput.value.trim() : "";
  const buttons = [saveBtn, saveCloudShortcutBtn, saveOfflineBtn].filter(Boolean);
  const wasDisabled = buttons.map((button) => button.disabled);
  buttons.forEach((button) => {
    button.disabled = true;
  });

  try {
    const settings = await tauri.core.invoke("save_settings", {
      shortcut,
      expiry: expirySelect.value,
      cloudSending,
      cloudSendingShortcut,
      offlineSaveDir: offline_save_dir,
    });
    applySettings(settings, {
      preserveShortcutPending: options.preserveShortcutPending === true && recorder.hasPending(),
      preserveCloudPending: options.preserveCloudPending === true && cloudRecorder.hasPending(),
    });
    if (!options.silent) showToast(options.successToast || "Settings saved", "ok");
    return true;
  } catch (err) {
    const message = typeof err === "string" ? err : (err && err.message) || String(err);
    if (/offline|folder/i.test(message)) {
      renderOfflineError(message);
    } else if (/cloud sending shortcut/i.test(message)) {
      renderCloudShortcutError(message);
    } else {
      renderShortcutError(message);
    }
    showToast("Settings not saved", "error");
    return false;
  } finally {
    buttons.forEach((button, index) => {
      button.disabled = wasDisabled[index];
    });
    syncSaveButtons();
  }
}

async function connect() {
  if (!tauri || connecting) return;
  stopPolling();
  renderAccountError(null);
  setConnecting(true);

  try {
    let response;
    try {
      response = await fetch(`${SSDP_API}/api/auth/device/start`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          client_name: "SSDP",
          client_version: versionEl.textContent.replace(/^v/, ""),
        }),
      });
    } catch {
      throw new Error("Could not reach ssdp.cc. Check your connection.");
    }
    const data = await response.json().catch(() => null);
    if (!response.ok || !data || !data.device_code) {
      throw new Error((data && data.error) || `Could not start login (${response.status})`);
    }

    accountSubEl.textContent = `Waiting for approval - code ${data.user_code}`;
    try {
      await tauri.core.invoke("open_url", { url: data.verification_uri });
    } catch (err) {
      throw new Error((err && err.message) || "Could not open browser");
    }

    const interval = Math.max(5000, (data.interval || 5) * 1000);
    const deadline = Date.now() + (data.expires_in || 600) * 1000;
    pollFailures = 0;

    const poll = async () => {
      if (!connecting) return;
      if (Date.now() > deadline) {
        stopConnecting("Connection request expired. Try again.");
        return;
      }
      try {
        const r = await fetch(`${SSDP_API}/api/auth/device/poll`, {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ device_code: data.device_code }),
        });
        const d = await r.json().catch(() => null);
        if (r.status === 429) {
          pollTimer = setTimeout(poll, interval * 2);
          return;
        }
        if (!r.ok) throw new Error((d && d.error) || `Request failed (${r.status})`);
        pollFailures = 0;

        if (d.status === "approved") {
          stopPolling();
          const next = await ssdpSaveTokensFromResponse(d);
          applySettings(next);
          renderAccountError(null);
          setConnecting(false);
          showToast("Connected to SSDP", "ok");
          return;
        }
        if (d.status === "denied") {
          stopConnecting("Connection request was denied.");
          return;
        }
        if (d.status === "expired") {
          stopConnecting("Connection request expired. Try again.");
          return;
        }
        pollTimer = setTimeout(poll, interval);
      } catch (err) {
        pollFailures += 1;
        if (pollFailures >= 3) {
          stopConnecting((err && err.message) || "Connection failed.");
          return;
        }
        pollTimer = setTimeout(poll, interval);
      }
    };
    pollTimer = setTimeout(poll, interval);
  } catch (err) {
    stopConnecting((err && err.message) || String(err));
  }
}

async function disconnect() {
  if (!tauri || disconnecting) return;
  disconnecting = true;
  disconnectBtn.disabled = true;
  stopConnecting();
  renderAccountError(null);
  try {
    await ssdpLogout();
  } catch {
    // local tokens are cleared in ssdpLogout
  }
  const settings = await tauri.core.invoke("get_settings").catch(() => null);
  if (settings) {
    applySettings(settings);
  } else {
    setAuthState(false);
  }
  setAuthState(false);
  disconnecting = false;
  disconnectBtn.disabled = false;
  showToast("Disconnected");
}

enableSmoothWheelScroll();

recorder = window.SSDPShortcutRecorder.create({
  tauri,
  elements: {
    display: shortcutDisplay,
    value: shortcutValue,
    meta: shortcutMeta,
    recordBtn: recordShortcutBtn,
  },
  onError: (message) => renderShortcutError(message),
  onStateChange: () => {
    if (recorder) syncSaveButtons();
  },
});

cloudRecorder = window.SSDPShortcutRecorder.create({
  tauri,
  elements: {
    display: cloudShortcutDisplay,
    value: cloudShortcutValue,
    meta: cloudShortcutMeta,
    recordBtn: recordCloudShortcutBtn,
    clearBtn: clearCloudShortcutBtn,
  },
  defaultValue: "",
  allowEmpty: true,
  onError: (message) => renderCloudShortcutError(message),
  onStateChange: () => {
    if (cloudRecorder) syncSaveButtons();
  },
});

const updater = window.SSDPUpdater.create({
  tauri,
  elements: {
    status: updateStatus,
    notes: updateNotes,
    autoNote: updateAutoNote,
    checkBtn: checkUpdatesBtn,
    installBtn: installUpdateBtn,
    restartBtn: restartAppBtn,
    progress: updateProgress,
    progressBar: updateProgressBar,
  },
});

saveBtn.addEventListener("click", () => savePreferences());
if (saveCloudShortcutBtn) {
  saveCloudShortcutBtn.addEventListener("click", () => savePreferences());
}
if (saveOfflineBtn) {
  saveOfflineBtn.addEventListener("click", () =>
    savePreferences({
      usePendingShortcut: false,
      preserveShortcutPending: true,
      usePendingCloudShortcut: false,
      preserveCloudPending: true,
      successToast: "Offline folder saved",
    }),
  );
}
if (supportBtn) {
  supportBtn.addEventListener("click", async () => {
    if (!tauri) {
      showToast("Support is unavailable in preview mode", "error");
      return;
    }
    try {
      await tauri.core.invoke("open_url", { url: "https://docs.ssdp.cc/faq" });
    } catch (err) {
      showToast((err && err.message) || "Could not open support page", "error");
    }
  });
}
connectBtn.addEventListener("click", connect);
disconnectBtn.addEventListener("click", disconnect);
autostartToggle.addEventListener("click", () => void toggleAutostart());
cloudSendingToggle.addEventListener("click", () => void toggleCloudSending());
restartAdminBtn.addEventListener("click", () => void restartAsAdmin());

if (offlineDirInput) {
  offlineDirInput.addEventListener("click", () => void chooseOfflineFolder());
  offlineDirInput.addEventListener("keydown", (event) => {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      void chooseOfflineFolder();
    }
  });
}

expirySelect.addEventListener("change", () => {
  void savePreferences({
    silent: true,
    usePendingShortcut: false,
    preserveShortcutPending: true,
    usePendingCloudShortcut: false,
    preserveCloudPending: true,
  }).then(() => showToast("Image expiry saved", "ok"));
});

async function wireEvents() {
  if (!tauri) return;
  const { listen } = tauri.event;

  await listen("focus-connect", () => {
    if (!connecting) connectBtn.focus();
  });

  await listen("screenshot-copied", () => {
    if (!loggedIn) showToast("Screenshot copied to clipboard", "ok");
  });

  await listen("screenshot-saved-offline", (event) => {
    if (cloudSending) markConnection(false);
    const path = event.payload ? String(event.payload) : "";
    const prefix = cloudSending ? "Saved offline" : "Saved";
    showToast(path ? `${prefix}: ${path}` : prefix, "ok");
  });

  await listen("screenshot-offline-error", (event) => {
    const message = event.payload ? String(event.payload) : "Could not save offline copy";
    showToast(`Offline save failed: ${message}`, "error");
  });

  await listen("screenshot-uploaded", (event) => {
    markConnection(true);
    const url = event.payload && event.payload.url ? event.payload.url : "";
    showToast(url ? `Link copied: ${url}` : "Link copied to clipboard", "ok");
  });

  await listen("screenshot-upload-error", (event) => {
    markConnection(false);
    const message = event.payload ? String(event.payload) : "Upload failed";
    showToast(`Upload failed: ${message}`, "error");
  });

  await listen("screenshot-error", (event) => {
    showToast(`Screenshot failed: ${event.payload}`, "error");
  });

  await listen("cloud-sending-changed", (event) => {
    cloudSending = Boolean(event.payload);
    renderCloudSending();
    renderAccount();
    showToast(cloudSending ? "Cloud sending on" : "Cloud sending off - captures stay local", "ok");
  });

  await listen("auth-changed", async (event) => {
    if (!event.payload) {
      stopPolling();
      stopHeartbeat();
      setConnecting(false);
      setAuthState(false);
      showToast("Disconnected");
    } else {
      const settings = await tauri.core.invoke("get_settings").catch(() => null);
      if (settings) applySettings(settings);
    }
  });

  await listen("update-progress", (event) => {
    updater.handleProgress(event.payload);
  });

  await listen("check-updates", () => {
    void updater.check();
  });
}

loadSettings().then((ok) => {
  if (ok && tauri) {
    window.setTimeout(() => {
      void updater.check({ auto: true });
    }, 800);
  }
});
wireEvents();
