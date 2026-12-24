#!/bin/bash
# Vega'yı sanal bir ekranda gerçek fare ve tuş hareketleriyle dener. Kullanım: dene.sh <vega> <çıktı klasörü>
D=$(dirname "$(realpath "$0")"); [ -n "$DBUS_SESSION_BUS_ADDRESS" ] || exec dbus-run-session -- bash "$0" "$@"
V=$(realpath "$1"); O=$(realpath "$2"); cd "$O"; bad=0
export XDG_RUNTIME_DIR=$(mktemp -d) HOME=$(mktemp -d) LANG=tr_TR.UTF-8; unset WAYLAND_DISPLAY XDG_SESSION_TYPE XDG_CONFIG_HOME XDG_DATA_HOME
ok() { if [ "$2" = "$3" ]; then echo "tamam  $1: $2"; else echo "HATA   $1: '$2', beklenen '$3'"; bad=1; fi; }
# ImageMagick Türkçe dilde "I" harfini karıştırıyor.
for t in convert identify import display; do eval "$t() { LC_ALL=C command $t \"\$@\"; }"; done
alive() { kill -0 $P 2>/dev/null && echo evet || echo hayir; }
card() { [ -n "$(xdotool search --onlyvisible --name '^Vega kart$' 2>/dev/null)" ] && echo acik || echo kapali; }
over() { [ -n "$(xdotool search --onlyvisible --name '^Vega$' 2>/dev/null)" ] && echo acik || echo kapali; }
clip() { rm -f p.png; timeout 5 xclip -selection clipboard -t image/png -o > p.png 2>/dev/null; identify -format '%wx%h' p.png 2>/dev/null; }
drag() { xdotool mousemove $1 $2 mousedown 1; sleep .05; xdotool mousemove $((($1+$3)/2)) $((($2+$4)/2)); sleep .05; xdotool mousemove $3 $4; sleep .05; xdotool mouseup 1; }
hot() { xdotool key super+shift+s; sleep .5; }

Xvfb :77 -screen 0 1600x900x24 -noreset >/dev/null 2>&1 & X=$!; export DISPLAY=:77; sleep 1
xrandr --setmonitor sol 800/200x900/220+0+0 screen; xrandr --setmonitor sag 800/200x900/220+800+0 none
xrandr --listmonitors; picom --backend xrender >/dev/null 2>&1 & convert -size 1600x900 xc:"#3366cc" mavi.png; display -geometry +0+0 mavi.png & sleep 1.5
xterm -geometry 60x15+150+200 -bg '#aa2200' -e sleep 600 & sleep 1
"$V" & P=$!; sleep 1; echo "bellek (beklerken): $(awk '/VmRSS/{print $2/1024" MB"}' /proc/$P/status)"
hot; ok "kısayol seçimi açtı" "$(over)" acik; import -window root secim.png
drag 700 300 1000 500; sleep .15; import -window root ucus.png; sleep .6
ok "iki ekrana uzanan seçim" "$(clip)" 301x201; ok "renk" "$(convert p.png -format '%[pixel:p{290,190}]' info:)" 'srgb(51,102,204)'
ok "kart" "$(card)" acik; import -window root kart.png
for s in "300 8" "6 300" "10 10"; do set -- $s; hot; drag 900 100 $((900+$1)) $((100+$2)); sleep .6; ok "ince seçim" "$(clip) $(alive)" "$(($1+1))x$(($2+1)) evet"; done
drag 1300 640 1345 640; sleep .4; ok "az sürükleyince kart" "$(card)" acik
drag 1300 640 1500 640; sleep .4; ok "sağa sürükleyince kart" "$(card)" kapali
hot; xdotool key Return; sleep .6; ok "Enter tüm ekran" "$(clip)" 800x900
hot; xdotool mousemove 300 300 click 1; sleep .6; S=$(clip); echo "pencere: $S"; ok "tıkla: pencere" "$([ -n "$S" ] && [ "$S" != 800x900 ] && echo evet)" evet
hot; xdotool key Escape; sleep .2; ok "Esc" "$(over)" kapali; hot; xdotool mousemove 50 50 click 3; sleep .2; ok "sağ tık" "$(over)" kapali
"$V"; sleep .5; ok "ikinci kez açınca seçim" "$(over)" acik; xdotool key Escape
# Büyük (sıkışmayan) resim parça parça verilir
convert -size 1600x900 xc: +noise Random -depth 8 g.png; display -geometry +0+0 g.png & N=$!; sleep 2
hot; drag 0 0 1599 899; sleep 1.2; ok "büyük resim" "$(clip) $([ $(stat -c %s p.png) -gt 1048576 ] && echo parcali)" "1600x900 parcali"; kill $N
hot; drag 100 100 400 300; sleep .7; xdotool mousemove 600 803; sleep .3; import -window root dugme.png; xdotool click 1; for i in 1 2 3 4 5 6 7 8; do sleep 1; W=$(xdotool search --onlyvisible --class zenity | tail -1); [ -n "$W" ] && break; done; import -window root kaydet.png
ok "Kaydet penceresi" "$([ -n "$W" ] && echo acik)" acik; pkill zenity; sleep .3
hot; drag 100 100 400 300; xdotool mousemove 20 20; sleep 8; ok "kendiliğinden kapanma" "$(card)" kapali
ok "çalışıyor" "$(alive)" evet; echo "bellek: $(awk '/VmRSS/{print $2/1024" MB"}' /proc/$P/status)"
"$V" --kapat; sleep .5; ok "--kapat" "$(alive)" hayir

echo "--- Wayland yolu (sahte masaüstü portalı, 2 kat ölçekli resim)"
convert -size 3200x1800 gradient:red-blue -depth 8 kaynak.png; mkdir r; cp kaynak.png "r/ekran görüntüsü.png"
export XDG_SESSION_TYPE=wayland
dbus-run-session -- bash -c "/usr/bin/python3 '$D/portal.py' '$O/r/ekran görüntüsü.png' '$O/kaydedilen.png' & sleep 1; '$V' --cek & sleep 1.5; xdotool mousemove 100 100 mousedown 1 mousemove 300 200 mouseup 1; sleep 1; timeout 5 xclip -selection clipboard -t image/png -o > w.png; xdotool mousemove 600 803 click 1; sleep 1.5; '$V' --kapat; kill %1"
ok "ölçekli seçim" "$(identify -format '%wx%h' w.png)" 402x202; ok "geçici dosya silindi" "$(ls r | wc -l)" 0; ok "portal ile kaydetme" "$(identify -format '%wx%h' kaydedilen.png 2>/dev/null)" 402x202

echo "--- Kurulum"
export XDG_CURRENT_DESKTOP=ubuntu:GNOME
dbus-run-session -- bash -c "gsettings set org.gnome.settings-daemon.plugins.media-keys custom-keybindings \"['/x/']\"; '$V' --kur; sleep 1; ls -R $HOME/.local $HOME/.config | grep -c vega; desktop-file-validate $HOME/.local/share/applications/vega.desktop && echo gecerli; gsettings get org.gnome.settings-daemon.plugins.media-keys custom-keybindings; '$V' --kaldir; gsettings get org.gnome.settings-daemon.plugins.media-keys custom-keybindings; find $HOME/.local $HOME/.config -name '*vega*'" | tee kur.txt
ok "kısayol listesi" "$(grep -c "'/x/', '/org/gnome.*vega/'" kur.txt) $(tail -1 kur.txt)" "1 ['/x/']"
kill $X; exit $bad
