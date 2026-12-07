use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};

const HELPER_SOURCE: &str = include_str!("ocr_helper.py");
const PADDLE_PACKAGE: &str = "paddlepaddle==3.2.2";
const PADDLEOCR_PACKAGE: &str = "paddleocr>=3,<4";
const UV_MANAGED_PYTHON: &str = "3.12";
const READY_MARKER: &str = ".ncaptura-ready";

enum SetupBackend {
    Uv { program: PathBuf, version: String },
    SystemPython { program: PathBuf, version: String },
}

#[derive(Clone, Debug, PartialEq)]
pub struct SetupProgress {
    pub fraction: f32,
    pub stage: String,
    pub detail: String,
}

#[derive(Debug)]
pub struct OcrOutcome {
    pub lines: Vec<String>,
}

impl OcrOutcome {
    pub fn text(&self) -> String {
        self.lines.join("\n")
    }
}

pub struct PaddleOcrEngine {
    python: PathBuf,
    helper: PathBuf,
}

impl PaddleOcrEngine {
    #[cfg(test)]
    pub fn resolve() -> Result<Self> {
        let python = configured_python_override()
            .or_else(default_venv_python)
            .filter(|path| path.is_file())
            .context(
                "未找到 OCR Python 环境，请先执行 `ncaptura ocr setup`，或设置 NCAPTURA_OCR_PYTHON",
            )?;

        let helper = materialize_helper()?;

        Ok(Self { python, helper })
    }

    pub fn resolve_or_setup<F>(mut on_progress: F) -> Result<Self>
    where
        F: FnMut(SetupProgress),
    {
        if let Some(custom) = configured_python_override() {
            if !custom.is_file() {
                bail!("配置的 OCR Python 环境不存在: {}", custom.display());
            }
            let helper = materialize_helper()?;
            return Ok(Self {
                python: custom,
                helper,
            });
        }

        let venv_dir = default_venv_dir().context("无法确定 OCR 环境目录")?;
        if !is_default_venv_ready(&venv_dir) {
            setup_ocr_environment_with_progress(&mut on_progress)?;
        }

        let python = crate::platform::python::venv_python(&venv_dir);
        if !python.is_file() {
            bail!("OCR Python 环境初始化后仍不可用: {}", python.display());
        }
        let helper = materialize_helper()?;

        Ok(Self { python, helper })
    }

    pub fn recognize(&self, image: &Path) -> Result<OcrOutcome> {
        let output = Command::new(&self.python)
            .arg(&self.helper)
            .arg(image)
            .env("PADDLE_PDX_CACHE_HOME", model_dir())
            .output()
            .context("无法启动 OCR 识别进程")?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let payload = last_non_empty_line(&stdout).context("OCR 进程没有输出识别结果")?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let detail = stderr
                .lines()
                .rev()
                .find(|line| !line.trim().is_empty())
                .unwrap_or("未知错误");
            bail!("OCR 识别失败: {detail}");
        }

        parse_helper_output(payload)
    }
}

pub fn has_cached_models() -> bool {
    let dir = model_dir();
    fs::read_dir(&dir)
        .ok()
        .and_then(|mut entries| entries.next())
        .is_some()
}

pub fn setup_ocr_environment() -> Result<()> {
    let backend = detect_setup_backend()?;
    let venv_dir = default_venv_dir().context("无法确定 OCR 环境目录")?;
    let venv_python = crate::platform::python::venv_python(&venv_dir);

    match backend {
        SetupBackend::Uv { program, version } => {
            eprintln!("==> 使用 uv: {} ({version})", program.display());
            eprintln!(
                "==> 创建 Python {UV_MANAGED_PYTHON} 虚拟环境: {}",
                venv_dir.display()
            );
            let mut venv_cmd = Command::new(&program);
            configure_uv_env(&mut venv_cmd);
            venv_cmd
                .args([
                    "venv",
                    "--no-project",
                    "--clear",
                    "--python",
                    UV_MANAGED_PYTHON,
                ])
                .arg(&venv_dir);
            run_inherited(&mut venv_cmd, "使用 uv 创建虚拟环境失败")?;

            eprintln!("==> 使用 uv 安装 {PADDLE_PACKAGE} 与 {PADDLEOCR_PACKAGE}");
            let mut pip_cmd = Command::new(&program);
            configure_uv_env(&mut pip_cmd);
            pip_cmd
                .args(["pip", "install", "--python"])
                .arg(&venv_python)
                .args([PADDLE_PACKAGE, PADDLEOCR_PACKAGE]);
            run_inherited(&mut pip_cmd, "使用 uv 安装 PaddleOCR 失败")?;
        }
        SetupBackend::SystemPython { program, version } => {
            eprintln!("==> 使用系统 Python: {} ({version})", program.display());
            eprintln!("==> 创建 Python 虚拟环境: {}", venv_dir.display());
            run_inherited(
                Command::new(&program)
                    .args(["-m", "venv", "--clear"])
                    .arg(&venv_dir),
                "创建虚拟环境失败",
            )?;

            eprintln!("==> 安装 {PADDLE_PACKAGE} 与 {PADDLEOCR_PACKAGE}");
            run_inherited(
                Command::new(&venv_python).args([
                    "-m",
                    "pip",
                    "install",
                    PADDLE_PACKAGE,
                    PADDLEOCR_PACKAGE,
                ]),
                "安装 PaddleOCR 失败",
            )?;
        }
    }

    let models = model_dir();
    fs::create_dir_all(&models).context("无法创建模型目录")?;
    run_inherited(
        Command::new(&venv_python)
            .args(["-c", "import paddle, paddleocr"])
            .env("PADDLE_PDX_CACHE_HOME", &models),
        "OCR 环境校验失败",
    )?;

    write_ready_marker(&venv_dir)?;

    eprintln!("OCR 环境已就绪: {}", venv_dir.display());
    eprintln!("模型将在首次识别时下载到: {}", models.display());
    Ok(())
}

pub fn setup_ocr_environment_with_progress<F>(on_progress: &mut F) -> Result<()>
where
    F: FnMut(SetupProgress),
{
    let stage = "正在初始化 OCR 环境";

    on_progress(SetupProgress {
        fraction: 0.05,
        stage: stage.to_string(),
        detail: "检测 uv 或系统 Python（3.10–3.13）…".to_string(),
    });
    let backend = detect_setup_backend()?;

    let venv_dir = default_venv_dir().context("无法确定 OCR 环境目录")?;
    let venv_python = crate::platform::python::venv_python(&venv_dir);

    match backend {
        SetupBackend::Uv { program, version } => {
            on_progress(SetupProgress {
                fraction: 0.10,
                stage: stage.to_string(),
                detail: format!("使用 {version} 准备 Python {UV_MANAGED_PYTHON} 环境…"),
            });
            run_uv_venv_with_progress(&program, &venv_dir, stage, on_progress)?;

            on_progress(SetupProgress {
                fraction: 0.22,
                stage: stage.to_string(),
                detail: "使用 uv 解析并下载 PaddleOCR 依赖…".to_string(),
            });
            run_uv_pip_install_with_progress(&program, &venv_python, stage, on_progress)?;
        }
        SetupBackend::SystemPython { program, version } => {
            on_progress(SetupProgress {
                fraction: 0.12,
                stage: stage.to_string(),
                detail: format!("使用 Python {version} 创建虚拟环境…"),
            });
            run_captured(
                Command::new(&program)
                    .args(["-m", "venv", "--clear"])
                    .arg(&venv_dir),
                "创建虚拟环境失败",
            )?;

            on_progress(SetupProgress {
                fraction: 0.20,
                stage: stage.to_string(),
                detail: "正在安装 PaddleOCR 依赖（首次较慢，请稍候）…".to_string(),
            });
            run_pip_install_with_progress(&venv_python, stage, on_progress)?;
        }
    }

    let models = model_dir();
    fs::create_dir_all(&models).context("无法创建模型目录")?;

    on_progress(SetupProgress {
        fraction: 0.90,
        stage: stage.to_string(),
        detail: "正在校验 OCR 运行环境…".to_string(),
    });
    run_captured(
        Command::new(&venv_python)
            .args(["-c", "import paddle, paddleocr"])
            .env("PADDLE_PDX_CACHE_HOME", &models),
        "OCR 环境校验失败",
    )?;

    write_ready_marker(&venv_dir)?;

    on_progress(SetupProgress {
        fraction: 1.0,
        stage: "OCR 环境已就绪".to_string(),
        detail: "即将开始文字识别…".to_string(),
    });
    Ok(())
}

fn configured_python_override() -> Option<PathBuf> {
    std::env::var_os("NCAPTURA_OCR_PYTHON")
        .map(PathBuf::from)
        .or_else(|| {
            crate::config::get()
                .ocr
                .python
                .as_ref()
                .map(|path| crate::config::expand_tilde(path))
        })
}

fn is_default_venv_ready(venv_dir: &Path) -> bool {
    let python = crate::platform::python::venv_python(venv_dir);
    if !python.is_file() {
        return false;
    }

    let marker = venv_dir.join(READY_MARKER);
    if marker.is_file() {
        return true;
    }

    // 兼容旧版本已通过 `ncaptura ocr setup` 初始化但没有标记文件的环境
    let ok = Command::new(&python)
        .args([
            "-c",
            "import importlib.util, sys; sys.exit(0 if importlib.util.find_spec('paddle') and importlib.util.find_spec('paddleocr') else 1)",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false);

    if ok {
        let _ = write_ready_marker(venv_dir);
    }
    ok
}

fn write_ready_marker(venv_dir: &Path) -> Result<()> {
    let marker = venv_dir.join(READY_MARKER);
    fs::write(&marker, format!("{PADDLE_PACKAGE}\n{PADDLEOCR_PACKAGE}\n"))
        .with_context(|| format!("无法写入 OCR 就绪标记: {}", marker.display()))
}

fn run_captured(command: &mut Command, context_message: &str) -> Result<()> {
    let output = command
        .output()
        .with_context(|| format!("{context_message}: 无法启动命令"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let detail = last_non_empty_line(&stderr)
            .or_else(|| last_non_empty_line(&stdout))
            .unwrap_or("未知错误");
        bail!("{context_message}: {detail}");
    }
    Ok(())
}

fn run_pip_install_with_progress<F>(
    venv_python: &Path,
    stage: &str,
    on_progress: &mut F,
) -> Result<()>
where
    F: FnMut(SetupProgress),
{
    let mut child = Command::new(venv_python)
        .args([
            "-m",
            "pip",
            "install",
            "--disable-pip-version-check",
            "--progress-bar",
            "off",
            PADDLE_PACKAGE,
            PADDLEOCR_PACKAGE,
        ])
        .env("PYTHONUNBUFFERED", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("安装 PaddleOCR 失败: 无法启动 pip")?;

    let stdout = child.stdout.take().context("无法读取 pip 标准输出")?;
    let stderr = child.stderr.take().context("无法读取 pip 错误输出")?;

    let stderr_handle = std::thread::spawn(move || {
        let mut last_error = None;
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                last_error = Some(trimmed.to_string());
            }
        }
        last_error
    });

    let mut current_fraction = 0.20_f32;
    let mut seen_packages = 0_usize;
    let mut last_stdout_line = None;

    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            last_stdout_line = Some(trimmed.to_string());
        }
        if let Some((fraction, detail)) =
            parse_pip_progress_line(trimmed, &mut seen_packages, current_fraction)
        {
            current_fraction = current_fraction.max(fraction);
            on_progress(SetupProgress {
                fraction: current_fraction,
                stage: stage.to_string(),
                detail,
            });
        }
    }

    let status = child.wait().context("等待 pip 安装进程失败")?;
    let last_stderr = stderr_handle.join().ok().flatten();

    if !status.success() {
        let detail = last_stderr
            .or(last_stdout_line)
            .unwrap_or_else(|| format!("退出码 {status}"));
        bail!("安装 PaddleOCR 失败: {detail}");
    }

    Ok(())
}

fn parse_pip_progress_line(
    line: &str,
    seen_packages: &mut usize,
    current_fraction: f32,
) -> Option<(f32, String)> {
    if let Some(rest) = line.strip_prefix("Collecting ") {
        let pkg = rest.split_whitespace().next().unwrap_or(rest);
        *seen_packages += 1;
        let ratio = (*seen_packages as f32) / (*seen_packages as f32 + 12.0);
        let fraction = 0.22 + ratio * 0.40;
        return Some((fraction, format!("正在获取 {pkg}…")));
    }

    if let Some(rest) = line.strip_prefix("Downloading ") {
        let summary = shorten_pip_artifact(rest);
        let fraction = (current_fraction + 0.015).min(0.66);
        return Some((fraction, format!("正在下载 {summary}…")));
    }

    if let Some(rest) = line.strip_prefix("Using cached ") {
        let summary = shorten_pip_artifact(rest);
        let fraction = (current_fraction + 0.01).min(0.66);
        return Some((fraction, format!("使用本地缓存 {summary}…")));
    }

    if let Some(rest) = line.strip_prefix("Building wheel for ") {
        let pkg = rest.split_whitespace().next().unwrap_or(rest);
        return Some((0.68, format!("正在构建 {pkg}…")));
    }

    if line.starts_with("Installing collected packages:") {
        return Some((0.74, "正在安装依赖包（耗时较长，请稍候）…".to_string()));
    }

    if line.starts_with("Successfully installed") {
        return Some((0.86, "依赖安装完成".to_string()));
    }

    None
}

fn shorten_pip_artifact(raw: &str) -> String {
    let mut parts = raw.split_whitespace();
    let Some(first) = parts.next() else {
        return raw.to_string();
    };
    let filename = first.rsplit('/').next().unwrap_or(first);
    let short_name = filename.split('-').take(2).collect::<Vec<_>>().join("-");
    let display_name = if short_name.is_empty() {
        filename
    } else {
        short_name.as_str()
    };

    let rest: Vec<&str> = parts.collect();
    if rest.is_empty() {
        display_name.to_string()
    } else {
        format!("{display_name} {}", rest.join(" "))
    }
}

fn detect_setup_backend() -> Result<SetupBackend> {
    if let Some((program, version)) = find_uv() {
        return Ok(SetupBackend::Uv { program, version });
    }
    if let Some((program, version)) = find_system_python() {
        return Ok(SetupBackend::SystemPython { program, version });
    }

    bail!(
        "未找到 uv 或可用的 Python（需要 3.10–3.13）。\
        paddlepaddle 官方暂未发布 Python 3.14 的预编译包，\
        推荐安装 uv（如 sudo pacman -S uv），或安装 python3.10–3.13 之一"
    )
}

fn find_uv() -> Option<(PathBuf, String)> {
    for candidate in crate::platform::python::uv_candidates() {
        let Ok(output) = Command::new(&candidate).arg("--version").output() else {
            continue;
        };
        if !output.status.success() {
            continue;
        }
        let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !version.is_empty() {
            return Some((candidate, version));
        }
    }
    None
}

fn configure_uv_env(command: &mut Command) {
    command
        .env("UV_PYTHON_INSTALL_DIR", uv_python_dir())
        .env("UV_CACHE_DIR", uv_cache_dir())
        .env("UV_PYTHON_DOWNLOADS", "automatic")
        .env("NO_COLOR", "1");
}

fn uv_python_dir() -> PathBuf {
    dirs::data_dir()
        .map(|dir| dir.join("ncaptura/python"))
        .unwrap_or_else(|| PathBuf::from("~/.local/share/ncaptura/python"))
}

fn uv_cache_dir() -> PathBuf {
    dirs::cache_dir()
        .map(|dir| dir.join("ncaptura/uv-cache"))
        .unwrap_or_else(|| PathBuf::from("~/.cache/ncaptura/uv-cache"))
}

fn run_uv_venv_with_progress<F>(
    uv: &Path,
    venv_dir: &Path,
    stage: &str,
    on_progress: &mut F,
) -> Result<()>
where
    F: FnMut(SetupProgress),
{
    let mut cmd = Command::new(uv);
    configure_uv_env(&mut cmd);
    let mut child = cmd
        .args([
            "venv",
            "--no-project",
            "--clear",
            "--python",
            UV_MANAGED_PYTHON,
            "--color",
            "never",
            "--no-progress",
        ])
        .arg(venv_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("使用 uv 创建虚拟环境失败: 无法启动 uv")?;

    let stdout = child.stdout.take().context("无法读取 uv 标准输出")?;
    let stderr = child.stderr.take().context("无法读取 uv 错误输出")?;

    let stdout_handle = std::thread::spawn(move || {
        let mut last = None;
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                last = Some(trimmed.to_string());
            }
        }
        last
    });

    let mut current_fraction = 0.10_f32;
    let mut last_stderr = None;

    for line in BufReader::new(stderr).lines().map_while(Result::ok) {
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            last_stderr = Some(trimmed.to_string());
        }
        if let Some((fraction, detail)) = parse_uv_venv_line(trimmed) {
            current_fraction = current_fraction.max(fraction);
            on_progress(SetupProgress {
                fraction: current_fraction,
                stage: stage.to_string(),
                detail,
            });
        }
    }

    let status = child.wait().context("等待 uv 创建虚拟环境失败")?;
    let last_stdout = stdout_handle.join().ok().flatten();

    if !status.success() {
        let detail = last_stderr
            .or(last_stdout)
            .unwrap_or_else(|| format!("退出码 {status}"));
        bail!("使用 uv 创建虚拟环境失败: {detail}");
    }

    Ok(())
}

fn run_uv_pip_install_with_progress<F>(
    uv: &Path,
    venv_python: &Path,
    stage: &str,
    on_progress: &mut F,
) -> Result<()>
where
    F: FnMut(SetupProgress),
{
    let mut cmd = Command::new(uv);
    configure_uv_env(&mut cmd);
    let mut child = cmd
        .args([
            "pip",
            "install",
            "--color",
            "never",
            "--no-progress",
            "--python",
        ])
        .arg(venv_python)
        .args([PADDLE_PACKAGE, PADDLEOCR_PACKAGE])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("使用 uv 安装 PaddleOCR 失败: 无法启动 uv")?;

    let stdout = child.stdout.take().context("无法读取 uv 标准输出")?;
    let stderr = child.stderr.take().context("无法读取 uv 错误输出")?;

    let stdout_handle = std::thread::spawn(move || {
        let mut last = None;
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                last = Some(trimmed.to_string());
            }
        }
        last
    });

    let mut current_fraction = 0.22_f32;
    let mut seen_downloads = 0_usize;
    let mut last_stderr = None;

    for line in BufReader::new(stderr).lines().map_while(Result::ok) {
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            last_stderr = Some(trimmed.to_string());
        }
        if let Some((fraction, detail)) =
            parse_uv_pip_progress_line(trimmed, &mut seen_downloads, current_fraction)
        {
            current_fraction = current_fraction.max(fraction);
            on_progress(SetupProgress {
                fraction: current_fraction,
                stage: stage.to_string(),
                detail,
            });
        }
    }

    let status = child.wait().context("等待 uv 安装进程失败")?;
    let last_stdout = stdout_handle.join().ok().flatten();

    if !status.success() {
        let detail = last_stderr
            .or(last_stdout)
            .unwrap_or_else(|| format!("退出码 {status}"));
        bail!("使用 uv 安装 PaddleOCR 失败: {detail}");
    }

    Ok(())
}

fn parse_uv_venv_line(line: &str) -> Option<(f32, String)> {
    if line.starts_with("Downloading ") {
        return Some((0.12, format!("正在下载 Python {UV_MANAGED_PYTHON} 运行时…")));
    }
    if line.starts_with("Using CPython ") {
        return Some((
            0.16,
            format!("正在创建 Python {UV_MANAGED_PYTHON} 虚拟环境…"),
        ));
    }
    if line.starts_with("Creating virtual environment") {
        return Some((0.18, "正在初始化虚拟环境目录…".to_string()));
    }
    None
}

fn parse_uv_pip_progress_line(
    line: &str,
    seen_downloads: &mut usize,
    current_fraction: f32,
) -> Option<(f32, String)> {
    if line.starts_with("Resolved ") {
        return Some((0.32, format!("依赖解析完成（{line}）")));
    }
    if let Some(rest) = line.strip_prefix("Downloading ") {
        *seen_downloads += 1;
        let ratio = (*seen_downloads as f32) / (*seen_downloads as f32 + 10.0);
        let fraction = (0.34 + ratio * 0.34).max(current_fraction);
        let summary = shorten_pip_artifact(rest);
        return Some((fraction, format!("正在下载 {summary}…")));
    }
    if line.starts_with("Downloaded ") {
        return Some((0.70, "依赖下载完成，正在准备安装…".to_string()));
    }
    if line.starts_with("Prepared ") {
        return Some((0.76, "正在安装依赖包…".to_string()));
    }
    if line.starts_with("Installed ") {
        return Some((0.86, "依赖安装完成".to_string()));
    }
    None
}

fn find_system_python() -> Option<(PathBuf, String)> {
    for candidate in crate::platform::python::interpreter_candidates() {
        let Ok(output) = Command::new(&candidate)
            .args([
                "-c",
                "import sys; print(f'{sys.version_info.major}.{sys.version_info.minor}')",
            ])
            .output()
        else {
            continue;
        };
        if !output.status.success() {
            continue;
        }

        let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if supported_python_version(&version) {
            return Some((candidate, version));
        }
    }

    None
}

fn supported_python_version(version: &str) -> bool {
    let Some((major, minor)) = version.split_once('.') else {
        return false;
    };
    major == "3" && matches!(minor.parse::<u32>(), Ok(10..=13))
}

pub fn model_dir() -> PathBuf {
    if let Some(configured) = &crate::config::get().ocr.model_dir {
        return crate::config::expand_tilde(configured);
    }
    dirs::data_dir()
        .map(|dir| dir.join("ncaptura/models"))
        .unwrap_or_else(|| PathBuf::from("~/.local/share/ncaptura/models"))
}

fn run_inherited(command: &mut Command, context_message: &str) -> Result<()> {
    let status = command
        .status()
        .with_context(|| format!("{context_message}: 无法启动命令"))?;
    if !status.success() {
        bail!("{context_message}: 退出码 {}", status);
    }
    Ok(())
}

fn default_venv_dir() -> Option<PathBuf> {
    dirs::data_dir().map(|dir| dir.join("ncaptura/ocr-venv"))
}

#[cfg(test)]
fn default_venv_python() -> Option<PathBuf> {
    default_venv_dir().map(|dir| crate::platform::python::venv_python(&dir))
}

fn materialize_helper() -> Result<PathBuf> {
    let cache_dir = dirs::cache_dir()
        .context("无法确定缓存目录")?
        .join("ncaptura");
    fs::create_dir_all(&cache_dir).context("无法创建 OCR 缓存目录")?;

    let helper_path = cache_dir.join("ocr_helper.py");
    let existing = fs::read_to_string(&helper_path).ok();
    if existing.as_deref() != Some(HELPER_SOURCE) {
        fs::write(&helper_path, HELPER_SOURCE).context("无法写入 OCR 辅助脚本")?;
    }

    Ok(helper_path)
}

fn last_non_empty_line(output: &str) -> Option<&str> {
    output.lines().rev().find(|line| !line.trim().is_empty())
}

fn parse_helper_output(payload: &str) -> Result<OcrOutcome> {
    let value: serde_json::Value =
        serde_json::from_str(payload).context("OCR 输出不是有效 JSON")?;

    if let Some(error) = value.get("error").and_then(|item| item.as_str()) {
        bail!("OCR 识别失败: {error}");
    }

    let lines = value
        .get("lines")
        .and_then(|item| item.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();

    Ok(OcrOutcome { lines })
}

#[cfg(test)]
mod tests {
    use super::{
        last_non_empty_line, parse_helper_output, parse_pip_progress_line,
        parse_uv_pip_progress_line, parse_uv_venv_line, shorten_pip_artifact,
    };

    #[test]
    fn parses_lines_payload() {
        let outcome = parse_helper_output(r#"{"lines": ["第一行", "第二行"]}"#).unwrap();
        assert_eq!(outcome.lines, vec!["第一行", "第二行"]);
        assert_eq!(outcome.text(), "第一行\n第二行");
    }

    #[test]
    fn rejects_error_payload() {
        let err = parse_helper_output(r#"{"error": "模型加载失败"}"#).unwrap_err();
        assert!(err.to_string().contains("模型加载失败"));
    }

    #[test]
    #[ignore = "需要真实 OCR Python 环境与测试图片，通过 NCAPTURA_OCR_TEST_IMAGE 显式运行"]
    fn recognizes_real_image_with_paddle_engine() {
        let image = std::env::var_os("NCAPTURA_OCR_TEST_IMAGE")
            .expect("设置 NCAPTURA_OCR_TEST_IMAGE 指向包含文字的测试图片");
        let engine = super::PaddleOcrEngine::resolve().unwrap();
        let outcome = engine.recognize(std::path::Path::new(&image)).unwrap();
        assert!(!outcome.text().trim().is_empty());
    }

    #[test]
    fn rejects_non_json_payload() {
        assert!(parse_helper_output("not json").is_err());
    }

    #[test]
    fn takes_last_non_empty_line() {
        assert_eq!(
            last_non_empty_line("noise\n{\"lines\": []}\n\n"),
            Some("{\"lines\": []}")
        );
        assert_eq!(last_non_empty_line(" \n\n"), None);
    }

    #[test]
    fn parses_pip_progress_monotonically() {
        let mut seen = 0;
        let (f1, d1) = parse_pip_progress_line("Collecting paddlepaddle==3.2.2", &mut seen, 0.20)
            .expect("collecting line");
        assert!(f1 > 0.22 && f1 < 0.62);
        assert!(d1.contains("paddlepaddle==3.2.2"));

        let (f2, d2) = parse_pip_progress_line(
            "Downloading paddlepaddle-3.2.2-cp312-cp312-manylinux.whl (150.2 MB)",
            &mut seen,
            f1,
        )
        .expect("downloading line");
        assert!(f2 > f1);
        assert!(d2.contains("paddlepaddle-3.2.2"));
        assert!(d2.contains("(150.2 MB)"));

        let (f3, _) =
            parse_pip_progress_line("Installing collected packages: paddlepaddle", &mut seen, f2)
                .expect("installing line");
        assert!(f3 > f2);

        let (f4, _) =
            parse_pip_progress_line("Successfully installed paddlepaddle-3.2.2", &mut seen, f3)
                .expect("success line");
        assert!(f4 > f3);
    }

    #[test]
    fn shortens_pip_wheel_filenames() {
        assert_eq!(
            shorten_pip_artifact("https://example.com/paddleocr-3.0.1-py3-none-any.whl (2.4 MB)"),
            "paddleocr-3.0.1 (2.4 MB)"
        );
    }

    #[test]
    fn parses_uv_progress_lines_monotonically() {
        let (v1, _) = parse_uv_venv_line("Downloading cpython-3.12.8-linux-x86_64").unwrap();
        let (v2, _) = parse_uv_venv_line("Using CPython 3.12.8").unwrap();
        let (v3, _) = parse_uv_venv_line("Creating virtual environment at: /tmp/venv").unwrap();
        assert!(v1 < v2 && v2 < v3);

        let mut seen = 0;
        let (p1, _) = parse_uv_pip_progress_line("Resolved 42 packages in 1.2s", &mut seen, 0.22)
            .expect("resolved");
        let (p2, d2) =
            parse_uv_pip_progress_line("Downloading paddlepaddle (150.2MiB)", &mut seen, p1)
                .expect("downloading");
        assert!(d2.contains("paddlepaddle"));
        let (p3, _) = parse_uv_pip_progress_line("Downloaded 42 packages in 5.0s", &mut seen, p2)
            .expect("downloaded");
        let (p4, _) = parse_uv_pip_progress_line("Prepared 42 packages in 2.0s", &mut seen, p3)
            .expect("prepared");
        let (p5, _) = parse_uv_pip_progress_line("Installed 42 packages in 0.8s", &mut seen, p4)
            .expect("installed");
        assert!(p1 < p2 && p2 < p3 && p3 < p4 && p4 < p5);
    }
}
