(function () {
  function errorMessage(err) {
    if (!err) return "Unknown error";
    if (typeof err === "string") return err;
    return err.message || String(err);
  }

  function formatBytes(bytes) {
    if (!Number.isFinite(bytes) || bytes <= 0) return "";
    if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  }

  function create({ tauri, elements }) {
    let availableVersion = null;
    let notes = "";
    let busy = false;
    let checking = false;
    let installed = false;
    let canInstall = true;
    let lastError = "";

    function setStatus(text, kind = "") {
      elements.status.textContent = text;
      elements.status.dataset.kind = kind;
    }

    function setProgress(fraction) {
      if (fraction === null || fraction === undefined) {
        elements.progressBar.style.width = "25%";
        return;
      }
      const pct = Math.max(0, Math.min(100, Math.round(fraction * 100)));
      elements.progressBar.style.width = `${pct}%`;
    }

    function render() {
      elements.checkBtn.disabled = busy || checking;
      elements.checkBtn.textContent = checking ? "Checking..." : "Check";
      elements.installBtn.classList.toggle("hidden", !availableVersion || installed || !canInstall);
      elements.installBtn.disabled = busy || checking;
      elements.installBtn.textContent = "Download & install";
      elements.restartBtn.classList.toggle("hidden", !installed);
      elements.restartBtn.disabled = busy;
      elements.notes.classList.toggle("hidden", !notes);
      elements.notes.textContent = notes;
      elements.progress.classList.toggle("hidden", !busy);
      const packageNote =
        availableVersion && !installed && !canInstall
          ? "Linux package install: download the new .deb from GitHub Releases to update."
          : "";
      const message = lastError || packageNote;
      elements.autoNote.textContent = message;
      elements.autoNote.classList.toggle("hidden", !message);
      elements.autoNote.classList.toggle("update-error", Boolean(lastError));
    }

    async function check({ auto = false } = {}) {
      if (busy || checking) return;
      checking = true;
      lastError = "";
      if (!availableVersion && !installed) {
        setStatus(auto ? "Checking for updates..." : "Checking for updates...");
      }
      render();
      try {
        const info = await tauri.core.invoke("check_for_update");
        if (info && info.available && info.version) {
          availableVersion = info.version;
          notes = info.notes || "";
          canInstall = info.install_supported !== false;
          installed = false;
          setStatus(`SSDP v${info.version} is available`, "ok");
        } else {
          availableVersion = null;
          notes = "";
          canInstall = true;
          installed = false;
          setStatus("SSDP is up to date", "");
        }
      } catch (err) {
        const message = errorMessage(err);
        lastError = auto ? "Could not check for updates. Check your connection and try again." : message;
        setStatus("Update check failed", "error");
      } finally {
        checking = false;
        render();
      }
    }

    async function install() {
      if (busy || !availableVersion || !canInstall) return;
      busy = true;
      lastError = "";
      setProgress(null);
      setStatus(`Downloading v${availableVersion}...`);
      render();
      try {
        const version = await tauri.core.invoke("install_update");
        installed = true;
        if (version) availableVersion = version;
        setProgress(1);
        setStatus(`SSDP v${availableVersion} installed. Restart to finish.`, "ok");
      } catch (err) {
        lastError = errorMessage(err);
        setStatus("Update failed", "error");
      } finally {
        busy = false;
        render();
      }
    }

    function handleProgress(payload) {
      if (!payload) return;
      if (payload.stage === "downloading") {
        const downloaded = Number(payload.downloaded || 0);
        const total = Number(payload.total || 0);
        if (total > 0) {
          const fraction = downloaded / total;
          setProgress(fraction);
          setStatus(
            `Downloading v${availableVersion}... ${Math.round(fraction * 100)}% (${formatBytes(downloaded)} / ${formatBytes(total)})`,
          );
        } else {
          setProgress(null);
          setStatus(`Downloading v${availableVersion}... ${formatBytes(downloaded)}`);
        }
      } else if (payload.stage === "installing") {
        setProgress(0.95);
        setStatus(`Installing v${availableVersion}...`);
      } else if (payload.stage === "installed") {
        setProgress(1);
        installed = true;
        setStatus(`SSDP v${availableVersion} installed. Restart to finish.`, "ok");
        render();
      }
    }

    async function restart() {
      try {
        await tauri.core.invoke("restart_app");
      } catch (err) {
        lastError = errorMessage(err);
        setStatus("Could not restart", "error");
        render();
      }
    }

    elements.checkBtn.addEventListener("click", () => void check());
    elements.installBtn.addEventListener("click", () => void install());
    elements.restartBtn.addEventListener("click", () => void restart());

    render();

    return {
      check,
      handleProgress,
    };
  }

  window.SSDPUpdater = { create };
})();
