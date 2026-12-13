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

test("the hero replays the recorded decision", async ({ page }) => {
  await page.goto("/");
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
