import process from "node:process";
import { spawnSync } from "node:child_process";
import { mkdtemp, readdir, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { build } from "vite";

if (process.platform !== "win32") throw new Error("WebView2 requires Windows.");

const dir = await mkdtemp(join(tmpdir(), "nearside-webview-"));
try {
  await build({
    configFile: false,
    build: {
      outDir: dir,
      emptyOutDir: false,
      lib: {
        entry: "tests/windows/webview.ts",
        formats: ["iife"],
        name: "NearsideTest",
        fileName: () => "webview.js",
      },
    },
  });
  const result = spawnSync(
    "cargo",
    [
      "test",
      "--locked",
      "--release",
      "--features",
      "custom-protocol,bundled-receiver",
      "--bin",
      "nearside",
      "--",
      "--ignored",
      "--exact",
      "windows_tests::record_and_close",
    ],
    {
      cwd: "src-tauri",
      stdio: "inherit",
      env: {
        ...process.env,
        LOCALAPPDATA: dir,
        WEBVIEW2_USER_DATA_FOLDER: join(dir, "profile"),
        NEARSIDE_TEST_DIR: dir,
      },
    },
  );
  if (result.error) throw result.error;
  if (
    result.status !== 0 ||
    !(await readdir(dir)).some((file) => file.endsWith(".webm"))
  )
    throw new Error("The Windows recording test did not complete.");
} finally {
  await rm(dir, {
    recursive: true,
    force: true,
    maxRetries: 10,
    retryDelay: 200,
  });
}
