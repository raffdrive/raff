import { defineConfig, devices } from "@playwright/test";

/** The browser of Sam, who set up this Raff and stays logged in. */
export const sam = "test-results/sam.json";

// These tests use a real Raff. `./check browser` starts a new one in containers.
export default defineConfig({
  testDir: "tests",
  forbidOnly: !!process.env.CI,
  fullyParallel: true,
  reporter: "list",
  use: { baseURL: process.env.RAFF_URL ?? "http://localhost:8480", trace: "retain-on-failure" },
  projects: [
    { name: "setup", testMatch: "setup.ts", use: devices["Desktop Chrome"] },
    {
      name: "desktop",
      dependencies: ["setup"],
      use: { ...devices["Desktop Chrome"], storageState: sam },
    },
    { name: "phone", dependencies: ["setup"], use: { ...devices["Pixel 7"], storageState: sam } },
  ],
});
