import { env } from "cloudflare:workers";

const MAX_BODY_BYTES = 16 * 1024;
const RETENTION_SECONDS = 90 * 24 * 60 * 60;
const SIGNATURE = /^[a-f0-9]{64}$/;
// These limits match payload_from_crash in src/support/error_reports.rs. A smaller one refuses real crashes.
const FIELDS = new Set([
	"error_class",
	"signature",
	"app_frames",
	"app_version",
	"commit",
	"os",
	"arch",
]);

type Report = {
	error_class: string;
	signature: string;
	app_frames: Array<string>;
	app_version: string;
	commit: string | null;
	os: string;
	arch: string;
};

function text(value: unknown, max: number): string | null {
	if (typeof value !== "string") {return null;}
	const trimmed = value.trim();
	if (trimmed.length === 0 || trimmed.length > max) {return null;}
	// Keep stored reports to printable text.
	if (/[\u0000-\u001f\u007f]/.test(trimmed)) {return null;}
	return trimmed;
}

function parseReport(body: unknown): Report | string {
	if (typeof body !== "object" || body === null || Array.isArray(body)) {
		return "body must be a JSON object";
	}
	const record = body as Record<string, unknown>;
	for (const key of Object.keys(record)) {
		if (!FIELDS.has(key)) {return `unexpected field: ${key}`;}
	}
	const error_class = text(record.error_class, 64);
	if (error_class === null) {return "error_class is required";}
	const signature = text(record.signature, 64);
	if (signature === null || !SIGNATURE.test(signature)) {
		return "signature must be 64 lowercase hex characters";
	}
	const app_version = text(record.app_version, 40);
	if (app_version === null) {return "app_version is required";}
	const os = text(record.os, 40);
	if (os === null) {return "os is required";}
	const arch = text(record.arch, 40);
	if (arch === null) {return "arch is required";}
	const commit =
		record.commit === undefined || record.commit === null ? null : text(record.commit, 80);
	if (record.commit !== undefined && record.commit !== null && commit === null) {
		return "commit must be a short string or null";
	}
	if (!Array.isArray(record.app_frames) || record.app_frames.length > 20) {
		return "app_frames must be an array of at most 20 frames";
	}
	const app_frames: Array<string> = [];
	for (const frame of record.app_frames) {
		const line = text(frame, 512);
		if (line === null) {return "app_frames entries must be short strings";}
		app_frames.push(line);
	}
	return {
		error_class,
		signature,
		app_frames,
		app_version,
		commit,
		os,
		arch,
	};
}

function json(body: unknown, status: number): Response {
	return new Response(JSON.stringify(body), {
		status,
		headers: { "content-type": "application/json" },
	});
}

export default {
	async fetch(request: Request): Promise<Response> {
		const url = new URL(request.url);
		if (url.pathname !== "/v1/reports") {
			return json({ error: "not found" }, 404);
		}
		if (request.method !== "POST") {
			return new Response(JSON.stringify({ error: "method not allowed" }), {
				status: 405,
				headers: { allow: "POST", "content-type": "application/json" },
			});
		}
		const declared = Number(request.headers.get("content-length") ?? "0");
		if (declared > MAX_BODY_BYTES) {
			return json({ error: "body too large" }, 413);
		}
		const raw = await request.text();
		if (new TextEncoder().encode(raw).length > MAX_BODY_BYTES) {
			return json({ error: "body too large" }, 413);
		}
		let body: unknown;
		try {
			body = JSON.parse(raw);
		} catch {
			return json({ error: "body must be JSON" }, 400);
		}
		const report = parseReport(body);
		if (typeof report === "string") {
			return json({ error: report }, 400);
		}
		const now = new Date().toISOString();
		const suffix = crypto.randomUUID().slice(0, 8);
		const key = `report:${now}:${report.signature.slice(0, 16)}:${suffix}`;
		await env.REPORTS.put(key, JSON.stringify({ received_at: now, ...report }), {
			expirationTtl: RETENTION_SECONDS,
		});
		return json({ ok: true }, 202);
	},
} satisfies ExportedHandler<Env>;
