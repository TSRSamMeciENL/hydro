// @hydro-hooks: reports this Pi (gentle-shell) agent's state to the Hydro console it runs in.
// Installed by hydrod (`hydrod hooks install`), which rewrites or removes this file; local edits are lost.
// Outside a Hydro console (no HYDRO_URL, HYDRO_CONSOLE_ID, HYDRO_HOOK_SECRET), in subagents and outside the TUI it
// does nothing, and it never throws or waits.

import { existsSync, readFileSync } from "node:fs";

const STRING_MAX = 1024;
/** Tool arguments hydrod summarizes an activity from. */
const INPUT_KEYS = ["command", "cmd", "file_path", "path", "pattern", "url", "query", "description", "prompt"];
/**
 * The event on which gentle-pi's own extension offers its background jobs registry, and the schema it answers with. The
 * owner reads `context` (its session) and calls `respond` with a service that has `read` and `observe`; only the count
 * of running jobs is ever reported from it, never a job's command, label, path, id or output.
 */
const JOBS_EVENT = "gentle:desktop:jobs-service";
const JOBS_SCHEMA = "gentle-pi.desktop-jobs-service/v1";

/** The /proc files a distro's process table is read through, replaceable for tests. */
export const procFs = { exists: (path) => existsSync(path), read: (path) => readFileSync(path, "utf8") };

function readOr(fs, path) {
	try {
		return fs.read(path);
	} catch {
		return "";
	}
}

/**
 * This process and its Linux ancestors, nearest first, as `pid:name` pairs, or "" where there is no /proc (Windows).
 * In a distro this is what hydrod judges the report by: a Linux pid means nothing in Windows' process table.
 */
export function linuxAncestors(start = process.pid, fs = procFs) {
	if (!fs.exists("/proc/self/comm")) return "";
	const out = [];
	const seen = new Set();
	let pid = start;
	for (let i = 0; i < 16 && pid > 0 && !seen.has(pid); i++) {
		seen.add(pid);
		const name = readOr(fs, `/proc/${pid}/comm`).replace(/[^A-Za-z0-9._+-]/g, "").slice(0, 32);
		out.push(`${pid}:${name}`);
		const stat = readOr(fs, `/proc/${pid}/stat`);
		const at = stat.lastIndexOf(") ");
		// The fields after the parenthesized name: the state, then the parent id.
		pid = at < 0 ? 0 : Number.parseInt(stat.slice(at + 2).split(" ")[1], 10) || 0;
	}
	return out.join(",");
}

/**
 * Where and how to report, or null when this is not the main TUI agent of a Hydro console. hydrod checks that the
 * report comes from the console's main agent: by its pid (`x-hydro-pids`) here, and in a distro by the Linux
 * process and ancestors in `x-hydro-linux`, plus the distro's own name (`x-hydro-distro`) so it knows where to look
 * for that process. `WSL_DISTRO_NAME` is set by WSL itself inside the distro.
 */
export function target(env, mode, pid = process.pid, linux = linuxAncestors()) {
	const value = (name) => (typeof env[name] === "string" ? env[name].trim() : "");
	const url = value("HYDRO_URL");
	const consoleId = value("HYDRO_CONSOLE_ID");
	const secret = value("HYDRO_HOOK_SECRET");
	if (!url || !consoleId || !secret) return null;
	if (env.GENTLE_PI_AGENTS_CHILD === "1" || mode !== "tui") return null;
	const headers = { "content-type": "application/json", authorization: `Bearer ${secret}`, "x-hydro-console": consoleId, "x-hydro-pids": String(pid) };
	if (linux) headers["x-hydro-linux"] = linux;
	// Plain only: hydrod puts it on a `wsl.exe` command line.
	const distro = value("WSL_DISTRO_NAME");
	if (linux && /^[A-Za-z0-9._-]{1,64}$/.test(distro) && !distro.startsWith("-")) headers["x-hydro-distro"] = distro;
	return { url: `${url.replace(/\/+$/, "")}/api/hooks/pi`, headers };
}

function cut(s) {
	return typeof s === "string" ? s.slice(0, STRING_MAX) : undefined;
}

/** The tool arguments hydrod shows, cut short: a file being written must not make the report too large. */
export function summarize(args) {
	if (!args || typeof args !== "object") return undefined;
	const out = {};
	for (const key of INPUT_KEYS) {
		const v = args[key];
		if (typeof v === "string") out[key] = cut(v);
		else if (Array.isArray(v)) out[key] = cut(v.filter((p) => typeof p === "string").join(" "));
	}
	return out;
}

/** The text of the last assistant message among `messages`. */
export function lastAssistantText(messages) {
	if (!Array.isArray(messages)) return undefined;
	for (let i = messages.length - 1; i >= 0; i--) {
		const m = messages[i];
		if (m?.role !== "assistant") continue;
		const content = typeof m.content === "string" ? m.content
			: Array.isArray(m.content) ? m.content.filter((c) => c?.type === "text" && typeof c.text === "string").map((c) => c.text).join("\n")
			: "";
		if (content.trim()) return cut(content);
	}
	return undefined;
}

function post(where, body) {
	fetch(where.url, { method: "POST", headers: where.headers, body: JSON.stringify(body), signal: AbortSignal.timeout(2000) }).catch(() => {});
}

/** The extension, with its environment and sender replaceable for tests. */
export function createHydroHooks({ env = process.env, send = post } = {}) {
	return (pi) => {
		// Not a Hydro console: nothing to register.
		if (!target(env, "tui")) return;
		let prompt;
		let last;
		// Tools running now, by call id: Pi names no title for a `custom` prompt, so they tell who opened it.
		const running = new Map();
		// The jobs registry service this session found, once; and how many of its jobs were last reported running.
		let jobs;
		let jobsRunning = 0;
		const report = (ctx, body) => {
			try {
				const where = target(env, ctx?.mode);
				if (where) send(where, { ...body, mode: ctx.mode });
			} catch {
				// Reporting must never break the agent.
			}
		};
		// Only the number of running jobs goes out, and only when it changed.
		const publishJobs = (ctx) => {
			try {
				const list = jobs?.read()?.jobs;
				const count = Array.isArray(list) ? list.filter((job) => job?.status === "running").length : 0;
				if (count === jobsRunning) return;
				jobsRunning = count;
				report(ctx, { event: "jobs", running: count });
			} catch {
				// Reading the registry must never break the agent.
			}
		};
		// The owner (gentle-pi's extension) may load after this hook, so it is asked at every session start and again at
		// every settle until it answers. A Pi without it answers nothing, and every other report stays as it was.
		const findJobs = (ctx) => {
			if (jobs || typeof pi?.events?.emit !== "function") return;
			try {
				pi.events.emit(JOBS_EVENT, {
					context: ctx,
					respond: (service) => {
						if (jobs || service?.schema !== JOBS_SCHEMA) return;
						if (typeof service.read !== "function" || typeof service.observe !== "function") return;
						try {
							service.observe(() => publishJobs(ctx));
							jobs = service;
							// A job started before this hook found the registry is already running: read it once.
							publishJobs(ctx);
						} catch {
							// A service that cannot be observed is no service: another discovery may still find one.
						}
					},
				});
			} catch {
				// No owner yet: nothing to observe, and nothing to report.
			}
		};
		// Reported on load, before anyone prompts: hydrod shows the agent idle and its hooks reporting.
		pi.on("session_start", (_event, ctx) => {
			running.clear();
			report(ctx, { event: "session_start" });
			findJobs(ctx);
		});
		pi.on("before_agent_start", (event) => {
			prompt = cut(event?.prompt);
		});
		pi.on("agent_start", (_event, ctx) => {
			report(ctx, { event: "agent_start", prompt });
			prompt = undefined;
			last = undefined;
			running.clear();
		});
		pi.on("tool_execution_start", (event, ctx) => {
			if (event?.toolCallId) running.set(event.toolCallId, cut(event?.toolName));
			report(ctx, { event: "tool_execution_start", toolName: cut(event?.toolName), args: summarize(event?.args) });
		});
		pi.on("tool_execution_end", (event) => {
			running.delete(event?.toolCallId);
		});
		pi.on("ui_prompt_start", (event, ctx) => {
			// `kind` tells a question (`select`, `confirm`, `input`, `editor`) from a `custom` prompt, which is either
			// a tool asking the user (`ask_user_question`) or a passive overlay nobody has to answer (gentle-shell's
			// Panel): hydrod tells them apart by the tools running when it opens.
			const tools = [...running.values()].filter(Boolean).slice(0, 16);
			const body = { event: "ui_prompt_start", message: cut(event?.title), kind: cut(event?.kind) };
			report(ctx, tools.length ? { ...body, tools } : body);
		});
		pi.on("ui_prompt_end", (_event, ctx) => {
			report(ctx, { event: "ui_prompt_end" });
		});
		pi.on("agent_end", (event) => {
			last = lastAssistantText(event?.messages) ?? last;
		});
		pi.on("agent_settled", (_event, ctx) => {
			running.clear();
			report(ctx, { event: "agent_settled", last_message: last });
			// The jobs service is not forgotten: a job of this turn may still run after it settles.
			findJobs(ctx);
		});
	};
}

export default function hydroHooks(pi) {
	try {
		createHydroHooks()(pi);
	} catch {
		// Never break the agent's startup.
	}
}
