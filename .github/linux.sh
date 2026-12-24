#!/bin/sh
# The way from the app to the keyboard on a real Linux. The kernel makes the dongle, everything else is real.
set -eu
program=$(cargo test --locked --no-run --message-format=json 2>/dev/null | jq -r 'select(.executable != null) | .executable' | tail -1)
echo "$program on $(uname -r)"

sudo modprobe uhid || {
    sudo apt-get update -q
    sudo apt-get install -yq "linux-modules-extra-$(uname -r)"
    sudo modprobe uhid
}
modinfo -F filename dummy_hcd g_mass_storage usb_storage vfat raw_gadget usbip_host vhci_hcd usbip_vudc || true
command -v udisksctl pkexec mkfs.vfat || true

sudo env FIDOO_SECONDS=50 "$program" the_kernel_makes_a_dongle --ignored --nocapture > dongle.txt 2>&1 &
sleep 3
ls -l /dev/hidraw* || { cat dongle.txt; exit 1; }
ls /sys/class/leds

echo "The rule for udev is missing at first, then the system lets the app in."
mkdir -p seen
FIDOO_SEEN=seen FIDOO_SECONDS=40 "$program" the_real_app_thread_tells --ignored --nocapture > app.txt 2>&1 &
sleep 7
sudo chmod a+rw /dev/hidraw*
wait
cat dongle.txt app.txt
grep -q 'NoAccess { dongle: true' app.txt
grep -q 'connected, over the dongle: true' app.txt
