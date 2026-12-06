import { spawnSync } from 'node:child_process';
import path from 'node:path';
import { SkillRouterConfig } from '../config/index.js';

export interface LaunchRequest {
  executable: string;
  args: string[];
  workingDir?: string;
  timeoutMs?: number;
  authorize: boolean;
}

export interface LaunchResult {
  executable: string;
  args: string[];
  exit_code: number;
  stdout: string;
  stderr: string;
  timed_out: boolean;
}

export function executeExternalBundle(
  request: LaunchRequest,
  config: SkillRouterConfig,
): LaunchResult {
  if (!config.launch.allowExternalExecution) {
    throw new Error(
      'External execution is disabled by policy (launch.allowExternalExecution = false)',
    );
  }
  if (!request.authorize) {
    throw new Error('Explicit --authorize flag is required to launch an external executable');
  }
  if (!request.executable || request.executable.includes('\0')) {
    throw new Error('Invalid executable name');
  }
  if (/[;&|`$<>]/.test(request.executable)) {
    throw new Error(`Unsafe shell metacharacters rejected in executable: ${request.executable}`);
  }

  const allowed = config.launch.allowedExecutables;
  if (allowed.length > 0) {
    const baseName = path.basename(request.executable);
    const isAllowed = allowed.some(
      (entry) => entry === request.executable || path.basename(entry) === baseName,
    );
    if (!isAllowed) {
      throw new Error(`Executable '${request.executable}' is not in launch.allowedExecutables`);
    }
  }

  const timeoutMs = request.timeoutMs ?? config.launch.defaultTimeoutMs;
  const res = spawnSync(request.executable, request.args, {
    cwd: request.workingDir,
    timeout: timeoutMs,
    shell: false,
    encoding: 'utf8',
    windowsHide: true,
  });

  if (res.error) {
    const err = res.error as NodeJS.ErrnoException;
    if (err.code === 'ETIMEDOUT') {
      return {
        executable: request.executable,
        args: request.args,
        exit_code: 124,
        stdout: res.stdout ?? '',
        stderr: res.stderr ?? 'Process timed out',
        timed_out: true,
      };
    }
    throw new Error(`Failed to spawn '${request.executable}': ${err.message}`);
  }

  return {
    executable: request.executable,
    args: request.args,
    exit_code: res.status ?? 1,
    stdout: res.stdout ?? '',
    stderr: res.stderr ?? '',
    timed_out: false,
  };
}
