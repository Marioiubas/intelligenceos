import { expect, test } from "@playwright/test";

const ROUTES = ["/", "/platform", "/security", "/pricing", "/company"];
const FORBIDDEN = /quantum-safe|FIPS[- ]validated|production-ready|verified ZDR|stayed in region|proof of compliance|\bcertified\b|\bcompliant\b|\baudited\b/i;

for (const route of ROUTES) {
  test(`${route} renders without errors or forbidden claims`, async ({ page }) => {
    const errors: string[] = [];
    page.on("pageerror", (e) => errors.push(e.message));
    await page.goto(route);
    await expect(page.locator("h1")).toBeVisible();
    expect(await page.locator("body").innerText()).not.toMatch(FORBIDDEN);
    expect(errors, errors.join("\n")).toEqual([]);
  });
}

test("the home page replays the recorded decision", async ({ page }) => {
  await page.goto("/");
  await page.locator("[data-replay]").scrollIntoViewIfNeeded();
  await expect(page.getByText("data class restricted is not allowed at external locations")).toBeVisible({ timeout: 15_000 });
  await expect(page.getByText('{"sku": "RT-0981", "quantity": 250}')).toBeVisible();
});

test("pricing is labelled as unvalidated hypotheses", async ({ page }) => {
  await page.goto("/pricing");
  await expect(page.getByText("Hypotheses, not validated")).toBeVisible();
  await expect(page.getByRole("heading", { name: "Nothing is for sale yet." })).toBeVisible();
});

test("no link points at a private repository", async ({ page }) => {
  await page.goto("/");
  const hrefs = await page.locator("a[href*='github.com']").evaluateAll((as) => as.map((a) => (a as HTMLAnchorElement).href));
  expect(hrefs.length).toBeGreaterThan(0);
  for (const h of hrefs) expect(h).not.toMatch(/quantumencrypt|aegisq|intelligenceos/i);
});

test("mobile menu opens and lists the pages", async ({ page }) => {
  await page.setViewportSize({ width: 375, height: 812 });
  await page.goto("/");
  await page.getByRole("button", { name: /menu/i }).click();
  await expect(page.getByRole("link", { name: "Pricing" }).last()).toBeVisible();
});

test("the pilot form validates and never pretends to send without an inbox", async ({ page }) => {
  await page.goto("/company#pilot");
  await page.getByRole("button", { name: "Send application" }).click();
  // Without RESEND_API_KEY/PILOT_INBOX/PILOT_FROM the route answers 503 before validating.
  await expect(page.getByText("Online applications aren't open yet.")).toBeVisible();
  await expect(page.getByText("Your details were not sent.")).toBeVisible();
});

test("the pilot route rejects an invalid application when configured", async ({ request }) => {
  const res = await request.post("/api/pilot", { data: { name: "", email: "nope" } });
  // 503 when no inbox is configured; 422 with field errors when it is.
  expect([422, 503]).toContain(res.status());
});

test("the platform page publishes the recorded runs and their limits", async ({ page }) => {
  await page.goto("/platform#recorded-runs");
  await expect(page.getByRole("heading", { name: "Recorded runs, and how they were measured." })).toBeVisible();
  await expect(page.getByText("0.950 to 0.992")).toBeVisible();
  await expect(page.getByRole("heading", { name: "What these runs do not show" })).toBeVisible();
});

test("the home page says AegisQ is private", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByText("Trust (AegisQ) stays private until it has been independently reviewed.", { exact: false })).toBeVisible();
});

test("with reduced motion nothing waits on an animation", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");
  expect(await page.evaluate(() => document.documentElement.classList.contains("motion-ok"))).toBe(false);
  const hidden = await page.locator("[data-anim]").evaluateAll((els) => els.filter((e) => getComputedStyle(e).opacity === "0").length);
  expect(hidden).toBe(0);
  await expect(page.locator("canvas")).toHaveCount(0); // no WebGL backdrop
  // The gateway illustration is shown still, fully drawn.
  await expect(page.locator("[data-gateway][data-still]")).toHaveCount(1);
  await expect(page.locator("[data-gateway] [data-dest]").first()).toHaveCSS("opacity", "1");
});

test("the gateway illustration draws in and says it is an illustration", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator("[data-gateway][data-drawn]")).toHaveCount(1);
  await expect(page.locator("[data-gateway] [data-dest]").last()).toHaveCSS("opacity", "1", { timeout: 6000 });
  await expect(page.getByText("An illustration of the routing rule, not live traffic.")).toBeVisible();
});

test("with motion, the hero finishes playing in", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator("h1")).toHaveCSS("opacity", "1");
  await expect(page.locator("[data-anim-hero] [data-anim=rise]").first()).toHaveCSS("opacity", "1", { timeout: 5000 });
});

test("choosing a data class opens and closes the locations its policy allows", async ({ page }) => {
  await page.goto("/");
  const closed = (cell: string) => page.locator(`[data-gateway] [data-cell=${cell}]`);
  // The product's default class is confidential.
  await expect(closed("confidential")).toHaveAttribute("data-closed", "false");
  await expect(closed("external")).toHaveAttribute("data-closed", "true");
  await page.getByRole("radio", { name: "Restricted" }).focus();
  await page.keyboard.press("Space");
  await expect(closed("confidential")).toHaveAttribute("data-closed", "true");
  await expect(page.getByText("Runs on your hardware or not at all.")).toBeVisible();
  await page.keyboard.press("ArrowLeft"); // wraps round to Public
  await expect(closed("external")).toHaveAttribute("data-closed", "false");
});

test("the evidence instrument applies the engine's verdict rule", async ({ page }) => {
  await page.goto("/");
  const lab = page.locator("[data-lab]");
  await expect(lab).toHaveAttribute("data-verdict", "pass");
  await expect(lab.getByText("0.980 [0.950, 0.992]")).toBeVisible(); // the recorded run
  for (const [preset, verdict] of [["Too few samples", "inconclusive"], ["Near the bar", "inconclusive"], ["Not good enough", "fail"]]) {
    await lab.getByRole("button", { name: preset }).click();
    await expect(lab).toHaveAttribute("data-verdict", verdict);
  }
  // A perfect score on too few samples is still not a pass.
  await lab.getByRole("slider", { name: "Samples measured" }).fill("50");
  await lab.getByRole("slider", { name: "Answered correctly" }).fill("100");
  await expect(lab).toHaveAttribute("data-verdict", "inconclusive");
});

test("the pricing example adds up", async ({ page }) => {
  await page.goto("/pricing");
  await expect(page.getByText("$7,400")).toBeVisible();
  await page.getByRole("slider").fill("0");
  await expect(page.getByText("$20,000")).toBeVisible();
  await expect(page.getByText("A worked example, not a quote.", { exact: false })).toBeVisible();
});

test("no page scrolls sideways on a phone", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 740 });
  for (const route of ROUTES) {
    await page.goto(route);
    expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth), route).toBeLessThanOrEqual(0);
  }
});
