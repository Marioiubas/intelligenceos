# Intelligence OS website

The public company site. Static; reads nothing from the engines.

```bash
pnpm dev        # http://localhost:3200
pnpm test:e2e   # Playwright smoke tests
```

Before publishing, set `SITE.contactEmail` in `src/lib/site.ts`. See [../../README.md](../../README.md).
