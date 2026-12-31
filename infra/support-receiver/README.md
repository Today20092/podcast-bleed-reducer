# Support receiver

A small Cloudflare Worker that accepts CleanSlate's opt-in automatic error reports.

- `POST /v1/reports` accepts JSON with only `error_class`, `signature`, `app_frames`, `app_version`, `commit`, `os` and `arch`.
- Bodies over 16 KiB, unknown fields and malformed values are rejected.
- Each report is stored in the `REPORTS` KV namespace under `report:<time>:<signature prefix>:<id>` for 90 days.

## Commands

```sh
pnpm install          # node_modules is hoisted in .npmrc because H: is exFAT
pnpm test             # local Worker tests
pnpm deploy           # deploys the Worker and provisions the KV namespace
```

List stored reports:

```sh
cf kv keys list --namespace support-receiver-REPORTS
```

Read one:

```sh
cf kv keys get <key> --namespace support-receiver-REPORTS
```

The app receives the endpoint through `package-manifest.json` (`error_report_endpoint`) or `CLEANSLATE_ERROR_REPORT_ENDPOINT`.
