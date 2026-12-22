import { expect, test, type Page } from "@playwright/test";

const ROUTES = [
  "/", "/models", "/models/qwen-0.5b", "/playground", "/agents", "/knowledge", "/workflows",
  "/training", "/evaluations", "/infrastructure", "/infrastructure/connect", "/infrastructure/jobs/19",
  "/security", "/security/gateway", "/security/audit", "/vault",
  "/ledger", "/policy", "/economics", "/developer", "/settings", "/capabilities", "/design-system",
];

// Claims the Studio must never make about security it has not had reviewed.
const FORBIDDEN = /quantum-safe|FIPS[- ]validated|production-ready|verified ZDR|stayed in region|proof of compliance|\bcertified\b|\bcompliant\b|\baudited\b/i;

async function setMode(page: Page, mode: "demo" | "live") {
  await page.addInitScript((m) => localStorage.setItem("intelos-studio:data-source", m), mode);
}

function collectErrors(page: Page) {
  const errors: string[] = [];
  page.on("pageerror", (e) => errors.push(e.message));
  page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
  return errors;
}

for (const route of ROUTES) {
  test(`demo ${route} renders, without errors or forbidden claims`, async ({ page }) => {
    await setMode(page, "demo");
    const errors = collectErrors(page);
    await page.goto(route);
    await expect(page.locator("main h1").first()).toBeVisible();
    await page.waitForLoadState("networkidle");
    const text = await page.locator("main").innerText();
    expect(text).not.toMatch(FORBIDDEN);
    expect(errors, errors.join("\n")).toEqual([]);
  });
}

test("demo mode is labelled as demonstration data", async ({ page }) => {
  await setMode(page, "demo");
  await page.goto("/");
  await expect(page.getByText("Demonstration organisation").first()).toBeVisible();
});

for (const route of ["/security/gateway", "/security/audit", "/vault"]) {
  test(`${route} is marked review-gated, not operational`, async ({ page }) => {
    await page.goto(route);
    await expect(page.getByText("Not operational, and not a protection.")).toBeVisible();
  });
}

test("live mode never shows the demo organisation", async ({ page }) => {
  await setMode(page, "live");
  await page.goto("/");
  await expect(page.getByText("Read through the Studio server").first()).toBeVisible();
  await page.waitForLoadState("networkidle");
  await expect(page.getByText("Northwind")).toHaveCount(0);
});

test("demo agents show recorded contract evidence, with broken contracts and their runs", async ({ page }) => {
  await setMode(page, "demo");
  await page.goto("/agents");
  const list = page.locator("#contract-evidence");
  await expect(list.getByRole("option")).toHaveCount(3);
  await list.getByRole("option", { name: /order-intake/ }).click();
  const detail = page.locator("#contract-detail");
  await expect(detail.getByRole("heading", { name: "agent:order-intake" })).toBeVisible();
  await expect(detail.getByTestId("contract-no-confirm")).toContainText("po-1342");
  await expect(detail.getByTestId("contract-bounded")).toContainText("Held");
  await list.getByRole("option", { name: /refund-assistant/ }).click();
  await expect(detail.getByText(/21 completed is fewer than the 50 required/)).toBeVisible();
});

test("design-only pages are unavailable in live mode", async ({ page }) => {
  await setMode(page, "live");
  await page.goto("/agents");
  await expect(page.getByText(/Agent Studio is design-only/).first()).toBeVisible();
});

test("with reduced motion every figure is shown at its final value", async ({ page }) => {
  await setMode(page, "demo");
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");
  await expect(page.getByText("passing", { exact: true })).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.classList.contains("motion-ok"))).toBe(false);
  const hidden = await page.locator("[data-enter], [data-stagger] > *").evaluateAll((els) => els.filter((e) => getComputedStyle(e).opacity === "0").length);
  expect(hidden).toBe(0);
});

test("live mode without a control API keeps writes off and says what to configure", async ({ page }) => {
  await setMode(page, "live");
  await page.goto("/settings");
  await expect(page.getByTestId("live-backend")).toContainText("CLI bridge");
  await expect(page.getByTestId("writes-status")).toContainText("Disabled");
  await expect(page.getByTestId("writes-status")).toContainText("INTELOS_API_URL");
});

test("demo mode does not offer to deploy", async ({ page }) => {
  await setMode(page, "demo");
  await page.goto("/models");
  await expect(page.getByText(/this Studio does not deploy anything in demo mode/)).toBeVisible();
  await expect(page.getByRole("button", { name: "Deploy…" })).toHaveCount(0);
});
