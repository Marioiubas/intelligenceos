/**
 * Live mode through the control API. The Studio under test (port 3111) has
 * INTELOS_API_URL pointing at e2e/fixtures/control-api-stub.mjs, a stand-in
 * for `intelos api` with a fixed synthetic workspace.
 */
import { expect, test, type Page } from "@playwright/test";
import { STUB_TOKEN, STUB_URL } from "./fixtures/stub-config";

test.describe.configure({ mode: "serial" });

async function live(page: Page) {
  await page.addInitScript(() => localStorage.setItem("intelos-studio:data-source", "live"));
}

type SeenRequest = { method: string; path: string; actor: string | null; authorized: boolean };
async function stubRequests(): Promise<SeenRequest[]> {
  return (await fetch(`${STUB_URL}/__requests`)).json();
}
async function stubRecords(): Promise<{ seq: number; kind: string }[]> {
  return (await fetch(`${STUB_URL}/api/v1/records?limit=1000`, { headers: { authorization: `Bearer ${STUB_TOKEN}` } })).json();
}

test.beforeEach(async () => {
  await fetch(`${STUB_URL}/__reset`, { method: "POST" });
});

test("settings names the control API host and that writes are enabled, never the token", async ({ page }) => {
  await live(page);
  await page.goto("/settings");
  await expect(page.getByTestId("live-backend")).toContainText("Control API at 127.0.0.1:3199");
  await expect(page.getByTestId("writes-status")).toContainText("Enabled");
  await page.waitForLoadState("networkidle");
  expect(await page.content()).not.toContain(STUB_TOKEN);
  const backend = await page.request.get("/api/live/backend");
  expect(await backend.text()).not.toContain(STUB_TOKEN);
});

test("reads go through the control API with the bearer token and the studio actor", async ({ page }) => {
  await live(page);
  await page.goto("/models");
  await expect(page.getByRole("link", { name: "llama-3.1-8b", exact: true }).first()).toBeVisible();
  const seen = await stubRequests();
  const reads = seen.filter((r) => r.method === "GET" && r.path.startsWith("/api/v1/"));
  expect(reads.map((r) => r.path)).toEqual(expect.arrayContaining(["/api/v1/models", "/api/v1/deployments", "/api/v1/health"]));
  expect(reads.every((r) => r.authorized && r.actor === "studio")).toBe(true);
});

test("a refused deployment is shown verbatim as a refusal and records nothing", async ({ page }) => {
  await live(page);
  await page.goto("/models");
  await expect(page.getByRole("heading", { name: "Change a deployment" })).toBeVisible();
  const before = (await stubRecords()).length;

  await page.getByLabel("Alias").fill("orders");
  await page.getByLabel("Model").selectOption("qwen-0.5b");
  await page.getByLabel(/^Task/).selectOption("ticket-routing");
  await page.getByRole("button", { name: "Deploy…" }).click();

  const dialog = page.getByRole("dialog");
  await expect(dialog.getByRole("heading", { name: "Deploy orders → qwen-0.5b?" })).toBeVisible();
  await dialog.getByRole("button", { name: "Deploy orders" }).click();

  await expect(page.getByText("Refused by policy/evidence")).toBeVisible();
  await expect(page.getByTestId("refusal-message")).toHaveText("not deploying qwen-0.5b for ticket-routing: evaluation #2 is fail (score 0.145 below the task's minimum 0.85)");
  expect((await stubRecords()).length).toBe(before);
  const posts = (await stubRequests()).filter((r) => r.method === "POST");
  expect(posts).toEqual([{ method: "POST", path: "/api/v1/deployments", actor: "studio", authorized: true }]);
});

test("cancelling the confirmation sends nothing", async ({ page }) => {
  await live(page);
  await page.goto("/models");
  await page.getByLabel("Model").selectOption("llama-3.1-8b");
  await page.getByRole("button", { name: "Deploy…" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Cancel" }).click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  expect((await stubRequests()).filter((r) => r.method === "POST")).toEqual([]);
});

test("a successful deploy shows the ledger seq, refreshes deployments, and rollback works", async ({ page }) => {
  await live(page);
  await page.goto("/models");
  await page.getByLabel("Alias").fill("orders");
  await page.getByLabel("Model").selectOption("llama-3.1-8b");
  await expect(page.getByLabel(/^Task/)).toHaveValue("order-extraction");
  await page.getByRole("button", { name: "Deploy…" }).click();
  const dialog = page.getByRole("dialog");
  await expect(dialog).toContainText("orders");
  await expect(dialog).toContainText("llama-3.1-8b");
  await dialog.getByRole("button", { name: "Deploy orders" }).click();

  await expect(page.getByText("Recorded.")).toBeVisible();
  await expect(page.getByText("deploy orders → llama-3.1-8b for order-extraction").first()).toBeVisible();
  await expect(page.getByRole("button", { name: "Open evidence record 6" }).first()).toBeVisible();
  await expect(page.getByRole("link", { name: "Open the ledger" })).toHaveAttribute("href", "/ledger?kind=deployment");
  // The deployments panel re-read the API: orders now serves llama-3.1-8b.
  await expect(page.locator("li", { hasText: "orders" }).filter({ has: page.getByRole("link", { name: "llama-3.1-8b" }) }).first()).toBeVisible();
  const kinds = (await stubRecords()).map((r) => r.kind);
  expect(kinds.filter((k) => k === "deployment")).toHaveLength(2);

  await page.getByRole("button", { name: "Roll back orders" }).click();
  const confirm = page.getByRole("dialog");
  await expect(confirm.getByRole("heading", { name: "Roll back orders?" })).toBeVisible();
  await expect(confirm).toContainText("currently serves llama-3.1-8b");
  await confirm.getByRole("button", { name: "Roll back orders" }).click();
  await expect(page.getByText("rollback orders: llama-3.1-8b → qwen-0.5b").first()).toBeVisible();
  await expect(page.getByRole("button", { name: "Open evidence record 7" }).first()).toBeVisible();
});

test("a rollback with nothing earlier is refused verbatim", async ({ page }) => {
  await live(page);
  await page.goto("/models");
  await page.getByRole("button", { name: "Roll back orders" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Roll back orders" }).click();
  await expect(page.getByText("Refused by policy/evidence")).toBeVisible();
  await expect(page.getByTestId("refusal-message")).toHaveText("not rolling back orders: no earlier model to roll back to");
});

test("when the server disables writes, the page generates the command and says why", async ({ page }) => {
  await fetch(`${STUB_URL}/__config`, { method: "POST", body: JSON.stringify({ writes_enabled: false }) });
  await live(page);
  await page.goto("/models");
  await expect(page.getByRole("heading", { name: "Deploy from the command line" })).toBeVisible();
  await expect(page.getByTestId("writes-reason")).toContainText("reports writes disabled");
  await expect(page.getByRole("button", { name: "Deploy…" })).toHaveCount(0);
  await page.getByLabel("Model").selectOption("llama-3.1-8b");
  await expect(page.getByText("intelos deploy orders --model llama-3.1-8b --task order-extraction")).toBeVisible();
  await page.goto("/settings");
  await expect(page.getByTestId("writes-status")).toContainText("Disabled");
});

test("deployment writes are refused without the same-origin checks", async ({ page, baseURL }) => {
  const body = { alias: "orders", model: "llama-3.1-8b", task: "order-extraction" };
  const crossSite = await page.request.post("/api/live/control/deployments", { data: body, headers: { origin: "http://evil.example", "x-studio-write": "1" } });
  expect(crossSite.status()).toBe(403);
  const noHeader = await page.request.post("/api/live/control/deployments", { data: body, headers: { origin: baseURL! } });
  expect(noHeader.status()).toBe(403);
  const noOrigin = await page.request.post("/api/live/control/deployments", { data: body, headers: { "x-studio-write": "1" } });
  expect(noOrigin.status()).toBe(403);
  const crossRollback = await page.request.post("/api/live/control/deployments/orders/rollback", { data: {}, headers: { origin: "http://evil.example", "x-studio-write": "1" } });
  expect(crossRollback.status()).toBe(403);
  expect((await stubRequests()).filter((r) => r.method === "POST")).toEqual([]);
});

test("economics draws the per-day chart from usage.by_day", async ({ page }) => {
  await live(page);
  await page.goto("/economics");
  const panel = page.locator("section", { has: page.getByRole("heading", { name: "Requests per day, by location" }) });
  await expect(panel.getByLabel(/Requests per day over 3 days/)).toBeVisible();
  await expect(panel.getByText("Live", { exact: true })).toBeVisible();
  await expect(panel.getByText("No daily breakdown from this backend")).toHaveCount(0);
});

test("overview: a failing simulation is shown in its own group and the headline is operational", async ({ page }) => {
  await fetch(`${STUB_URL}/__simulation`, { method: "POST" });
  await live(page);
  await page.goto("/");
  await expect(page.getByRole("heading", { name: "Operational posture" })).toBeVisible();
  await expect(page.getByText("across 4 subjects with operational evidence")).toBeVisible();
  const sim = page.getByTestId("simulation-posture");
  await expect(sim).toContainText("Chronos simulations");
  await expect(sim).toContainText("Fail");
  await expect(sim).toContainText("never part of the operational one");
  await expect(page.getByText("Simulated, not observed.").first()).toBeVisible();
});

test("overview: a malformed passing simulation counts as inconclusive, not as a pass", async ({ page }) => {
  await fetch(`${STUB_URL}/__malformed_simulation`, { method: "POST" });
  await live(page);
  await page.goto("/");
  await expect(page.getByRole("heading", { name: "Operational posture" })).toBeVisible();
  // Recorded and effective status are "pass"; counted_status is "inconclusive".
  await expect(page.getByText("2 subjects failing, 1 inconclusive, 2 passing, across 5 subjects with operational evidence.")).toBeVisible();
  await expect(page.getByLabel(/^2 of 5 subjects passing/)).toBeVisible();
  await expect(page.getByText(/Contract: claims chronos\.simulation-evidence\/1 but detail\.replay is missing/)).toBeVisible();
  await expect(page.getByTestId("simulation-posture")).toHaveCount(0);
});

test("overview reads a posture from an intelos without evidence groups", async ({ page }) => {
  await fetch(`${STUB_URL}/__legacy_posture`, { method: "POST" });
  await live(page);
  const errors: string[] = [];
  page.on("pageerror", (e) => errors.push(e.message));
  await page.goto("/");
  await expect(page.getByRole("heading", { name: "Workspace posture" })).toBeVisible();
  await expect(page.getByTestId("simulation-posture")).toHaveCount(0);
  await page.waitForLoadState("networkidle");
  await expect(page.getByText("The engine returned an error")).toHaveCount(0);
  expect(errors, errors.join("\n")).toEqual([]);
});

test("agents shows contract evidence read from the control API", async ({ page }) => {
  await live(page);
  await page.goto("/agents");
  const list = page.locator("#contract-evidence");
  await expect(list.getByText("support-bot")).toBeVisible();
  await expect(list.getByText("Live", { exact: true })).toBeVisible();
  const detail = page.locator("#contract-detail");
  await expect(detail.getByText("1 contract broken: more violating runs than allowed.")).toBeVisible();
  await expect(detail.getByTestId("contract-no-refunds")).toContainText("Broken");
  await expect(detail.getByTestId("contract-no-refunds")).toContainText("never calls billing.refund");
  await expect(detail.getByTestId("contract-no-refunds")).toContainText("r-9");
  await expect(detail.getByTestId("contract-reply-json")).toContainText("Held");
  // The agent definitions stay design-only in live mode.
  await expect(page.getByText(/Agent Studio is design-only/).first()).toBeVisible();
  const reads = (await stubRequests()).filter((r) => r.method === "GET" && r.path === "/api/v1/records");
  expect(reads.length).toBeGreaterThan(0);
});

for (const route of ["/", "/ledger", "/models", "/models/qwen-0.5b", "/policy", "/economics", "/settings", "/agents"]) {
  test(`live ${route} renders from the control API without errors`, async ({ page }) => {
    await live(page);
    const errors: string[] = [];
    page.on("pageerror", (e) => errors.push(e.message));
    page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
    await page.goto(route);
    await expect(page.locator("main h1").first()).toBeVisible();
    await page.waitForLoadState("networkidle");
    await expect(page.getByText("The engine returned an error")).toHaveCount(0);
    expect(errors, errors.join("\n")).toEqual([]);
  });
}
