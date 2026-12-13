import { defineConfig } from "@playwright/test";
import { DEVELOPER_PASSWORD } from "./tests/session";

// The qualified-signature screen (spec 159), apart from community `just e2e`.
// That suite starts `xlarge`, which has no qualified signature. This starts
// `xlarge-sign`: the same server, plus the screen, the fake card and the
// fake timestamp servers. Plans stay off, so the throwaway laboratory keeps
// its modules. The database dies with the process.
const port = "30159";
const client = "1421";

export default defineConfig({
  testDir: "./tests",
  testMatch: /qualified-sign\.spec\.ts/,
  timeout: 240_000,
  workers: 1,
  use: {
    baseURL: `http://127.0.0.1:${client}`,
    locale: "tr-TR",
  },
  webServer: [
    {
      command: `cargo run --quiet --bin xlarge-sign -- --db mem:// --helper on --pos on --scripts on serve --port ${port}`,
      cwd: "../../..",
      url: `http://127.0.0.1:${port}/health`,
      reuseExistingServer: false,
      timeout: 600_000,
      env: {
        XLARGE_DEV_PASSWORD: DEVELOPER_PASSWORD,
        XLARGE_RATE_PER_MINUTE: "100000",
        XLARGE_GUARD: "testing",
      },
    },
    {
      command: `npx vite --port ${client} --host 127.0.0.1`,
      url: `http://127.0.0.1:${client}/`,
      reuseExistingServer: false,
      timeout: 120_000,
      env: { XLARGE_E2E_PORT: port },
    },
  ],
});
