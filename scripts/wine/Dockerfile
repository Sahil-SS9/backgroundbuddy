# A newer Wine than Debian has: Microsoft's web view crashes in Wine 10 and runs in Wine 11.
# Built on the hidden desktop of scripts/linux/Dockerfile. Used by scripts/wine/shell-host.sh.
FROM backgroundbuddy-linux
RUN pacman -Sy --noconfirm --needed wine socat noto-fonts procps-ng && wine --version
