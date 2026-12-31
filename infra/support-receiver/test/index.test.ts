import { exports } from "cloudflare:workers";
import { expect, it } from "vite-plus/test";

const valid = {
	error_class: "panic",
	signature: "a".repeat(64),
	app_frames: ["0: rust_app::support::crash_record"],
	app_version: "2.0.0",
	commit: "abc123",
	os: "windows",
	arch: "x86_64",
};

async function post(body: unknown): Promise<Response> {
	return exports.default.fetch("https://example.com/v1/reports", {
		method: "POST",
		headers: { "content-type": "application/json" },
		body: JSON.stringify(body),
	});
}

it("stores a valid report", async () => {
	const response = await post(valid);
	expect(response.status).toBe(202);
	expect(await response.json()).toEqual({ ok: true });
});

it("rejects unknown fields and bad signatures", async () => {
	const extra = await post({ ...valid, message: "private text" });
	expect(extra.status).toBe(400);
	const badSig = await post({ ...valid, signature: "xyz" });
	expect(badSig.status).toBe(400);
	const missing = await post({ ...valid, app_version: undefined });
	expect(missing.status).toBe(400);
	const tooMany = await post({
		...valid,
		app_frames: Array.from({ length: 21 }, (_, i) => `${i}`),
	});
	expect(tooMany.status).toBe(400);
});

it("rejects other methods and large bodies", async () => {
	const get = await exports.default.fetch("https://example.com/v1/reports");
	expect(get.status).toBe(405);
	// The longest report the app sends: 20 frames of 512 characters.
	const large = await post({
		...valid,
		error_class: "x".repeat(64),
		app_frames: Array.from({ length: 20 }, () => "x".repeat(512)),
	});
	expect(large.status).toBe(202);
	const tooLarge = await exports.default.fetch("https://example.com/v1/reports", {
		method: "POST",
		body: "x".repeat(17 * 1024),
	});
	expect(tooLarge.status).toBe(413);
});
