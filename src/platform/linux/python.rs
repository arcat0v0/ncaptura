use std::path::{Path, PathBuf};

pub fn uv_candidates() -> Vec<PathBuf> {
    let mut candidates = vec![PathBuf::from("uv"), PathBuf::from("/usr/bin/uv")];
    if let Some(home) = dirs::home_dir() {
        candidates.push(home.join(".local/bin/uv"));
        candidates.push(home.join(".cargo/bin/uv"));
    }
    candidates
}

pub fn interpreter_candidates() -> Vec<PathBuf> {
    [
        "/usr/bin/python3.13",
        "/usr/bin/python3.12",
        "/usr/bin/python3.11",
        "/usr/bin/python3.10",
        "python3.13",
        "python3.12",
        "python3.11",
        "python3.10",
        "/usr/bin/python3",
        "python3",
    ]
    .into_iter()
    .map(PathBuf::from)
    .collect()
}

pub fn venv_python(venv_dir: &Path) -> PathBuf {
    venv_dir.join("bin/python")
}
