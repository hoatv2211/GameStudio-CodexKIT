import { spawnSync } from 'node:child_process';
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from 'node:fs';
import { hostname, tmpdir } from 'node:os';
import { delimiter, dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const appRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const commandShell = process.env.ComSpec ?? 'cmd.exe';
const windowsRoot = process.env.SystemRoot ?? 'C:\\Windows';
const harmlessTestExecutable = join(windowsRoot, 'System32', 'hostname.exe');

function copyRequiredScript(name: string, destination: string) {
  const source = join(appRoot, name);
  expect(existsSync(source), `${name} must exist in the app root`).toBe(true);
  copyFileSync(source, destination);
}

function createFakeNpm(fakeBin: string) {
  mkdirSync(fakeBin, { recursive: true });
  writeFileSync(
    join(fakeBin, 'npm.cmd'),
    [
      '@echo off',
      '>>"%FAKE_NPM_LOG%" echo %*',
      'if /I "%~1"=="ci" (',
      '  if not exist "node_modules" mkdir "node_modules"',
      '  exit /b 0',
      ')',
      'if /I "%~1"=="run" if /I "%~2"=="package" (',
      '  if defined FAKE_PACKAGE_EXIT exit /b %FAKE_PACKAGE_EXIT%',
      '  if /I "%FAKE_PACKAGE_ARTIFACT%"=="missing" exit /b 0',
      '  if not exist "..\\target\\release" mkdir "..\\target\\release"',
      '  copy /y "%FAKE_APP_SOURCE%" "..\\target\\release\\game-studio-desktop.exe" >nul',
      '  exit /b 0',
      ')',
      'exit /b 9',
      '',
    ].join('\r\n'),
  );
}

function runBatch(
  script: string,
  cwd: string,
  fakeBin: string,
  logPath: string,
  extraEnvironment: NodeJS.ProcessEnv = {},
) {
  return spawnSync(commandShell, ['/d', '/c', script], {
    cwd,
    encoding: 'utf8',
    env: {
      ...process.env,
      FAKE_APP_SOURCE: harmlessTestExecutable,
      FAKE_NPM_LOG: logPath,
      PATH: `${fakeBin}${delimiter}${process.env.PATH ?? ''}`,
      ...extraEnvironment,
    },
  });
}

function npmCalls(logPath: string) {
  return readFileSync(logPath, 'utf8')
    .split(/\r?\n/u)
    .map((line) => line.trim())
    .filter(Boolean);
}

describe('Windows app convenience scripts', () => {
  test('build.bat installs missing dependencies and packages from its own directory', () => {
    const root = mkdtempSync(join(tmpdir(), 'game-studio-build-bat-'));

    try {
      const app = join(root, 'app');
      const caller = join(root, 'caller');
      const fakeBin = join(root, 'fake-bin');
      const logPath = join(root, 'npm.log');
      mkdirSync(app);
      mkdirSync(caller);
      createFakeNpm(fakeBin);
      copyRequiredScript('build.bat', join(app, 'build.bat'));

      const result = runBatch(join(app, 'build.bat'), caller, fakeBin, logPath);

      expect(result.status, result.stderr || result.stdout).toBe(0);
      expect(npmCalls(logPath)).toEqual(['ci', 'run package']);
      expect(existsSync(join(root, 'target', 'release', 'game-studio-desktop.exe'))).toBe(true);
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  });

  test('run.bat builds a missing release executable and then runs it', () => {
    const root = mkdtempSync(join(tmpdir(), 'game-studio-run-bat-'));

    try {
      const app = join(root, 'app');
      const caller = join(root, 'caller');
      const fakeBin = join(root, 'fake-bin');
      const logPath = join(root, 'npm.log');
      mkdirSync(app);
      mkdirSync(caller);
      createFakeNpm(fakeBin);
      copyRequiredScript('build.bat', join(app, 'build.bat'));
      copyRequiredScript('run.bat', join(app, 'run.bat'));

      const result = runBatch(join(app, 'run.bat'), caller, fakeBin, logPath);

      expect(result.status, result.stderr || result.stdout).toBe(0);
      expect(result.stdout.toLowerCase()).toContain(hostname().toLowerCase());
      expect(npmCalls(logPath)).toEqual(['ci', 'run package']);
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  });

  test('build.bat preserves the package failure exit code', () => {
    const root = mkdtempSync(join(tmpdir(), 'game-studio-build-failure-'));

    try {
      const app = join(root, 'app');
      const fakeBin = join(root, 'fake-bin');
      const logPath = join(root, 'npm.log');
      mkdirSync(join(app, 'node_modules'), { recursive: true });
      createFakeNpm(fakeBin);
      copyRequiredScript('build.bat', join(app, 'build.bat'));

      const result = runBatch(join(app, 'build.bat'), root, fakeBin, logPath, {
        FAKE_PACKAGE_EXIT: '23',
      });

      expect(result.status).toBe(23);
      expect(npmCalls(logPath)).toEqual(['run package']);
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  });

  test('build.bat fails when packaging succeeds without the release executable', () => {
    const root = mkdtempSync(join(tmpdir(), 'game-studio-build-missing-artifact-'));

    try {
      const app = join(root, 'app');
      const fakeBin = join(root, 'fake-bin');
      const logPath = join(root, 'npm.log');
      mkdirSync(join(app, 'node_modules'), { recursive: true });
      createFakeNpm(fakeBin);
      copyRequiredScript('build.bat', join(app, 'build.bat'));

      const result = runBatch(join(app, 'build.bat'), root, fakeBin, logPath, {
        FAKE_PACKAGE_ARTIFACT: 'missing',
      });

      expect(result.status).not.toBe(0);
      expect(`${result.stdout}\n${result.stderr}`.toLowerCase()).toContain('without creating');
      expect(npmCalls(logPath)).toEqual(['run package']);
      expect(existsSync(join(root, 'target', 'release', 'game-studio-desktop.exe'))).toBe(false);
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  });

  test('run.bat preserves a build failure exit code', () => {
    const root = mkdtempSync(join(tmpdir(), 'game-studio-run-failure-'));

    try {
      const app = join(root, 'app');
      const fakeBin = join(root, 'fake-bin');
      const logPath = join(root, 'npm.log');
      mkdirSync(join(app, 'node_modules'), { recursive: true });
      createFakeNpm(fakeBin);
      copyRequiredScript('build.bat', join(app, 'build.bat'));
      copyRequiredScript('run.bat', join(app, 'run.bat'));

      const result = runBatch(join(app, 'run.bat'), root, fakeBin, logPath, {
        FAKE_PACKAGE_EXIT: '23',
      });

      expect(result.status).toBe(23);
      expect(npmCalls(logPath)).toEqual(['run package']);
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  });
});
