use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Sender, SyncSender};
use std::sync::Mutex;

use crate::config::Config;

pub struct CapturedDesktop {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub jpeg_data_url: String,
}

pub enum ClipboardJob {
    Image {
        width: usize,
        height: usize,
        rgba: Vec<u8>,
        reply: SyncSender<Result<(), String>>,
    },
    Text {
        text: String,
        reply: SyncSender<Result<(), String>>,
    },
}

pub struct AppState {
    pub config: Mutex<Config>,
    pub shortcut_error: Mutex<Option<String>>,
    pub config_path: PathBuf,
    pub capture: Mutex<Option<CapturedDesktop>>,
    pub clipboard_tx: Mutex<Sender<ClipboardJob>>,
    pub selection_active: AtomicBool,
}
