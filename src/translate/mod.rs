mod bing;
mod mozhi;

use std::sync::{Arc, LazyLock};

use crate::config::TranslateConfig;
use crate::text::is_cjk_char;

pub trait Translator: Send + Sync {
    fn translate(&self, text: &str, target: Option<&str>) -> anyhow::Result<String>;
}

static DEFAULT_TRANSLATOR: LazyLock<Arc<dyn Translator>> =
    LazyLock::new(|| build_translator(&crate::config::get().translate));

pub fn default_translator() -> Arc<dyn Translator> {
    Arc::clone(&DEFAULT_TRANSLATOR)
}

fn build_translator(config: &TranslateConfig) -> Arc<dyn Translator> {
    match config.backend.trim().to_ascii_lowercase().as_str() {
        "bing" => {
            let url = config
                .bing_url
                .as_deref()
                .map(str::trim)
                .filter(|url| !url.is_empty())
                .unwrap_or(bing::DEFAULT_BING_URL)
                .to_string();
            Arc::new(bing::BingTranslator::new(url))
        }
        "mozhi" => {
            let instances = config
                .mozhi_url
                .as_deref()
                .map(str::trim)
                .filter(|url| !url.is_empty())
                .map(|url| vec![url.trim_end_matches('/').to_string()])
                .unwrap_or_else(mozhi::default_instances);

            Arc::new(mozhi::MozhiTranslator::new(
                instances,
                config.engine.clone(),
            ))
        }
        other => {
            eprintln!("未知的翻译后端 {other}，回退到 bing");
            Arc::new(bing::BingTranslator::new(bing::DEFAULT_BING_URL.into()))
        }
    }
}

pub(crate) fn target_language_for(text: &str, explicit: Option<&str>) -> String {
    if let Some(target) = explicit {
        return target.to_string();
    }

    if let Some(target) = &crate::config::get().translate.target {
        return target.clone();
    }

    if text.chars().any(is_cjk_char) {
        "en".into()
    } else {
        "zh-CN".into()
    }
}

#[cfg(test)]
mod tests {
    use super::target_language_for;

    #[test]
    fn explicit_target_wins() {
        assert_eq!(target_language_for("你好", Some("ja")), "ja");
        assert_eq!(target_language_for("hello", Some("ja")), "ja");
    }

    #[test]
    fn cjk_text_targets_english() {
        assert_eq!(target_language_for("你好，世界", None), "en");
    }

    #[test]
    fn latin_text_targets_chinese() {
        assert_eq!(target_language_for("hello world", None), "zh-CN");
    }
}
