#![forbid(unsafe_code)]

use aurex_core::{EngineError, EngineResult};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticSeverity {
    Error,
    Warning,
    Note,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptDiagnostic {
    pub severity: DiagnosticSeverity,
    pub message: String,
    pub file: String,
    pub line: u32,
    pub column: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolLocation {
    pub symbol: String,
    pub file: String,
    pub line: u32,
    pub column: u32,
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptCompileReport {
    pub success: bool,
    pub diagnostics: Vec<ScriptDiagnostic>,
    pub raw_stderr: String,
    pub rust_analyzer_available: bool,
}

/// Manages user-authored Rust script crates inside an Aurex game project.
#[derive(Debug, Default)]
pub struct ScriptManager;

impl ScriptManager {
    #[must_use]
    pub fn list_script_files(project_root: &Path) -> Vec<PathBuf> {
        let src_dir = project_root.join("scripts/src");
        let mut files = Vec::new();
        collect_rs_files(&src_dir, &mut files);
        files.sort();
        files
    }

    pub fn create_script_file(
        project_root: &Path,
        relative_name: &str,
        content: &str,
    ) -> EngineResult<PathBuf> {
        let clean = relative_name.trim().trim_start_matches('/');
        if clean.is_empty() || clean.contains("..") {
            return Err(EngineError::validation("Invalid script filename"));
        }
        let with_ext = if clean.ends_with(".rs") {
            clean.to_string()
        } else {
            format!("{clean}.rs")
        };
        let path = project_root.join("scripts/src").join(with_ext);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, content)?;
        Ok(path)
    }

    /// Invoke `cargo check --message-format=json` on `<project>/scripts/Cargo.toml`
    /// and parse real compiler errors/warnings without fabricating output.
    pub fn compile_project_scripts(project_root: &Path) -> EngineResult<ScriptCompileReport> {
        let manifest = project_root.join("scripts/Cargo.toml");
        if !manifest.exists() {
            return Err(EngineError::not_found(format!(
                "No script Cargo.toml found at {}",
                manifest.display()
            )));
        }

        let ra_ok = Command::new("rust-analyzer")
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);

        let output = Command::new("cargo")
            .arg("check")
            .arg("--manifest-path")
            .arg(&manifest)
            .arg("--message-format=json")
            .output()?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        let mut diagnostics = Vec::new();

        for line in stdout.lines() {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(line)
                && val.get("reason").and_then(|v| v.as_str()) == Some("compiler-message")
                && let Some(msg_obj) = val.get("message")
            {
                let level = msg_obj
                    .get("level")
                    .and_then(|v| v.as_str())
                    .unwrap_or("note");
                let severity = match level {
                    "error" => DiagnosticSeverity::Error,
                    "warning" => DiagnosticSeverity::Warning,
                    _ => DiagnosticSeverity::Note,
                };
                let message = msg_obj
                    .get("message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let (file, line_no, col_no) = msg_obj
                    .get("spans")
                    .and_then(|s| s.as_array())
                    .and_then(|arr| arr.first())
                    .map(|sp| {
                        (
                            sp.get("file_name")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string(),
                            sp.get("line_start").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
                            sp.get("column_start").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
                        )
                    })
                    .unwrap_or_default();

                diagnostics.push(ScriptDiagnostic {
                    severity,
                    message,
                    file,
                    line: line_no,
                    column: col_no,
                });
            }
        }

        Ok(ScriptCompileReport {
            success: output.status.success(),
            diagnostics,
            raw_stderr: stderr,
            rust_analyzer_available: ra_ok,
        })
    }

    /// Lightweight deterministic Rust symbol scanner for Go-To-Definition & Find-References
    /// inside project scripts (complemented by `rust-analyzer` when installed).
    #[must_use]
    pub fn index_symbols(project_root: &Path) -> Vec<SymbolLocation> {
        let mut out = Vec::new();
        for file in Self::list_script_files(project_root) {
            if let Ok(text) = fs::read_to_string(&file) {
                let rel = file
                    .strip_prefix(project_root)
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|_| file.display().to_string());
                for (idx, line) in text.lines().enumerate() {
                    let trimmed = line.trim();
                    for (kw, kind) in [
                        ("pub fn ", "function"),
                        ("fn ", "function"),
                        ("pub struct ", "struct"),
                        ("struct ", "struct"),
                        ("pub enum ", "enum"),
                        ("enum ", "enum"),
                    ] {
                        if let Some(rest) = trimmed.strip_prefix(kw) {
                            let name: String = rest
                                .chars()
                                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                                .collect();
                            if !name.is_empty() {
                                out.push(SymbolLocation {
                                    symbol: name,
                                    file: rel.clone(),
                                    line: (idx + 1) as u32,
                                    column: 1,
                                    kind: kind.to_string(),
                                });
                            }
                            break;
                        }
                    }
                }
            }
        }
        out
    }
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if !dir.exists() {
        return;
    }
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                collect_rs_files(&p, out);
            } else if p.extension().and_then(|e| e.to_str()) == Some("rs") {
                out.push(p);
            }
        }
    }
}
