# A hidden Linux desktop to rehearse the app on: scripts/linux/rehearse-host.sh
FROM archlinux:latest
RUN pacman -Syu --noconfirm --needed webkit2gtk-4.1 xorg-server-xvfb xorg-xwininfo xorg-xprop feh imagemagick openbox picom mesa xdotool xclip xterm python alsa-lib
# the app types with wtype, which needs Wayland; on this X11 screen xdotool does the same
RUN printf '#!/bin/sh\nshift\nexec xdotool type --delay 5 -- "$@"\n' > /usr/local/bin/wtype \
 && printf '#!/bin/sh\nshift\nprintf "%%s" "$1" | xclip -selection clipboard\n' > /usr/local/bin/wl-copy \
 && chmod 755 /usr/local/bin/wtype /usr/local/bin/wl-copy
