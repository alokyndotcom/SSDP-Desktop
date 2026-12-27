use std::borrow::Cow;
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

use arboard::{Clipboard, ImageData};

use crate::state::{AppState, ClipboardJob};

pub fn spawn_clipboard_worker() -> Sender<ClipboardJob> {
    let (clipboard_tx, clipboard_rx) = mpsc::channel::<ClipboardJob>();
    std::thread::spawn(move || {
        let mut clipboard = match Clipboard::new() {
            Ok(clipboard) => clipboard,
            Err(err) => {
                eprintln!("[ssdp] clipboard unavailable: {err}");
                while let Ok(job) = clipboard_rx.recv() {
                    let message = format!("Clipboard unavailable: {err}");
                    match job {
                        ClipboardJob::Image { reply, .. }
                        | ClipboardJob::Text { reply, .. } => {
                            let _ = reply.send(Err(message));
                        }
                    }
                }
                return;
            }
        };
        while let Ok(job) = clipboard_rx.recv() {
            match job {
                ClipboardJob::Image {
                    width,
                    height,
                    rgba,
                    reply,
                } => {
                    let result = clipboard
                        .set_image(ImageData {
                            width,
                            height,
                            bytes: Cow::Borrowed(&rgba),
                        })
                        .map_err(|e| format!("Could not copy image to clipboard: {e}"));
                    let _ = reply.send(result);
                }
                ClipboardJob::Text { text, reply } => {
                    let result = clipboard
                        .set_text(text)
                        .map_err(|e| format!("Could not copy text to clipboard: {e}"));
                    let _ = reply.send(result);
                }
            }
        }
    });
    clipboard_tx
}

fn send_job(state: &AppState, job: ClipboardJob) -> Result<(), String> {
    let tx = state
        .clipboard_tx
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    tx.send(job)
        .map_err(|_| "Clipboard worker is not running".to_string())
}

pub fn copy_image(
    state: &AppState,
    width: usize,
    height: usize,
    rgba: Vec<u8>,
) -> Result<(), String> {
    let (reply_tx, reply_rx) = mpsc::sync_channel::<Result<(), String>>(1);
    send_job(
        state,
        ClipboardJob::Image {
            width,
            height,
            rgba,
            reply: reply_tx,
        },
    )?;
    reply_rx
        .recv_timeout(Duration::from_secs(5))
        .map_err(|_| "Clipboard copy timed out".to_string())?
}

pub fn copy_text(state: &AppState, text: String) -> Result<(), String> {
    let (reply_tx, reply_rx) = mpsc::sync_channel::<Result<(), String>>(1);
    send_job(
        state,
        ClipboardJob::Text {
            text,
            reply: reply_tx,
        },
    )?;
    reply_rx
        .recv_timeout(Duration::from_secs(5))
        .map_err(|_| "Clipboard copy timed out".to_string())?
}
