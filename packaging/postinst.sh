#!/bin/sh
# After the package is installed: make the new udev rule count for devices already plugged in.
# Never fails the installation (a container or WSL2 without udev running is fine).
if command -v udevadm >/dev/null 2>&1; then
    udevadm control --reload-rules 2>/dev/null || true
    udevadm trigger 2>/dev/null || true
fi
exit 0
