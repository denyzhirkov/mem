import { defineConfig } from "vitest/config";

// Separate from vite.config.ts: vite-plugin-solid defaults tests to jsdom, which the DOM-less tidy tests don't need.
export default defineConfig({ test: { environment: "node", include: ["src/**/*.test.ts"] } });
