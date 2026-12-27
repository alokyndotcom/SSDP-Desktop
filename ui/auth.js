// Shared SSDP auth + upload helpers (loaded before main.js / overlay.js).

const SSDP_API = "https://ssdp.cc";
let ssdpRefreshPromise = null;

function ssdpInvoke(cmd, args) {
  return window.__TAURI__.core.invoke(cmd, args);
}

async function ssdpGetSettings() {
  return ssdpInvoke("get_settings");
}

function ssdpAccountLabel(user) {
  if (!user) return "";
  if (typeof user.username === "string" && user.username) return `@${user.username}`;
  if (typeof user.email === "string" && user.email) return user.email;
  return "Phrase key account";
}

async function ssdpSaveTokensFromResponse(data, fallbackEmail = "") {
  const now = Date.now();
  return ssdpInvoke("save_tokens", {
    accessToken: data.access_token || "",
    refreshToken: data.refresh_token || "",
    accessExpiresAt: data.access_expires_at || now + (data.expires_in || 3600) * 1000,
    refreshExpiresAt: data.refresh_expires_at || now + (data.refresh_expires_in || 90 * 24 * 3600) * 1000,
    email: ssdpAccountLabel(data.user) || fallbackEmail || "",
  });
}

async function ssdpClearTokens() {
  try {
    await ssdpInvoke("save_tokens", {
      accessToken: "",
      refreshToken: "",
      accessExpiresAt: 0,
      refreshExpiresAt: 0,
      email: "",
    });
  } catch {
    // ignore
  }
}

async function ssdpRefreshTokens() {
  const settings = await ssdpGetSettings();
  if (!settings.refresh_token) throw new Error("Not connected");

  let response;
  try {
    response = await fetch(`${SSDP_API}/api/auth/refresh`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ refresh_token: settings.refresh_token }),
    });
  } catch {
    const err = new Error("Could not reach ssdp.cc");
    err.code = "offline";
    throw err;
  }
  const data = await response.json().catch(() => null);
  if (response.status === 429) {
    const err = new Error((data && data.error) || "Too many requests. Retrying shortly.");
    err.code = "rate_limited";
    throw err;
  }
  if (response.status >= 500) {
    const err = new Error((data && data.error) || "SSDP is temporarily unavailable.");
    err.code = "offline";
    throw err;
  }
  if (!response.ok || !data || !data.access_token || !data.refresh_token) {
    const terminal = response.status === 400 || response.status === 401 || response.status === 403;
    if (terminal) await ssdpClearTokens();
    const err = new Error((data && data.error) || "Session expired. Reconnect the app.");
    err.code = terminal ? "auth" : "offline";
    throw err;
  }
  await ssdpSaveTokensFromResponse(data, settings.account_email || "");
  return data.access_token;
}

async function ssdpEnsureAccessToken(force = false) {
  const settings = await ssdpGetSettings();
  if (!settings.logged_in || !settings.refresh_token) return null;
  if (
    !force &&
    settings.access_token &&
    settings.access_expires_at &&
    settings.access_expires_at > Date.now() + 30_000
  ) {
    return settings.access_token;
  }
  if (!ssdpRefreshPromise) {
    ssdpRefreshPromise = ssdpRefreshTokens().finally(() => {
      ssdpRefreshPromise = null;
    });
  }
  return ssdpRefreshPromise;
}

function ssdpBase64ToBlob(base64, type) {
  const binary = atob(base64);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) bytes[i] = binary.charCodeAt(i);
  return new Blob([bytes], { type });
}

async function ssdpUploadImage(imageBase64, width, height, mimeType = "image/png") {
  if (!imageBase64) return null;
  const type = mimeType || "image/png";
  const extension = type === "image/webp" ? "webp" : type === "image/jpeg" ? "jpg" : "png";
  const filename = `screenshot.${extension}`;
  const settings = await ssdpGetSettings();
  const expiry = settings.expiry || "never";
  const form = new FormData();
  form.append("file", ssdpBase64ToBlob(imageBase64, type), filename);
  form.append("filename", filename);
  form.append("width", String(width));
  form.append("height", String(height));
  form.append("expiry", expiry);

  async function send(token) {
    const response = await fetch(`${SSDP_API}/api/upload`, {
      method: "POST",
      headers: { Authorization: `Bearer ${token}` },
      body: form,
    });
    let data = null;
    try {
      data = await response.json();
    } catch {
      data = null;
    }
    return { response, data };
  }

  let token = await ssdpEnsureAccessToken();
  if (!token) return null;
  let { response, data } = await send(token);
  if (response.status === 401) {
    token = await ssdpEnsureAccessToken(true);
    if (!token) throw new Error("Not connected");
    ({ response, data } = await send(token));
  }
  if (!response.ok) {
    throw new Error((data && data.error) || `Upload failed (${response.status})`);
  }
  const url = data && (data.url || data.directUrl);
  if (!url) throw new Error("Upload response did not include a link");
  return { url, viewerUrl: (data && data.viewerUrl) || null };
}

async function ssdpHeartbeat() {
  async function ping(token) {
    let response;
    try {
      response = await fetch(`${SSDP_API}/api/auth/heartbeat`, {
        headers: { Authorization: `Bearer ${token}` },
      });
    } catch {
      const err = new Error("Could not reach ssdp.cc");
      err.code = "offline";
      throw err;
    }
    let data = null;
    try {
      data = await response.json();
    } catch {
      data = null;
    }
    return { response, data };
  }

  let token = await ssdpEnsureAccessToken();
  if (!token) {
    const err = new Error("Not connected");
    err.code = "auth";
    throw err;
  }
  let result = await ping(token);
  if (result.response.status === 401) {
    token = await ssdpEnsureAccessToken(true);
    if (!token) {
      const err = new Error("Session expired");
      err.code = "auth";
      throw err;
    }
    result = await ping(token);
  }
  if (!result.response.ok) {
    const err = new Error(
      (result.data && result.data.error) || `Connection check failed (${result.response.status})`,
    );
    err.code = result.response.status === 401 ? "auth" : "http";
    throw err;
  }
  return result.data || { ok: true };
}

async function ssdpLogout() {
  const settings = await ssdpGetSettings();
  if (settings.refresh_token) {
    try {
      await fetch(`${SSDP_API}/api/auth/revoke`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ refresh_token: settings.refresh_token }),
      });
    } catch {
      // best effort - local tokens are cleared below
    }
  }
  await ssdpClearTokens();
}
