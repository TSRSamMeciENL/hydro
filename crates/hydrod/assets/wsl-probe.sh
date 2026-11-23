# Prints the distro's processes that belong to a Hydro console, one per line:
# `pid US ppid US console US name US arg0 US arg1 …`, US being the unit separator (`\037`). A process belongs to the
# console whose HYDRO_CONSOLE_ID it inherited; /proc/<pid>/environ is filtered, never printed (it holds the secret).
for dir in /proc/[0-9]*; do
	[ -r "$dir/cmdline" ] || continue
	console=$(tr '\0' '\n' <"$dir/environ" 2>/dev/null | sed -n 's/^HYDRO_CONSOLE_ID=\([0-9a-fA-F-]\{1,64\}\)$/\1/p' | head -n 1)
	[ -n "$console" ] || continue
	stat=$(cat "$dir/stat" 2>/dev/null) || continue
	# The fields after the parenthesized command name: the state, then the parent id.
	rest=${stat##*) }
	rest=${rest#* }
	ppid=${rest%% *}
	name=$(cat "$dir/comm" 2>/dev/null)
	cmd=$(tr '\0' '\037' <"$dir/cmdline" 2>/dev/null)
	printf '%s\037%s\037%s\037%s\037%s\n' "${dir#/proc/}" "$ppid" "$console" "$name" "$cmd"
done
