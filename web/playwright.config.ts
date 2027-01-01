import { defineConfig, devices } from "@playwright/test";

/** The browser of Sam, who set up this Raff and stays logged in. */
export const sam = "test-results/sam.json";

/** GitHub is slow. How fast Raff feels is measured elsewhere, see `speed.ts`. */
const patience = process.env.CI ? 15_000 : 5000;

// These tests use a real Raff. `./check browser` starts a new one in containers.
export default defineConfig({
  testDir: "tests",
  forbidOnly: !!process.env.CI,
  fullyParallel: true,
  // GitHub has few processors, but the tests mostly wait.
  workers: process.env.CI ? 2 : undefined,
  timeout: patience * 6,
  expect: { timeout: patience },
  reporter: "list",
  use: {
    baseURL: process.env.RAFF_URL ?? "http://localhost:8480",
    trace: "retain-on-failure",
    actionTimeout: patience,
    // Raff knows the SSO as http://dex:5556, so the browser has to find it there too. And public
    // links lead to the second port.
    launchOptions: {
      args: [
        `--host-resolver-rules=MAP dex:5556 ${process.env.RAFF_SSO}, MAP share.example.com:80 ${process.env.RAFF_LINKS}`,
      ],
    },
  },
  projects: [
    { name: "setup", testMatch: "setup.ts", use: devices["Desktop Chrome"] },
    {
      name: "desktop",
      dependencies: ["setup"],
      use: { ...devices["Desktop Chrome"], storageState: sam },
    },
    { name: "phone", dependencies: ["setup"], use: { ...devices["Pixel 7"], storageState: sam } },
    // Changes something for everybody, so it waits until the others are done.
    {
      name: "alone",
      testMatch: "alone.ts",
      dependencies: ["desktop", "phone"],
      use: { ...devices["Pixel 7"], storageState: sam },
    },
    {
      name: "speed",
      testMatch: "speed.ts",
      fullyParallel: false,
      use: { ...devices["Pixel 7"], storageState: sam, trace: "off" },
    },
  ],
});
