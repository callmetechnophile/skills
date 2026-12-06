use crate::config::LaunchConfig;
use crate::RouterError;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct LaunchRequest {
    pub executable: String,
    pub args: Vec<String>,
    pub working_dir: Option<PathBuf>,
    pub env: HashMap<String, String>,
    pub timeout_ms: Option<u64>,
    pub authorized: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LaunchResult {
    pub executable: String,
    pub args: Vec<String>,
    pub exit_code: i32,
    pub timed_out: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Executes an external runtime or bundle using argument arrays (never shell interpolation)
/// after validating explicit authorization, allowlist policy, and executable path.
pub fn execute_external_bundle(
    policy: &LaunchConfig,
    req: &LaunchRequest,
) -> Result<LaunchResult, RouterError> {
    if !policy.allow_external_execution {
        return Err(RouterError::Custom(
            "External execution blocked by policy (launch.allowExternalExecution is false)."
                .to_string(),
        ));
    }
    if !req.authorized {
        return Err(RouterError::Custom(
            "External execution blocked: explicit authorization (--authorize) is required."
                .to_string(),
        ));
    }
    let exe_trimmed = req.executable.trim();
    if exe_trimmed.is_empty() || exe_trimmed.contains('\0') {
        return Err(RouterError::Custom(
            "Invalid executable path for external launch.".to_string(),
        ));
    }
    if !policy.allowed_executables.is_empty()
        && !policy
            .allowed_executables
            .iter()
            .any(|allowed| allowed == exe_trimmed)
    {
        return Err(RouterError::Custom(format!(
            "Executable '{}' is not in launch.allowedExecutables allowlist.",
            exe_trimmed
        )));
    }
    if let Some(ref wd) = req.working_dir {
        if !wd.is_dir() {
            return Err(RouterError::Custom(format!(
                "Working directory does not exist: {}",
                wd.display()
            )));
        }
    }

    let timeout = Duration::from_millis(req.timeout_ms.unwrap_or(policy.default_timeout_ms));
    let mut cmd = Command::new(exe_trimmed);
    cmd.args(&req.args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(ref wd) = req.working_dir {
        cmd.current_dir(wd);
    }
    for (k, v) in &req.env {
        cmd.env(k, v);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| RouterError::Custom(format!("Failed to launch '{}': {}", exe_trimmed, e)))?;

    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                let output = child.wait_with_output()?;
                return Ok(LaunchResult {
                    executable: exe_trimmed.to_string(),
                    args: req.args.clone(),
                    exit_code: output.status.code().unwrap_or(1),
                    timed_out: false,
                    stdout: String::from_utf8_lossy(&output.stdout).to_string(),
                    stderr: String::from_utf8_lossy(&output.stderr).to_string(),
                });
            }
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let output = child.wait_with_output()?;
                    return Ok(LaunchResult {
                        executable: exe_trimmed.to_string(),
                        args: req.args.clone(),
                        exit_code: 124,
                        timed_out: true,
                        stdout: String::from_utf8_lossy(&output.stdout).to_string(),
                        stderr: String::from_utf8_lossy(&output.stderr).to_string(),
                    });
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            Err(e) => return Err(RouterError::Io(e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_launcher_requires_policy_and_explicit_authorization() {
        let denied_policy = LaunchConfig::default();
        let req = LaunchRequest {
            executable: "node".to_string(),
            args: vec!["--version".to_string()],
            working_dir: None,
            env: HashMap::new(),
            timeout_ms: Some(5_000),
            authorized: true,
        };
        assert!(execute_external_bundle(&denied_policy, &req).is_err());

        let allowed_policy = LaunchConfig {
            allow_external_execution: true,
            default_timeout_ms: 5_000,
            allowed_executables: vec!["node".to_string()],
        };
        let unauth_req = LaunchRequest {
            authorized: false,
            ..req.clone()
        };
        assert!(execute_external_bundle(&allowed_policy, &unauth_req).is_err());

        let blocked_exe_req = LaunchRequest {
            executable: "sh".to_string(),
            ..req
        };
        assert!(execute_external_bundle(&allowed_policy, &blocked_exe_req).is_err());
    }
}
