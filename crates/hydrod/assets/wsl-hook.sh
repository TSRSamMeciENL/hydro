#!/bin/sh
# @hydro-hooks: reports this agent's hook event to the Hydro console it runs in (a Linux console inside WSL).
# Installed by hydrod (`hydrod hooks install`), which rewrites or removes this file; local edits are lost.
# Outside a Hydro console (no HYDRO_URL, HYDRO_CONSOLE_ID or HYDRO_HOOK_SECRET) it does nothing, and it never fails
# and never waits longer than hydrod's own hook command (~3 s), so it cannot hold up or break the agent that runs it.
#
# The console's secret goes to curl in a temporary config file (mode 600, removed afterwards) and never in the
# arguments of a process, which any local user could read. curl reads the event from stdin: the agent's own, or the
# event the agent passed as an argument (Codex `notify` does, with nothing on stdin).

LC_ALL=C
export LC_ALL

agent=$1
case $agent in
claude | codex | pi) ;;
*) exit 0 ;;
esac
url=$HYDRO_URL
console=$HYDRO_CONSOLE_ID
secret=$HYDRO_HOOK_SECRET
distro=$WSL_DISTRO_NAME
[ -n "$url" ] || exit 0
[ -n "$console" ] || exit 0
[ -n "$secret" ] || exit 0

# Only values that need no quoting, and cannot add a line to the config file, go in it.
safe() {
	case $1 in
	'' | *[!A-Za-z0-9.:/_,+=\[\]@%-]*) return 1 ;;
	esac
	return 0
}
safe "$url" || exit 0
safe "$console" || exit 0
safe "$secret" || exit 0
safe "$agent" || exit 0
# The distro's name is a hint for where to look for the agent's processes: sent only when it is plain.
[ -z "$distro" ] || safe "$distro" || distro=

# This process's Linux ancestors, nearest first, as `pid:name` pairs: hydrod judges the hook by them, since a Linux
# pid means nothing in Windows' process table.
ancestors() {
	pid=$PPID
	list=
	n=0
	while [ -n "$pid" ] && [ "$pid" != 0 ] && [ "$n" -lt 16 ]; do
		stat=$(cat "/proc/$pid/stat" 2>/dev/null) || break
		# The fields after the parenthesized command name: the state, then the parent id.
		rest=${stat##*) }
		rest=${rest#* }
		name=$(tr -cd 'A-Za-z0-9._+-' <"/proc/$pid/comm" 2>/dev/null)
		list=$list${list:+,}$pid:$name
		pid=${rest%% *}
		n=$((n + 1))
	done
	printf '%s' "$list"
}
pids=$(ancestors)

umask 077
cfg=$(mktemp "${TMPDIR:-/tmp}/hydro-hook.XXXXXXXX" 2>/dev/null) || exit 0
trap 'rm -f "$cfg"' EXIT HUP INT TERM
{
	printf 'silent\n'
	printf 'max-time = 3\n'
	printf 'connect-timeout = 1\n'
	printf 'output = "/dev/null"\n'
	printf 'header = "content-type: application/json"\n'
	printf 'header = "authorization: Bearer %s"\n' "$secret"
	printf 'header = "x-hydro-console: %s"\n' "$console"
	if [ -n "$distro" ]; then
		printf 'header = "x-hydro-distro: %s"\n' "$distro"
	fi
	if [ -n "$pids" ]; then
		printf 'header = "x-hydro-linux: %s"\n' "$pids"
	fi
	printf 'data-binary = "@-"\n'
	printf 'url = "%s/api/hooks/%s"\n' "${url%/}" "$agent"
} >"$cfg" 2>/dev/null || exit 0

if [ -n "$2" ]; then
	printf '%s' "$2" | curl --config "$cfg" >/dev/null 2>&1
else
	curl --config "$cfg" >/dev/null 2>&1
fi
exit 0
