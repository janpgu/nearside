import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  server: { host: "127.0.0.1", port: 1420, strictPort: true },
  // ios/Tests uses the Node test runner.
  test: { include: ["src/**/*.test.{ts,tsx}"] },
});
