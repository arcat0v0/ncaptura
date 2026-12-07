use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::capture::CaptureTarget;
use crate::platform::WindowInfo;
use crate::platform::capabilities::{self, Capability};
use crate::platform::compositor;

const DELAY_PRESETS: &[u32] = &[0, 3, 5, 10];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureActionKind {
    Screenshot,
    Recording,
}

#[derive(Clone, Debug)]
pub enum CaptureStage {
    Configure,
    Countdown {
        remaining: u32,
    },
    WindowPicker {
        windows: Vec<WindowInfo>,
        selected: usize,
    },
    SavePreview {
        source_path: PathBuf,
        folder: PathBuf,
        filename: String,
    },
    Error {
        message: String,
    },
}

pub struct CaptureFlowState {
    pub action: CaptureActionKind,
    pub target: CaptureTarget,
    pub show_pointer: bool,
    pub record_audio: bool,
    pub delay_seconds: u32,
    pub region_record_supported: bool,
    pub list_windows_supported: bool,
    pub stage: CaptureStage,
}

impl CaptureFlowState {
    pub fn new() -> Self {
        let desktop = compositor::detect();
        Self {
            action: CaptureActionKind::Screenshot,
            target: CaptureTarget::Region,
            show_pointer: false,
            record_audio: false,
            delay_seconds: 0,
            region_record_supported: capabilities::supported(desktop, Capability::RecordRegion),
            list_windows_supported: capabilities::supported(desktop, Capability::ListWindows),
            stage: CaptureStage::Configure,
        }
    }

    pub fn set_action(&mut self, action: CaptureActionKind) {
        self.action = action;
        if action == CaptureActionKind::Recording
            && self.target == CaptureTarget::Region
            && !self.region_record_supported
        {
            self.target = CaptureTarget::Fullscreen;
        }
    }

    pub fn set_target(&mut self, target: CaptureTarget) {
        if self.action == CaptureActionKind::Recording
            && target == CaptureTarget::Region
            && !self.region_record_supported
        {
            return;
        }
        self.target = target;
    }

    pub fn cycle_delay(&mut self) {
        let idx = DELAY_PRESETS
            .iter()
            .position(|&s| s == self.delay_seconds)
            .unwrap_or(0);
        self.delay_seconds = DELAY_PRESETS[(idx + 1) % DELAY_PRESETS.len()];
    }

    pub fn subtitle(&self) -> String {
        match self.action {
            CaptureActionKind::Screenshot => format!("截图 · {}s", self.delay_seconds),
            CaptureActionKind::Recording => {
                if self.record_audio {
                    format!("录屏 · 含音频 · {}s", self.delay_seconds)
                } else {
                    format!("录屏 · {}s", self.delay_seconds)
                }
            }
        }
    }

    pub fn primary_cta_label(&self) -> &'static str {
        match self.action {
            CaptureActionKind::Screenshot => "截图",
            CaptureActionKind::Recording => "开始录制",
        }
    }

    pub fn open_save_preview(&mut self, path: PathBuf) {
        let folder = path.parent().map(PathBuf::from).unwrap_or_default();
        let filename = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        self.stage = CaptureStage::SavePreview {
            source_path: path,
            folder,
            filename,
        };
    }

    pub fn reset_to_configure(&mut self) {
        self.stage = CaptureStage::Configure;
    }
}

/// 若用户修改了文件名或目录，将截图从原始路径移动/复制到目标路径。
pub fn commit_saved_file(source: &Path, folder: &Path, filename: &str) -> Result<PathBuf> {
    let trimmed = filename.trim();
    let final_name = if trimmed.is_empty() {
        source
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string()
    } else {
        trimmed.to_string()
    };

    let dest = folder.join(final_name);
    if dest == source {
        return Ok(dest);
    }

    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("无法创建目标目录: {}", parent.display()))?;
    }

    if fs::rename(source, &dest).is_err() {
        fs::copy(source, &dest).with_context(|| format!("保存截图失败: {}", dest.display()))?;
        let _ = fs::remove_file(source);
    }

    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_to_recording_falls_back_when_region_unsupported() {
        let mut state = CaptureFlowState::new();
        state.region_record_supported = false;
        state.target = CaptureTarget::Region;

        state.set_action(CaptureActionKind::Recording);
        assert_eq!(state.target, CaptureTarget::Fullscreen);
    }

    #[test]
    fn delay_cycles_through_presets() {
        let mut state = CaptureFlowState::new();
        assert_eq!(state.delay_seconds, 0);
        state.cycle_delay();
        assert_eq!(state.delay_seconds, 3);
        state.cycle_delay();
        assert_eq!(state.delay_seconds, 5);
        state.cycle_delay();
        assert_eq!(state.delay_seconds, 10);
        state.cycle_delay();
        assert_eq!(state.delay_seconds, 0);
    }

    #[test]
    fn commit_saved_file_moves_to_renamed_target() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("orig.png");
        fs::write(&src, b"png").unwrap();

        let dest = commit_saved_file(&src, dir.path(), "renamed.png").unwrap();
        assert_eq!(dest, dir.path().join("renamed.png"));
        assert!(dest.is_file());
        assert!(!src.exists());
    }
}
