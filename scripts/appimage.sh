#!/usr/bin/env bash
# Monta o AppImage com o launcher já compilado e as bibliotecas de que ele
# precisa, para abrir sem instalar nada. Os empacotadores prontos forçam o X11,
# e o painel sobre o jogo só existe no Wayland.
#
# Uso: scripts/appimage.sh SAÍDA [EXECUTÁVEL]
# No Ubuntu, precisa de: patchelf squashfs-tools libgtk-layer-shell0
# glib-networking dconf-gsettings-backend librsvg2-common gsettings-desktop-schemas
# gstreamer1.0-plugins-{base,good}
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
output="$(realpath "$1")"
binary="$(realpath "${2:-$root/target/release/tri-launcher}")"
system=/usr/lib/x86_64-linux-gnu
runtime_url=https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
runtime_sha256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d

# O que precisa ser do sistema, porque conversa com o driver de vídeo, com o
# compositor ou com as fontes. Segue a lista do projeto AppImage, mais o Wayland.
host='^(ld-linux.*|lib(c|m|dl|rt|pthread|resolv|util|anl|mvec|nss_.*|stdc\+\+|gcc_s'
host+='|GL|EGL|GLX|GLdispatch|OpenGL|GLESv2|glapi|drm|gbm|X11|X11-xcb|xcb|xcb-dri[23]'
host+='|wayland-(client|cursor|egl|server)|fontconfig|freetype|harfbuzz|fribidi'
host+='|asound|expat|z|uuid|com_err|gpg-error|gmp|ICE|SM))\.so'

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
usr="$work/app/usr"
lib="$usr/lib"
mkdir -p "$usr/bin" "$lib/gio" "$usr/share/glib-2.0/schemas"

install -m755 "$binary" "$usr/bin/tri-launcher"
webkit="$usr/lib/x86_64-linux-gnu/webkit2gtk-4.1"
mkdir -p "$webkit/injected-bundle"
cp "$system"/webkit2gtk-4.1/WebKit{Web,Network,GPU}Process "$webkit"
cp "$system"/webkit2gtk-4.1/injected-bundle/*.so "$webkit/injected-bundle"
# Carregados em tempo de execução, então não aparecem como dependências.
cp "$system"/gio/modules/{libgiognutls,libdconfsettings}.so "$lib/gio"
# Os avisos sonoros saem pelo GStreamer.
mkdir "$lib/gstreamer-1.0"
for plugin in app audioconvert audioresample autodetect coreelements pulseaudio volume; do
  cp "$system/gstreamer-1.0/libgst$plugin.so" "$lib/gstreamer-1.0"
done
cp -L "$system/libgtk-layer-shell.so.0" "$lib"
svg="$(find "$system/gdk-pixbuf-2.0" -name 'libpixbufloader[-_]svg.so' | head -1)"
cp "$svg" "$lib"

find "$usr" -type f -exec ldd {} \; | awk '$2 == "=>" && $3 ~ /^\// {print $1, $3}' | sort -u |
  while read -r name path; do
    [[ $name =~ $host ]] || [ -e "$lib/$name" ] || cp -L "$path" "$lib/$name"
  done

find "$usr" -type f | while read -r file; do
  patchelf --set-rpath "\$ORIGIN/$(realpath --relative-to="$(dirname "$file")" "$lib")" "$file"
done
# O WebKit guarda o caminho dos processos dele. O novo tem o mesmo tamanho e
# parte da pasta atual, que o launcher ajusta ao abrir.
sed -i "s|$system/webkit2gtk-4.1|././/lib/x86_64-linux-gnu/webkit2gtk-4.1|g" \
  "$lib"/libwebkit2gtk-4.1.so.0
if grep -q "$system/webkit2gtk-4.1" "$lib"/libwebkit2gtk-4.1.so.0 ||
  ! grep -q '\././/lib/x86_64-linux-gnu/webkit2gtk-4.1' "$lib"/libwebkit2gtk-4.1.so.0; then
  echo "o WebKit mudou o jeito de guardar o caminho dele" >&2
  exit 1
fi

"$system"/gdk-pixbuf-2.0/gdk-pixbuf-query-loaders "$svg" |
  sed "s|$(dirname "$svg")/|lib/|" >"$lib/loaders.cache"
cp /usr/share/glib-2.0/schemas/{org.gtk.Settings.*.gschema.xml,org.gnome.desktop.{interface,enums}.*xml} \
  "$usr/share/glib-2.0/schemas"
glib-compile-schemas "$usr/share/glib-2.0/schemas"

app="$work/app"
ln -s usr/bin/tri-launcher "$app/AppRun"
cp "$root/assets/tri-launcher.desktop" "$app"
cp "$root/assets/icon.svg" "$app/tri-launcher.svg"
ln -s tri-launcher.svg "$app/.DirIcon"

curl -fsSL --retry 3 -o "$work/runtime" "$runtime_url"
echo "$runtime_sha256  $work/runtime" | sha256sum -c --quiet
mksquashfs "$app" "$work/image" -root-owned -noappend -quiet -no-progress -comp zstd -Xcompression-level 19 >/dev/null
cat "$work/runtime" "$work/image" >"$output"
chmod 755 "$output"
du -h "$output"
