(function () {
  const MODIFIER_KEYS = new Set(["Control", "Shift", "Alt", "Meta", "OS"]);
  const SPECIAL_BY_CODE = {
    Minus: "-",
    Equal: "=",
    BracketLeft: "[",
    BracketRight: "]",
    Backslash: "\\",
    Semicolon: ";",
    Quote: "'",
    Comma: ",",
    Period: ".",
    Slash: "/",
    Backquote: "`",
    Space: "Space",
    Enter: "Enter",
    NumpadEnter: "NumpadEnter",
    Tab: "Tab",
    Backspace: "Backspace",
    Delete: "Delete",
    Insert: "Insert",
    Home: "Home",
    End: "End",
    PageUp: "PageUp",
    PageDown: "PageDown",
    ArrowUp: "Up",
    ArrowDown: "Down",
    ArrowLeft: "Left",
    ArrowRight: "Right",
    PrintScreen: "PrintScreen",
    Pause: "Pause",
    CapsLock: "CapsLock",
    NumLock: "NumLock",
    ScrollLock: "ScrollLock",
    NumpadAdd: "NumpadAdd",
    NumpadSubtract: "NumpadSubtract",
    NumpadMultiply: "NumpadMultiply",
    NumpadDivide: "NumpadDivide",
    NumpadDecimal: "NumpadDecimal",
    NumpadEqual: "NumpadEqual",
    AudioVolumeUp: "AudioVolumeUp",
    AudioVolumeDown: "AudioVolumeDown",
    AudioVolumeMute: "AudioVolumeMute",
    MediaPlayPause: "MediaPlayPause",
    MediaTrackNext: "MediaTrackNext",
    MediaTrackPrevious: "MediaTrackPrevious",
    MediaStop: "MediaStop",
  };

  function keyFromEvent(event) {
    const code = event.code || "";
    if (/^Key[A-Z]$/.test(code)) return code.slice(3);
    if (/^Digit[0-9]$/.test(code)) return code.slice(5);
    if (/^Numpad[0-9]$/.test(code)) return code;
    if (/^F([1-9]|1[0-9]|2[0-4])$/.test(code)) return code;
    if (SPECIAL_BY_CODE[code]) return SPECIAL_BY_CODE[code];
    if (typeof event.key === "string" && /^Media[A-Za-z]+$/.test(event.key)) {
      return event.key;
    }
    return null;
  }

  function modifiersFromEvent(event) {
    const mods = [];
    if (event.metaKey) mods.push("Command");
    if (event.ctrlKey) mods.push("Ctrl");
    if (event.altKey) mods.push("Alt");
    if (event.shiftKey) mods.push("Shift");
    return mods;
  }

  function formatShortcut(shortcut) {
    const value = String(shortcut || "").trim();
    if (!value) return "Not set";
    return value
      .split("+")
      .map((part) => {
        const clean = part.trim();
        return clean === "CommandOrControl" ? "Ctrl/Cmd" : clean;
      })
      .filter(Boolean)
      .join(" + ");
  }

  function errorMessage(err) {
    if (!err) return "Unknown error";
    if (typeof err === "string") return err;
    return err.message || String(err);
  }

  function create({
    tauri,
    elements,
    onError,
    onStateChange,
    defaultValue = "PrintScreen",
    allowEmpty = false,
  }) {
    let current = allowEmpty ? "" : defaultValue;
    let pending = null;
    let recording = false;
    let busy = false;
    let preview = "";

    function render() {
      const activeValue = pending !== null ? pending : current;
      elements.display.classList.toggle("is-recording", recording);
      elements.display.classList.toggle("is-pending", !recording && pending !== null);
      elements.value.textContent = recording
        ? preview || "Press keys..."
        : formatShortcut(activeValue);
      elements.meta.textContent = recording
        ? "Press Esc to cancel"
        : busy
          ? "Restoring shortcut..."
          : pending !== null
            ? "Press Save to apply"
            : activeValue
              ? "Current shortcut"
              : "Not set";
      elements.recordBtn.textContent = recording ? "Cancel" : busy ? "Please wait..." : "Record";
      elements.recordBtn.disabled = busy && !recording;
      elements.recordBtn.setAttribute("aria-pressed", recording ? "true" : "false");
      if (elements.clearBtn) {
        elements.clearBtn.disabled = busy || recording || (!activeValue && pending === null);
      }
      if (onStateChange) onStateChange();
    }

    function notifyError(err) {
      if (onError) onError(err);
    }

    async function finish(nextPending) {
      if (!recording) return;
      recording = false;
      busy = true;
      pending = nextPending;
      preview = "";
      render();
      try {
        await tauri.core.invoke("set_shortcut_recording", { recording: false });
      } catch (err) {
        notifyError(errorMessage(err));
      }
      busy = false;
      render();
    }

    async function start() {
      if (recording || busy) return;
      busy = true;
      notifyError(null);
      try {
        await tauri.core.invoke("set_shortcut_recording", { recording: true });
        recording = true;
        preview = "";
      } catch (err) {
        notifyError(errorMessage(err));
      }
      busy = false;
      render();
    }

    function handleKeyDown(event) {
      if (!recording || busy) return;

      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        void finish(null);
        return;
      }

      if (MODIFIER_KEYS.has(event.key)) {
        event.preventDefault();
        event.stopPropagation();
        const mods = modifiersFromEvent(event);
        preview = `${mods.length ? `${mods.join(" + ")} + ` : ""}...`;
        render();
        return;
      }

      const key = keyFromEvent(event);
      if (!key) {
        event.preventDefault();
        event.stopPropagation();
        elements.meta.textContent = "That key is not supported - try another";
        return;
      }

      event.preventDefault();
      event.stopPropagation();
      const mods = modifiersFromEvent(event);
      void finish([...mods, key].join("+"));
    }

    elements.recordBtn.addEventListener("click", () => {
      if (recording) void finish(null);
      else void start();
    });

    if (elements.clearBtn) {
      elements.clearBtn.addEventListener("click", () => {
        if (recording || busy) return;
        notifyError(null);
        pending = "";
        render();
      });
    }

    window.addEventListener("keydown", handleKeyDown, true);
    window.addEventListener("blur", () => {
      if (recording) void finish(null);
    });

    render();

    return {
      setCurrent(value, { preservePending = false } = {}) {
        current = value || (allowEmpty ? "" : defaultValue);
        if (!preservePending) pending = null;
        render();
      },
      shortcutToSave() {
        return pending !== null ? pending : current;
      },
      hasPending() {
        return pending !== null;
      },
      isRecording() {
        return recording;
      },
      isBusy() {
        return busy;
      },
      render,
    };
  }

  window.SSDPShortcutRecorder = {
    create,
    formatShortcut,
  };
})();
