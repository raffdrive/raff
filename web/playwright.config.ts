import { defineConfig, devices } from "@playwright/test";

// These tests use a real Raff. `./check browser` starts one in containers.
export default defineConfig({
  testDir: "tests",
  forbidOnly: !!process.env.CI,
  fullyParallel: true,
  reporter: "list",
  use: { baseURL: process.env.RAFF_URL ?? "http://localhost:8480", trace: "retain-on-failure" },
  projects: [
    { name: "desktop", use: devices["Desktop Chrome"] },
    { name: "phone", use: devices["Pixel 7"] },
  ],
});
