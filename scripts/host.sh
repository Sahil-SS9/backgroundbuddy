#!/usr/bin/env bash
# Runs a throwaway standard Hermes with the BackgroundBuddy plugin for end-to-end tests.
# Never touches the live gateway: own home, own key, own ports, local model only.
# Usage: scripts/host.sh <run folder>      (env: BB_PORT, BB_BRIDGE_PORT, BB_APPROVALS,
#        BB_STT_PROVIDER = rig | gemini | openai, BB_MODEL and BB_MODEL_URL for another model,
#        BB_THINK = 0 for quick answers,
#        BB_TOOLS = real: web search and the read-only mail of the main Hermes instead of the
#        pretend notes, see real_tools.py)
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
run=$1; port=${BB_PORT:-8670}; bridge_port=${BB_BRIDGE_PORT:-8770}
vanilla=$HOME/repos/hermes-agent-vanilla
# The Python and packages of a Hermes that runs here. One in a container has paths that do not
# exist outside of it, so that one is passed over.
python="" site=""
for gw in $(pgrep -u "$(id -u)" -f "gateway run"); do
  p=$(tr '\0' '\n' < "/proc/$gw/cmdline" 2>/dev/null | head -1) || continue
  s=$(grep -oE '/[^ ]*site-packages' "/proc/$gw/maps" 2>/dev/null | sort | uniq -c | sort -rn | awk 'NR==1{print $2}') || continue
  if [ -x "$p" ] && [ -n "$s" ] && [ -d "$s" ]; then python=$p site=$s; break; fi
done
[ -n "$python" ] || { echo "no running Hermes to borrow Python from"; exit 1; }
umask 077
mkdir -p "$run"/{home/.hermes/plugins,tmp,xdg,src}
hh=$run/home/.hermes
if [ ! -e "$run/src/hermes_cli" ]; then
  git -C "$vanilla" rev-parse upstream/main > "$run/commit"
  git -C "$vanilla" archive "$(cat "$run/commit")" | tar -x -C "$run/src"
fi
rm -rf "$hh/plugins/backgroundbuddy" "$hh/plugins/policytools"
cp -r "$here/plugin/backgroundbuddy" "$hh/plugins/backgroundbuddy"
cp -r "$here/plugin/tests/support/policytools" "$hh/plugins/policytools"
[ -s "$run/key" ] || head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n' > "$run/key"
# Pairing must exist before the gateway starts: the plugin then opens the bridge itself.
echo "$port" > "$run/port"
PYTHONPATH="$here/plugin" /usr/bin/python3 - "$hh" "$bridge_port" > "$run/pairing-client.json" <<'PY'
import json, sys
from backgroundbuddy import pairing
hermes_home, port = sys.argv[1], int(sys.argv[2])
print(json.dumps(pairing.client_config(pairing.create_pairing(hermes_home, port=port))))
PY
stt_block=""
if [ -n "${BB_STT_PROVIDER:-}" ]; then stt_block="stt:
  provider: ${BB_STT_PROVIDER}"; fi
# "rig": this machine's own speech service, so no recording leaves it
if [ "${BB_STT_PROVIDER:-}" = "rig" ]; then stt_block="$stt_block
  providers:
    rig:
      type: command
      timeout: 60
      command: /usr/bin/python3 $here/scripts/rig-stt.py {input_path} {output_path}"; fi
stt_env=()
if [ "${BB_STT_PROVIDER:-}" = "openai" ]; then
  stt_env=("OPENAI_API_KEY=$(grep -m1 '^OPENAI_API_KEY=' ${HOME}/.hermes/.env | cut -d= -f2- | tr -d '\"' || true)")
elif [ "${BB_STT_PROVIDER:-}" = "gemini" ]; then
  stt_env=("GEMINI_API_KEY=$(grep -m1 '^GEMINI_API_KEY=' ${HOME}/.hermes/.env | cut -d= -f2- | tr -d '\"' || true)")
fi
# BB_THINK=0: the model answers at once instead of thinking first. Picking a tool or changing
# a sentence needs no thinking, and it takes most of the time.
model_block="model:
  provider: custom
  default: ${BB_MODEL:-active:main}
  base_url: ${BB_MODEL_URL:-http://127.0.0.1:8091/v1}
  context_length: 131072"
if [ "${BB_THINK:-1}" = "0" ]; then model_block="model:
  provider: custom:quick
  default: ${BB_MODEL:-active:main}
  context_length: 131072
custom_providers:
  - name: quick
    base_url: ${BB_MODEL_URL:-http://127.0.0.1:8091/v1}
    api_key: none
    model: ${BB_MODEL:-active:main}
    extra_body:
      chat_template_kwargs:
        enable_thinking: false"; fi
plugins="backgroundbuddy, policytools" toolsets="backgroundbuddy" real_block="" real_env=()
if [ "${BB_TOOLS:-}" = "real" ]; then
  plugins="backgroundbuddy" toolsets="backgroundbuddy, search"
  rm -rf "$hh/plugins/policytools"
  real_block=$(/usr/bin/python3 "$here/scripts/real_tools.py" "$HOME/.hermes/config.yaml" "$hh/SOUL.md")
  real_env=("SEARXNG_URL=$(grep -m1 '^SEARXNG_URL=' "$HOME/.hermes/.env" | cut -d= -f2- | tr -d "\"'")")
fi
cat > "$hh/config.yaml" <<EOF
${model_block}
tools:
  tool_search:
    enabled: "off"
plugins:
  enabled: [${plugins}]
approvals:
  mode: ${BB_APPROVALS:-manual}
  timeout: 120
platform_toolsets:
  api_server: [${toolsets}]
cron:
  ticker_enabled: false
memory:
  memory_enabled: false
  user_profile_enabled: false
security:
  allow_lazy_installs: false
${stt_block}
${real_block}
EOF
echo "Hermes $(cut -c1-11 "$run/commit") on 127.0.0.1:$port, bridge on :$bridge_port (approvals: ${BB_APPROVALS:-manual})"
exec env -i HOME="$run/home" HERMES_HOME="$hh" PATH=/usr/bin:/bin LANG=C.UTF-8 TMPDIR="$run/tmp" \
  XDG_RUNTIME_DIR="$run/xdg" BACKGROUNDBUDDY_DEBUG="${BB_DEBUG:-}" \
  BACKGROUNDBUDDY_VOICE_URL="${BB_VOICE_URL-http://127.0.0.1:8765}" \
  BACKGROUNDBUDDY_ELEVEN_KEY_FILE="${BB_ELEVEN_KEY_FILE-$HOME/.config/backgroundbuddy/elevenlabs.key}" \
  ${stt_env[@]+"${stt_env[@]}"} ${real_env[@]+"${real_env[@]}"} \
  API_SERVER_KEY="$(cat "$run/key")" API_SERVER_PORT="$port" API_SERVER_HOST=127.0.0.1 \
  "$python" -I -c "import sys, site, runpy; site.addsitedir('$site'); sys.path.insert(0, '$run/src'); \
sys.argv = ['$run/src/hermes_cli/main.py', 'gateway', 'run']; sys._hermes_relaunched = True; \
runpy.run_module('hermes_cli.main', run_name='__main__', alter_sys=True)"
