#!/bin/sh
# Extract the offline archive, then run this script from its extracted directory.
set -eu
umask 077
root=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd -P)
base="$HOME/.local/share/dope-agent"
current="$base/current"
previous="$base/previous"
mode=${1:-install}

verify_tree() {
    tree=$1
    test -d "$tree" && test ! -L "$tree"
    test -z "$(find "$tree" -type l -print -quit)"
    (cd "$tree" && sha256sum -c CHECKSUMS >/dev/null)
    test -x "$tree/bin/dope-agent" && test -x "$tree/bin/pocket-tts-worker"
    test -r "$tree/lib/moonshine_voice/libmoonshine.so"
    test -z "$(find "$tree" -perm /022 -print -quit)"
}

switch_to() {
    target=$1
    case "$target" in "$base"/versions/*) ;; *) echo 'Invalid version path' >&2; exit 1;; esac
    verify_tree "$target"
    ln -s "$target" "$base/.current-$$"
    mv -Tf "$base/.current-$$" "$current"
}

if [ "$mode" = rollback ]; then
    test -L "$previous" || { echo 'No previous version' >&2; exit 1; }
    target=$(readlink "$previous")
    old=$(readlink "$current")
    switch_to "$target"
    ln -s "$old" "$base/.previous-$$"
    mv -Tf "$base/.previous-$$" "$previous"
    echo "Rolled back to $target. Restart the user service to apply."
    exit 0
fi
test "$mode" = install || { echo 'Usage: install.sh [install|rollback]' >&2; exit 1; }
test -n "${HOME:-}" && test -d "$HOME"
verify_tree "$root/payload"
version=$(cat "$root/VERSION")
case "$version" in *[!a-zA-Z0-9._-]*|'') echo 'Invalid version' >&2; exit 1;; esac
mkdir -p "$base/versions" "$HOME/.local/bin" "$HOME/.local/share/applications" "$HOME/.config/systemd/user"
destination="$base/versions/$version"
if [ ! -e "$destination" ]; then
    staging="$base/versions/.staging-$version-$$"
    trap 'rm -rf -- "$staging"' EXIT HUP INT TERM
    mkdir "$staging"
    cp -a "$root/payload/." "$staging/"
    cp "$root/CHECKSUMS" "$staging/CHECKSUMS"
    chmod -R go-w "$staging"
    verify_tree "$staging"
    mv "$staging" "$destination"
    trap - EXIT HUP INT TERM
fi
verify_tree "$destination"
binary="$HOME/.local/bin/dope-agent"
if [ -e "$binary" ] && [ ! -L "$binary" ]; then
    echo "Existing $binary is not a symlink; move it aside before installing" >&2
    exit 1
fi
if [ -L "$current" ]; then
    old=$(readlink "$current")
    case "$old" in "$base"/versions/*) verify_tree "$old";; *) echo 'Unrecognized current version' >&2; exit 1;; esac
    ln -s "$old" "$base/.previous-$$"
    mv -Tf "$base/.previous-$$" "$previous"
elif [ -e "$current" ]; then
    echo 'Current version path is not a symlink' >&2; exit 1
fi
ln -s "$current/bin/dope-agent" "$binary.tmp-$$"
mv -Tf "$binary.tmp-$$" "$binary"
for file in dope-agent.desktop dope-agent.service; do
    case "$file" in
        *.desktop) target="$HOME/.local/share/applications/$file";;
        *.service) target="$HOME/.config/systemd/user/$file";;
    esac
    if [ "$file" = dope-agent.desktop ]; then
        sed '/^Exec=/d' "$destination/integration/$file" > "$target.tmp-$$"
        printf 'Exec="%s" desktop\n' "$binary" >> "$target.tmp-$$"
    else
        cp "$destination/integration/$file" "$target.tmp-$$"
    fi
    chmod 0644 "$target.tmp-$$"
    mv -f "$target.tmp-$$" "$target"
done
switch_to "$destination"

config="$HOME/.config/dope-agent/config.env"
if [ ! -e "$config" ]; then
    mkdir -p "$HOME/.config/dope-agent"
    chmod 0700 "$HOME/.config/dope-agent"
    cat > "$config.tmp-$$" <<'EOF'
DOPE_MEMORY_ENABLED=true
DOPE_VOICE_ENABLED=true
DOPE_VOICE_MODE=push-to-talk
DOPE_STT_PROVIDER=moonshine-native
DOPE_STT_MODEL=Moonshine English Small Streaming
DOPE_STT_DEVICE=cpu
DOPE_TTS_PROVIDER=pocket-native
DOPE_TTS_MODEL=english_18m_2026-10
DOPE_TTS_DEVICE=cpu
DOPE_TTS_VOICE=alba
DOPE_TTS_SPEED=1.0
EOF
    chmod 0600 "$config.tmp-$$"
    if [ ! -e "$config" ]; then mv "$config.tmp-$$" "$config"; else rm "$config.tmp-$$"; fi
fi
echo "Installed $version. Start with: systemctl --user daemon-reload && systemctl --user enable --now dope-agent"
echo "Rollback: $root/install.sh rollback"
