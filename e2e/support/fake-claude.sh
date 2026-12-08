#!/bin/sh
# A fake Claude Code for the end-to-end tests: installed as `claude` in the
# sandbox, it reports its state like the real one (OSC 7501) and goes one step
# further each time a line is typed: idle → working → needs you → done.

if [ "$1" = "--version" ]; then
  echo "9.9.9 (Claude Code)"
  exit 0
fi

report() {
  printf '\033]7501;state=%s:app=claude-code%s\033\\' "$1" "$2"
}

report idle
echo "fake claude: type a task"
read -r _task
report working
echo "fake claude: working"
report blocked ":kind=permission"
echo "fake claude: may I? (type anything)"
read -r _answer
report done
echo "fake claude: done (type anything to quit)"
read -r _quit
