#!/bin/sh
# Status line helper for Claude Code, installed by CodeDesk with your permission.
#
# Claude Code runs this and passes a JSON text. This script
#   1. saves ONLY the usage limits and, inside CodeDesk and if you agreed to it,
#      model, effort and context size (nothing about your code or chats), so the
#      app can show them,
#   2. runs your own status line command, if you had one, with the same input.
#
# Remove it in the app (usage panel -> Disconnect); that also puts your own
# status line setting back. The app overwrites changes to this file.

data="${0%/*}/../claude-usage"

# The "x" keeps newlines at the end, which $(...) would remove.
input=$(cat && printf x)
input=${input%x}

save_limits() {
  # One line: session id, time spent on replies, number of windows, the limits.
  # Quotes inside JSON texts are escaped, so "rate_limits" with plain quotes can
  # only be the real key, never something from a chat or a file name.
  fields=$(printf '%s' "$input" | LC_ALL=C awk '
    { text = text $0 " " }
    END {
      if (!match(text, /"session_id" *: *"[0-9A-Za-z-]+"/)) exit
      session = substr(text, RSTART, RLENGTH - 1)
      sub(/.*"/, "", session)
      replies = 0
      if (match(text, /"total_api_duration_ms" *: *[0-9]+/)) {
        replies = substr(text, RSTART, RLENGTH)
        sub(/.*[: ]/, "", replies)
      }
      if (!match(text, /"rate_limits" *: *[{]/)) exit
      text = substr(text, RSTART + RLENGTH - 1, 4000)
      depth = 0
      for (i = 1; i <= length(text); i++) {
        c = substr(text, i, 1)
        if (c == "{") depth++
        if (c == "}" && --depth == 0) {
          limits = substr(text, 1, i)
          print session, replies, gsub(/"resets_at"/, "&", limits), limits
          exit
        }
      }
    }')
  [ -n "$fields" ] || return
  # One file per session: an old, idle session must not overwrite newer numbers.
  file="$data/limits/${fields%% *}"
  new=${fields#* }
  old=
  [ -r "$file" ] && IFS= read -r old <"$file"
  [ "$new" != "$old" ] || return
  if [ -n "$old" ] && [ "${new%% *}" = "${old%% *}" ]; then
    # No new reply. When a window resets, Claude leaves it out: not news.
    new_rest=${new#* }
    old_rest=${old#* }
    [ "${new_rest%% *}" -ge "${old_rest%% *}" ] || return
  fi
  umask 077
  printf '%s\n' "$new" >"$file.$$.tmp" && mv -f "$file.$$.tmp" "$file"
}

save_session() {
  # The app makes this folder when you agree to it, and sets the variable in its
  # own terminals.
  [ -d "$data/sessions" ] || return
  # CODEDESK_SESSION_ID since the rename; ATERMINAL_SESSION_ID in a terminal of
  # an older version.
  terminal=${CODEDESK_SESSION_ID:-$ATERMINAL_SESSION_ID}
  case $terminal in
    '' | *[!0-9a-f-]*) return ;;
  esac
  # One JSON line. Texts are copied as they are, with their JSON escapes.
  new=$(printf '%s' "$input" | LC_ALL=C awk '
    function after(key, text) {
      if (!match(text, "\"" key "\" *: *")) return ""
      return substr(text, RSTART + RLENGTH)
    }
    # The object behind a key, with at most one more level of objects in it.
    function object(key, text) {
      text = after(key, text)
      if (!match(text, /^[{]([^"{}]|"([^"\\]|\\.)*"|[{]([^"{}]|"([^"\\]|\\.)*")*[}])*[}]/)) return ""
      return substr(text, 1, RLENGTH)
    }
    function value(key, text) {
      text = after(key, text)
      if (match(text, /^"([^"\\]|\\.)*"/) || match(text, /^[0-9][0-9.]*/))
        return substr(text, 1, RLENGTH)
      return "null"
    }
    { text = text $0 " " }
    END {
      session = value("session_id", text)
      if (session !~ /^"[0-9A-Za-z-]+"$/) exit
      model = object("model", text)
      context = object("context_window", text)
      printf "{\"session\":%s,\"model\":%s,\"model_id\":%s,\"effort\":%s,", session,
        value("display_name", model), value("id", model), value("level", object("effort", text))
      printf "\"used_percent\":%s,\"used_tokens\":%s,\"window_tokens\":%s}",
        value("used_percentage", context), value("total_input_tokens", context),
        value("context_window_size", context)
    }')
  [ -n "$new" ] || return
  file="$data/sessions/$terminal"
  old=
  [ -r "$file" ] && IFS= read -r old <"$file"
  [ "$new" != "$old" ] || return
  umask 077
  printf '%s\n' "$new" >"$file.$$.tmp" && mv -f "$file.$$.tmp" "$file"
}

# In subshells, without output: nothing here may disturb the status line.
(save_limits) </dev/null >/dev/null 2>&1
(save_session) </dev/null >/dev/null 2>&1

if [ -r "$data/previous-command" ]; then
  printf '%s' "$input" 2>/dev/null | /bin/sh -c "$(cat "$data/previous-command")"
fi
