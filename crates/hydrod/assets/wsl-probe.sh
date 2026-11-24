# Prints the distro's processes that belong to a Hydro console, one per line:
# `pid US ppid US console US name US mark US arg0 US arg1 …`, US being the unit separator (`\037`). A process belongs
# to the console whose HYDRO_CONSOLE_ID it inherited; /proc/<pid>/environ is filtered, never printed (it holds the
# secret). `mark` is `1` when that environment says the process is an agent's subagent
# (`GENTLE_PI_AGENTS_CHILD=1`, set by gentle-agents) and `0` otherwise: only the flag is printed, never a value, and
# it is what makes a subagent whose own arguments say nothing (`pi-rpc`, its title overwriting argv) countable.
for dir in /proc/[0-9]*; do
	[ -r "$dir/cmdline" ] || continue
	env=$(tr '\0' '\n' <"$dir/environ" 2>/dev/null)
	console=$(printf '%s\n' "$env" | sed -n 's/^HYDRO_CONSOLE_ID=\([0-9a-fA-F-]\{1,64\}\)$/\1/p' | head -n 1)
	[ -n "$console" ] || continue
	mark=0
	if printf '%s\n' "$env" | sed -n 's/^GENTLE_PI_AGENTS_CHILD=1$/1/p' | head -n 1 | grep -q 1; then
		mark=1
	fi
	stat=$(cat "$dir/stat" 2>/dev/null) || continue
	# The fields after the parenthesized command name: the state, then the parent id.
	rest=${stat##*) }
	rest=${rest#* }
	ppid=${rest%% *}
	name=$(cat "$dir/comm" 2>/dev/null)
	cmd=$(tr '\0' '\037' <"$dir/cmdline" 2>/dev/null)
	printf '%s\037%s\037%s\037%s\037%s\037%s\n' "${dir#/proc/}" "$ppid" "$console" "$name" "$mark" "$cmd"
done
