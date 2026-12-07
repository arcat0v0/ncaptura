use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use ureq::ResponseExt;

use super::{Translator, target_language_for};

pub(crate) const DEFAULT_BING_URL: &str = "https://www.bing.com/translator";

const USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const MAX_SESSION_TTL: Duration = Duration::from_secs(30 * 60);
const SESSION_EXPIRY_MARGIN: Duration = Duration::from_secs(60);

#[derive(Debug, Clone)]
struct BingSession {
    base_url: String,
    referer_url: String,
    ig: String,
    iid: String,
    key: String,
    token: String,
    cookie: Option<String>,
    expires_at: Instant,
}

impl BingSession {
    fn is_expired(&self) -> bool {
        Instant::now() >= self.expires_at
    }
}

pub struct BingTranslator {
    translator_url: String,
    agent: ureq::Agent,
    session: Mutex<Option<BingSession>>,
    iid_seq: AtomicU32,
}

impl BingTranslator {
    pub fn new(translator_url: String) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(10)))
            .build()
            .into();

        Self {
            translator_url,
            agent,
            session: Mutex::new(None),
            iid_seq: AtomicU32::new(1),
        }
    }

    fn get_or_fetch_session(&self, force_refresh: bool) -> Result<(BingSession, bool)> {
        if !force_refresh
            && let Some(cached) = self.session.lock().unwrap().as_ref()
            && !cached.is_expired()
        {
            return Ok((cached.clone(), true));
        }

        let fresh = self.fetch_session()?;
        *self.session.lock().unwrap() = Some(fresh.clone());
        self.iid_seq.store(1, Ordering::Relaxed);
        Ok((fresh, false))
    }

    fn invalidate_session(&self) {
        *self.session.lock().unwrap() = None;
    }

    fn fetch_session(&self) -> Result<BingSession> {
        let mut response = self
            .agent
            .get(&self.translator_url)
            .header("User-Agent", USER_AGENT)
            .call()
            .context("请求 Bing 翻译页面失败")?;

        let final_uri = response.get_uri().clone();
        let referer_url = final_uri.to_string();
        let base_url = origin_from_uri(&final_uri)
            .ok_or_else(|| anyhow::anyhow!("无法解析 Bing 翻译页面地址: {referer_url}"))?;

        let cookie = collect_cookies(
            response
                .headers()
                .get_all("set-cookie")
                .iter()
                .filter_map(|value| value.to_str().ok()),
        );

        let html = response
            .body_mut()
            .read_to_string()
            .context("读取 Bing 翻译页面失败")?;

        let tokens = parse_page_tokens(&html)?;
        let ttl = Duration::from_millis(tokens.expiry_ms)
            .saturating_sub(SESSION_EXPIRY_MARGIN)
            .min(MAX_SESSION_TTL);

        Ok(BingSession {
            base_url,
            referer_url,
            ig: tokens.ig,
            iid: tokens.iid,
            key: tokens.key,
            token: tokens.token,
            cookie,
            expires_at: Instant::now() + ttl,
        })
    }

    fn translate_with_session(
        &self,
        session: &BingSession,
        text: &str,
        target: &str,
    ) -> Result<String> {
        let seq = self.iid_seq.fetch_add(1, Ordering::Relaxed);
        let url = format!("{}/ttranslatev3", session.base_url);

        let mut request = self
            .agent
            .post(&url)
            .query("isVertical", "1")
            .query("IG", &session.ig)
            .query("IID", format!("{}.{seq}", session.iid))
            .header("User-Agent", USER_AGENT)
            .header("Origin", &session.base_url)
            .header("Referer", &session.referer_url);

        if let Some(cookie) = &session.cookie {
            request = request.header("Cookie", cookie);
        }

        let mut response = request
            .send_form([
                ("fromLang", "auto-detect"),
                ("to", target),
                ("text", text),
                ("token", session.token.as_str()),
                ("key", session.key.as_str()),
                ("tryFetchingGenderDebiasedTranslations", "true"),
            ])
            .context("请求 Bing 翻译接口失败")?;

        let body = response
            .body_mut()
            .read_to_string()
            .context("读取 Bing 翻译响应失败")?;

        parse_translate_response(&body)
    }
}

impl Translator for BingTranslator {
    fn translate(&self, text: &str, target: Option<&str>) -> Result<String> {
        let target = normalize_bing_language(&target_language_for(text, target));
        let (session, from_cache) = self.get_or_fetch_session(false)?;

        match self.translate_with_session(&session, text, &target) {
            Ok(translated) => Ok(translated),
            Err(first_err) if from_cache => {
                self.invalidate_session();
                let (fresh_session, _) = self.get_or_fetch_session(true)?;
                self.translate_with_session(&fresh_session, text, &target)
                    .map_err(|retry_err| {
                        anyhow::anyhow!("Bing 翻译失败（刷新会话重试后仍失败: {retry_err:#}；首次错误: {first_err:#}）")
                    })
            }
            Err(err) => Err(err),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct PageTokens {
    ig: String,
    iid: String,
    key: String,
    token: String,
    expiry_ms: u64,
}

fn origin_from_uri(uri: &ureq::http::Uri) -> Option<String> {
    let scheme = uri.scheme_str()?;
    let authority = uri.authority()?;
    Some(format!("{scheme}://{authority}"))
}

fn collect_cookies<'a>(headers: impl Iterator<Item = &'a str>) -> Option<String> {
    let pairs: Vec<&str> = headers
        .filter_map(|raw| raw.split(';').next())
        .map(str::trim)
        .filter(|pair| !pair.is_empty())
        .collect();

    if pairs.is_empty() {
        None
    } else {
        Some(pairs.join("; "))
    }
}

fn parse_page_tokens(html: &str) -> Result<PageTokens> {
    let ig = extract_quoted_after(html, "IG:\"")
        .ok_or_else(|| anyhow::anyhow!("Bing 翻译页面缺少 IG 参数"))?;
    let iid = extract_quoted_after(html, "data-iid=\"")
        .ok_or_else(|| anyhow::anyhow!("Bing 翻译页面缺少 data-iid 参数"))?;
    let (key, token, expiry_ms) = extract_abuse_prevention_params(html)
        .ok_or_else(|| anyhow::anyhow!("Bing 翻译页面缺少 params_AbusePreventionHelper 参数"))?;

    Ok(PageTokens {
        ig,
        iid,
        key,
        token,
        expiry_ms,
    })
}

fn extract_quoted_after(haystack: &str, prefix: &str) -> Option<String> {
    let rest = haystack.split_once(prefix)?.1;
    let value = rest.split_once('"')?.0;
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

fn extract_abuse_prevention_params(html: &str) -> Option<(String, String, u64)> {
    let after_name = html.split_once("params_AbusePreventionHelper")?.1;
    let after_bracket = after_name.split_once('[')?.1;
    let inside = after_bracket.split_once(']')?.0;

    let mut parts = inside.splitn(3, ',');
    let key = parts.next()?.trim();
    let token = parts.next()?.trim().strip_prefix('"')?.strip_suffix('"')?;
    let expiry_ms: u64 = parts.next()?.trim().parse().ok()?;

    if key.is_empty() || !key.bytes().all(|b| b.is_ascii_digit()) || token.is_empty() {
        return None;
    }

    Some((key.to_string(), token.to_string(), expiry_ms))
}

pub(crate) fn normalize_bing_language(code: &str) -> String {
    match code.to_ascii_lowercase().as_str() {
        "zh" | "zh-cn" | "zh-sg" | "zh-hans" => "zh-Hans".to_string(),
        "zh-tw" | "zh-hk" | "zh-mo" | "zh-hant" => "zh-Hant".to_string(),
        _ => code.to_string(),
    }
}

fn parse_translate_response(body: &str) -> Result<String> {
    let value: serde_json::Value = serde_json::from_str(body)
        .with_context(|| format!("Bing 翻译响应不是有效 JSON: {}", preview(body)))?;

    if let Some(items) = value.as_array() {
        let translated: Vec<&str> = items
            .iter()
            .filter_map(|item| item.get("translations")?.as_array()?.first())
            .filter_map(|entry| entry.get("text")?.as_str())
            .collect();

        if !translated.is_empty() {
            return Ok(translated.join("\n"));
        }
    }

    if let Some(error) = value
        .get("errorMessage")
        .or_else(|| value.get("message"))
        .and_then(|item| item.as_str())
        .filter(|msg| !msg.is_empty())
    {
        bail!("Bing 翻译返回错误: {error}");
    }

    if let Some(code) = value.get("statusCode").and_then(|item| item.as_i64()) {
        bail!("Bing 翻译返回错误状态码: {code}");
    }

    if value.get("ShowCaptcha").and_then(|item| item.as_bool()) == Some(true) {
        bail!("Bing 翻译触发了验证码限制，请稍后重试或切换翻译后端");
    }

    bail!("Bing 翻译响应缺少译文字段: {}", preview(body))
}

fn preview(body: &str) -> String {
    body.chars().take(120).collect()
}

#[cfg(test)]
mod tests {
    use super::{
        BingTranslator, DEFAULT_BING_URL, PageTokens, collect_cookies, normalize_bing_language,
        parse_page_tokens, parse_translate_response,
    };
    use crate::translate::Translator;

    #[test]
    fn parses_bing_page_tokens() {
        let html = r#"
            <script>var _G={IG:"2AEC8FF4DEB643C8BB79D73DF6D44B25"};</script>
            <div data-iid="translator.5023"></div>
            <script>var params_AbusePreventionHelper = [1796644896934,"79NURNAH4zmUdYcsqK3fHOCCwqNds2sX",3600000];</script>
        "#;

        assert_eq!(
            parse_page_tokens(html).unwrap(),
            PageTokens {
                ig: "2AEC8FF4DEB643C8BB79D73DF6D44B25".into(),
                iid: "translator.5023".into(),
                key: "1796644896934".into(),
                token: "79NURNAH4zmUdYcsqK3fHOCCwqNds2sX".into(),
                expiry_ms: 3600000,
            }
        );
    }

    #[test]
    fn collects_cookie_pairs() {
        let cookie = collect_cookies(
            [
                "MUID=abc123; domain=.bing.com; path=/",
                "SRCHD=AF=NOFORM; expires=Wed, 01 Jan 2027 00:00:00 GMT",
            ]
            .into_iter(),
        );
        assert_eq!(cookie.as_deref(), Some("MUID=abc123; SRCHD=AF=NOFORM"));
        assert_eq!(collect_cookies(std::iter::empty()), None);
    }

    #[test]
    fn normalizes_chinese_language_codes() {
        assert_eq!(normalize_bing_language("zh-CN"), "zh-Hans");
        assert_eq!(normalize_bing_language("zh"), "zh-Hans");
        assert_eq!(normalize_bing_language("zh-TW"), "zh-Hant");
        assert_eq!(normalize_bing_language("zh-HK"), "zh-Hant");
        assert_eq!(normalize_bing_language("en"), "en");
        assert_eq!(normalize_bing_language("ja"), "ja");
    }

    #[test]
    fn parses_bing_translate_response() {
        let body = r#"[{"translations":[{"text":"你好，世界！","to":"zh-Hans"}],"detectedLanguage":{"language":"en"}}]"#;
        assert_eq!(parse_translate_response(body).unwrap(), "你好，世界！");
    }

    #[test]
    fn rejects_bing_error_payloads() {
        let status_err = r#"{"statusCode":205,"errorMessage":""}"#;
        assert!(
            parse_translate_response(status_err)
                .unwrap_err()
                .to_string()
                .contains("205")
        );

        let captcha_err = r#"{"ShowCaptcha":true,"StatusCode":205}"#;
        assert!(
            parse_translate_response(captcha_err)
                .unwrap_err()
                .to_string()
                .contains("验证码")
        );
    }

    #[test]
    #[ignore = "需要访问 Bing 翻译服务，依赖网络"]
    fn translates_via_bing() {
        let translator = BingTranslator::new(DEFAULT_BING_URL.into());
        let zh = translator.translate("Hello world", None).unwrap();
        assert!(zh.contains("你好"), "unexpected zh result: {zh}");

        let en = translator.translate("你好，世界", None).unwrap();
        assert!(
            en.to_ascii_lowercase().contains("hello"),
            "unexpected en result: {en}"
        );
    }
}
