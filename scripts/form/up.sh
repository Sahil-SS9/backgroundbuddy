# Inside the container: a screen, the bus that Cua reads windows with, and the form.
export DISPLAY=:9 HOME=/tmp XDG_RUNTIME_DIR=/tmp/rt CUA_DRIVER_TELEMETRY=0; mkdir -p /tmp/rt; chmod 700 /tmp/rt
Xvfb :9 -screen 0 1280x1024x24 >/dev/null 2>&1 & sleep 1; openbox >/dev/null 2>&1 &
dbus-daemon --session --address=unix:path=/tmp/rt/bus --fork; export DBUS_SESSION_BUS_ADDRESS=unix:path=/tmp/rt/bus
/usr/lib/at-spi-bus-launcher --launch-immediately >/dev/null 2>&1 & sleep 1; python3 /form/form.py & sleep 100000
