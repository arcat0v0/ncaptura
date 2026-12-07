use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::Result;

use crate::capture::{self, CliRecordingState, RecordingSession};
use crate::platform::process;

pub enum RecordingBackend {
    Gui(Option<RecordingSession>),
    CliDetached(CliRecordingState),
}

/// 统一 GUI 与 CLI 两条录屏链路的共享 HUD 状态机（彻底消除旧版两份 280 行重复代码）。
pub struct RecordingHudState {
    backend: RecordingBackend,
    started_at: Instant,
    paused_since: Option<Instant>,
    paused_total: Duration,
    pub blink_on: bool,
    pub finished: bool,
}

impl RecordingHudState {
    pub fn from_gui(session: RecordingSession) -> Self {
        Self {
            backend: RecordingBackend::Gui(Some(session)),
            started_at: Instant::now(),
            paused_since: None,
            paused_total: Duration::ZERO,
            blink_on: true,
            finished: false,
        }
    }

    pub fn from_cli(state: CliRecordingState) -> Self {
        Self {
            backend: RecordingBackend::CliDetached(state),
            started_at: Instant::now(),
            paused_since: None,
            paused_total: Duration::ZERO,
            blink_on: true,
            finished: false,
        }
    }

    pub fn is_paused(&self) -> bool {
        self.paused_since.is_some()
    }

    pub fn elapsed(&self) -> Duration {
        let now = Instant::now();
        let extra = self
            .paused_since
            .map(|since| now.duration_since(since))
            .unwrap_or(Duration::ZERO);
        now.duration_since(self.started_at)
            .saturating_sub(self.paused_total + extra)
    }

    pub fn formatted_timer(&self) -> String {
        format_duration(self.elapsed())
    }

    pub fn tick_blink(&mut self) {
        if self.is_paused() {
            self.blink_on = true;
        } else {
            self.blink_on = !self.blink_on;
        }
    }

    pub fn toggle_pause(&mut self) -> Result<bool> {
        let was_paused = self.is_paused();
        let paused = match &mut self.backend {
            RecordingBackend::Gui(slot) => {
                if let Some(session) = slot.as_mut() {
                    capture::toggle_recording_pause(session)?
                } else {
                    return Ok(false);
                }
            }
            RecordingBackend::CliDetached(state) => {
                if was_paused {
                    process::resume(state.pid)?;
                    false
                } else {
                    process::suspend(state.pid)?;
                    true
                }
            }
        };

        if paused {
            self.paused_since = Some(Instant::now());
            self.blink_on = true;
        } else if let Some(since) = self.paused_since.take() {
            self.paused_total += Instant::now().duration_since(since);
        }
        Ok(paused)
    }

    pub fn stop(&mut self) -> Result<Option<PathBuf>> {
        if self.finished {
            return Ok(None);
        }
        self.finished = true;

        match &mut self.backend {
            RecordingBackend::Gui(slot) => {
                if let Some(session) = slot.take() {
                    capture::stop_recording(session).map(Some)
                } else {
                    Ok(None)
                }
            }
            RecordingBackend::CliDetached(_) => capture::stop_recording_detached().map(Some),
        }
    }

    /// 检查底层录屏进程是否仍在运行（如被外部 `ncaptura record stop` 停止）。
    pub fn is_still_running(&mut self) -> bool {
        if self.finished {
            return false;
        }
        match &mut self.backend {
            RecordingBackend::Gui(slot) => match slot.as_mut() {
                Some(session) => matches!(session.child.try_wait(), Ok(None)),
                None => false,
            },
            RecordingBackend::CliDetached(state) => {
                process::is_running(state.pid)
                    && capture::current_cli_recording_state()
                        .map(|s| s.pid == state.pid)
                        .unwrap_or(false)
            }
        }
    }
}

pub fn format_duration(duration: Duration) -> String {
    let total = duration.as_secs();
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_mm_ss_and_hh_mm_ss() {
        assert_eq!(format_duration(Duration::from_secs(14)), "00:14");
        assert_eq!(format_duration(Duration::from_secs(125)), "02:05");
        assert_eq!(format_duration(Duration::from_secs(3661)), "01:01:01");
    }
}
