# Create a udev rule that prevents usbhid from binding to VBand
sudo tee /etc/udev/rules.d/99-vband.rules << 'EOF'
# VBand USB device - prevent usbhid driver and allow user access
SUBSYSTEM=="usb", ATTRS{idVendor}=="413d", ATTRS{idProduct}=="2107", MODE="0666", ENV{ID_INPUT}="", ENV{ID_INPUT_KEYBOARD}=""
SUBSYSTEM=="usb", ATTRS{idVendor}=="413d", ATTRS{idProduct}=="2107", DRIVER=="usbhid", RUN+="/bin/sh -c 'echo -n %k > /sys/bus/usb/drivers/usbhid/unbind'"
EOF

# Reload udev rules
sudo udevadm control --reload-rules

# Unplug and replug the VBand device
