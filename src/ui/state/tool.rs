use std::path::PathBuf;

use crate::text::remove_line_breaks;

pub const TARGET_LANGUAGES: &[(&str, &str)] = &[
    ("", "自动"),
    ("zh-CN", "中文"),
    ("en", "English"),
    ("ja", "日本語"),
    ("ko", "한국어"),
    ("fr", "Français"),
    ("de", "Deutsch"),
    ("ru", "Русский"),
    ("es", "Español"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToolMode {
    /// `ncaptura translate input`：紧凑单行输入条，回车原地展开为 `TranslateText`。
    TranslateInput,
    /// `ncaptura ocr`：左原图 + 右识别结果；可原地切换为 `TranslateText`。
    OcrImage(PathBuf),
    /// `ncaptura translate region`：左原图 + 右识别并翻译结果。
    TranslateImage(PathBuf),
    /// `ncaptura translate selection` 或展开后的文本翻译：左可编辑原文 + 右译文。
    TranslateText,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TaskProgress {
    pub fraction: Option<f32>,
    pub title: String,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum AsyncResult {
    Idle,
    Loading(Option<TaskProgress>),
    Ready(String),
    Error(String),
}

pub struct ToolSheetState {
    pub mode: ToolMode,
    pub lang_index: usize,
    pub status: AsyncResult,
    generation: u64,
}

impl ToolSheetState {
    pub fn new(mode: ToolMode) -> Self {
        let initial_status = match mode {
            ToolMode::TranslateInput => AsyncResult::Idle,
            _ => AsyncResult::Loading(None),
        };
        Self {
            mode,
            lang_index: 0,
            status: initial_status,
            generation: 0,
        }
    }

    pub fn title(&self) -> &'static str {
        match self.mode {
            ToolMode::TranslateInput => "输入翻译",
            ToolMode::OcrImage(_) => "文字识别",
            ToolMode::TranslateImage(_) | ToolMode::TranslateText => "翻译",
        }
    }

    pub fn left_label(&self) -> &'static str {
        match self.mode {
            ToolMode::OcrImage(_) | ToolMode::TranslateImage(_) => "原始截图",
            ToolMode::TranslateText | ToolMode::TranslateInput => "原文",
        }
    }

    pub fn right_label(&self) -> &'static str {
        match self.mode {
            ToolMode::OcrImage(_) => "识别结果",
            _ => "翻译结果",
        }
    }

    pub fn loading_label(&self) -> &'static str {
        match self.mode {
            ToolMode::OcrImage(_) => "正在本地识别文字…",
            _ => "正在翻译…",
        }
    }

    pub fn error_title(&self) -> &'static str {
        match self.mode {
            ToolMode::OcrImage(_) => "识别失败",
            _ => "翻译失败",
        }
    }

    pub fn supports_language(&self) -> bool {
        matches!(
            self.mode,
            ToolMode::TranslateImage(_) | ToolMode::TranslateText
        )
    }

    pub fn supports_swap(&self) -> bool {
        matches!(self.mode, ToolMode::TranslateText)
    }

    pub fn target_lang_code(&self) -> Option<String> {
        TARGET_LANGUAGES
            .get(self.lang_index)
            .filter(|(code, _)| !code.is_empty())
            .map(|(code, _)| (*code).to_string())
    }

    pub fn target_lang_label(&self) -> &'static str {
        TARGET_LANGUAGES
            .get(self.lang_index)
            .map(|(_, label)| *label)
            .unwrap_or("自动")
    }

    pub fn cycle_language(&mut self) {
        self.lang_index = (self.lang_index + 1) % TARGET_LANGUAGES.len();
    }

    pub fn begin_request(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.status = AsyncResult::Loading(None);
        self.generation
    }

    pub fn apply_progress(&mut self, generation: u64, progress: TaskProgress) -> bool {
        if generation != self.generation {
            return false;
        }
        self.status = AsyncResult::Loading(Some(progress));
        true
    }

    pub fn apply_response(&mut self, generation: u64, result: Result<String, String>) -> bool {
        if generation != self.generation {
            return false;
        }
        self.status = match result {
            Ok(text) => AsyncResult::Ready(text),
            Err(err) => AsyncResult::Error(err),
        };
        true
    }

    pub fn ready_text(&self) -> Option<&str> {
        match &self.status {
            AsyncResult::Ready(text) => Some(text.as_str()),
            _ => None,
        }
    }

    pub fn strip_result_line_breaks(&mut self) -> bool {
        if let AsyncResult::Ready(text) = &mut self.status {
            let cleaned = remove_line_breaks(text);
            if cleaned != *text {
                *text = cleaned;
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_stale_generation_responses() {
        let mut state = ToolSheetState::new(ToolMode::TranslateText);
        let g1 = state.begin_request();
        let g2 = state.begin_request();

        assert!(!state.apply_progress(
            g1,
            TaskProgress {
                fraction: Some(0.5),
                title: "stale".into(),
                detail: "stale".into(),
            }
        ));
        assert!(!state.apply_response(g1, Ok("stale".into())));
        assert_eq!(state.status, AsyncResult::Loading(None));

        let progress = TaskProgress {
            fraction: Some(0.4),
            title: "初始化中".into(),
            detail: "下载依赖".into(),
        };
        assert!(state.apply_progress(g2, progress.clone()));
        assert_eq!(state.status, AsyncResult::Loading(Some(progress)));

        assert!(state.apply_response(g2, Ok("fresh".into())));
        assert_eq!(state.ready_text(), Some("fresh"));
    }

    #[test]
    fn cycles_languages_cleanly() {
        let mut state = ToolSheetState::new(ToolMode::TranslateText);
        assert_eq!(state.target_lang_code(), None);
        assert_eq!(state.target_lang_label(), "自动");

        state.cycle_language();
        assert_eq!(state.target_lang_code().as_deref(), Some("zh-CN"));
        assert_eq!(state.target_lang_label(), "中文");
    }
}
