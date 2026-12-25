use std::io::Write;
use std::process::{Command, Stdio};

/// 将文本写入 macOS 系统剪贴板（零外部依赖，直接调用原生 pbcopy）
pub fn copy_to_clipboard(text: &str) -> Result<(), String> {
    let mut child = Command::new("pbcopy")
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("failed to spawn pbcopy: {}", e))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(text.as_bytes())
            .map_err(|e| format!("failed to write to pbcopy: {}", e))?;
    }

    let status = child
        .wait()
        .map_err(|e| format!("pbcopy wait error: {}", e))?;

    if status.success() {
        Ok(())
    } else {
        Err(format!("pbcopy exited with status: {}", status))
    }
}
