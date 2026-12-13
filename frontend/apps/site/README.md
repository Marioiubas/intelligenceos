# Intelligence OS website

The public company site. Static; reads nothing from the engines.

```bash
pnpm dev        # http://localhost:3200
pnpm test:e2e   # Playwright smoke tests
```

The pilot form needs `RESEND_API_KEY`, `PILOT_INBOX` and `PILOT_FROM` in the deployment's environment; without them it says applications aren't open yet. See [../../README.md](../../README.md).
