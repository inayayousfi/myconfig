#!/bin/bash
# Turns on two simulated Wi-Fi radios with mac80211_hwsim, as root, and serves a WPA2 network
# named <ssid> with the passphrase <passphrase> and DHCP from the second one. NetworkManager
# leaves that radio alone, so the first one, wlan0, is the machine's only Wi-Fi card.
#
#   wifi-ap.sh <ssid> <passphrase>
set -euo pipefail

ssid=$1
passphrase=$2
ap=wlan1

echo "==> Installing hostapd and dnsmasq"
# The live system fills pacman's keyring at boot; starting the unit waits until it has. An
# installed system has no such unit.
systemctl start pacman-init.service 2>/dev/null || true
pacman -Sy --noconfirm --needed hostapd dnsmasq

echo "==> Keeping NetworkManager off the access point's radio"
mkdir -p /etc/NetworkManager/conf.d
printf '[keyfile]\nunmanaged-devices=interface-name:%s\n' "$ap" \
    >/etc/NetworkManager/conf.d/99-inayos-test-access-point.conf
nmcli general reload conf

echo "==> Turning on two simulated radios"
modprobe mac80211_hwsim radios=2
for _ in $(seq 30); do
    [[ -e /sys/class/net/$ap ]] && break
    sleep 1
done
ip link set "$ap" up
ip address add 10.42.42.1/24 dev "$ap"

echo "==> Serving $ssid from $ap"
cat >/run/inayos-test-access-point.conf <<CONF
interface=$ap
driver=nl80211
ssid=$ssid
hw_mode=g
channel=6
wpa=2
wpa_key_mgmt=WPA-PSK
rsn_pairwise=CCMP
wpa_passphrase=$passphrase
CONF
hostapd -B /run/inayos-test-access-point.conf
dnsmasq --interface="$ap" --bind-interfaces --port=0 --dhcp-range=10.42.42.10,10.42.42.50,12h
