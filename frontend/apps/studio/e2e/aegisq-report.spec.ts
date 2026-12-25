/**
 * The Security page in live mode reads an AegisQ report file. The bridge
 * answer is replaced with real AegisQ output from tests/fixtures/drift.
 */
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, test, type Page } from "@playwright/test";

const fixture = (name: string) => JSON.parse(readFileSync(join(__dirname, "../../../../tests/fixtures/drift/aegisq", name), "utf8"));

async function openWith(page: Page, report: unknown) {
  await page.addInitScript(() => localStorage.setItem("intelos-studio:data-source", "live"));
  await page.route("**/api/live/report/aegisq", (r) => r.fulfill({ json: { ok: true, data: report } }));
  await page.goto("/security");
}

test("a real AegisQ report is shown", async ({ page }) => {
  await openWith(page, fixture("report.v1.json"));
  await expect(page.getByText("of 2 findings need action")).toBeVisible();
  await expect(page.getByText("This scan is incomplete")).toHaveCount(0);
});

test("a report with an unknown schema_version is refused", async ({ page }) => {
  await openWith(page, fixture("report.unknown.json"));
  await expect(page.getByText("Not an AegisQ report this Studio can read").first()).toBeVisible({ timeout: 30_000 });
  await expect(page.getByText("findings need action")).toHaveCount(0);
});

test("an incomplete scan says so", async ({ page }) => {
  const report = fixture("report.v1.json");
  report.coverage.complete = false;
  await openWith(page, report);
  await expect(page.getByText("This scan is incomplete").first()).toBeVisible();
});
