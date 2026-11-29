#!/usr/bin/env bash
# Installs nasm, which the AV1 encoder's x86_64 assembly needs at build time (#6165).
# Runs on GitHub's Linux, macOS and Windows (Git Bash) runners; a runner that
# already has a new enough nasm is left alone.
set -euo pipefail

readonly MINIMUM_MAJOR=2
readonly MINIMUM_MINOR=15

# Ubuntu noble's own package, fetched straight from a mirror: the central archive stalls under load
# and a full `apt-get update` for one 459 kB package then burns the job's budget (#6265).
NASM_DEB_FILE=nasm_2.16.01-1build1_amd64.deb
NASM_DEB_SHA256=22eede0f2dd62343b0298182f62f7485704fe02f166395b02c92a8883377e0b3
DEB_MIRRORS=(https://mirrors.edge.kernel.org/ubuntu http://azure.archive.ubuntu.com/ubuntu https://archive.ubuntu.com/ubuntu)
os_release_file=/etc/os-release

nasm_is_new_enough() {
	local version
	version=$(nasm -v 2>/dev/null | sed -nE 's/^NASM version ([0-9]+)\.([0-9]+).*/\1 \2/p')
	[[ -n "$version" ]] || return 1
	read -r major minor <<<"$version"
	# Base 10: NASM 3.x minors such as 08 would otherwise be read as octal.
	((10#$major > MINIMUM_MAJOR || (10#$major == MINIMUM_MAJOR && 10#$minor >= MINIMUM_MINOR)))
}

pinned_deb_applies() {
	local codename
	# shellcheck source=/dev/null
	codename=$(. "$os_release_file" 2>/dev/null && echo "${VERSION_CODENAME:-}")
	[[ "$codename" == noble && "$(dpkg --print-architecture)" == amd64 ]]
}

# Tries each mirror once (curl retries within its own bounded window) and keeps only a file whose hash matches the pin.
fetch_pinned_deb() {
	local destination=$1 mirror
	for mirror in "${DEB_MIRRORS[@]}"; do
		if curl --fail --silent --show-error --location --connect-timeout 10 --max-time 20 --retry 1 --retry-delay 2 \
			--output "$destination" "$mirror/pool/universe/n/nasm/$NASM_DEB_FILE" &&
			echo "$NASM_DEB_SHA256  $destination" | sha256sum --check --status; then
			return 0
		fi
		rm -f "$destination"
		echo "nasm package from $mirror failed" >&2
	done
	return 1
}

install_pinned_deb() {
	pinned_deb_applies || return 1
	local directory installed=1
	directory=$(mktemp -d)
	if fetch_pinned_deb "$directory/$NASM_DEB_FILE" && sudo dpkg -i "$directory/$NASM_DEB_FILE"; then
		installed=0
	else
		echo "install-nasm.sh: the pinned package could not be installed; falling back to apt" >&2
	fi
	rm -rf "$directory"
	return "$installed"
}

install_with_apt() {
	# The runner's Azure HTTP mirror can stall beyond the whole job budget (#5206).
	for mirrors in /etc/apt/apt-mirrors.txt /etc/apt/apt-mirrors-security.txt; do
		if [[ -f "$mirrors" ]]; then
			sudo sed -i \
				-e 's|http://azure.archive.ubuntu.com/ubuntu|https://archive.ubuntu.com/ubuntu|g' \
				-e 's|http://archive.ubuntu.com/ubuntu|https://archive.ubuntu.com/ubuntu|g' \
				-e 's|http://security.ubuntu.com/ubuntu|https://security.ubuntu.com/ubuntu|g' \
				"$mirrors"
		fi
	done
	local -a apt_options=(-o Acquire::Retries=2 -o Acquire::http::Timeout=20 -o Acquire::https::Timeout=20)
	# apt resumes partial downloads, so a retry finishes what one 180 s window could not (#6029).
	for attempt in 1 2 3; do
		sudo timeout 180 apt-get "${apt_options[@]}" -o APT::Update::Error-Mode=any update &&
			sudo timeout 180 apt-get "${apt_options[@]}" install -y --download-only --no-install-recommends nasm &&
			break
		echo "nasm download attempt $attempt failed" >&2
	done
	sudo timeout 180 apt-get "${apt_options[@]}" install -y --no-install-recommends nasm
}

install_on_windows() {
	choco install nasm -y --no-progress
	local nasm_dir="/c/Program Files/NASM"
	export PATH="$nasm_dir:$PATH"
	if [[ -n "${GITHUB_PATH:-}" ]]; then
		cygpath -w "$nasm_dir" >>"$GITHUB_PATH"
	fi
}

main() {
	if ! nasm_is_new_enough; then
		case "$(uname -s)" in
		Linux) install_pinned_deb || install_with_apt ;;
		Darwin) brew install nasm ;;
		MINGW* | MSYS* | CYGWIN*) install_on_windows ;;
		*)
			echo "install-nasm.sh: no installer for $(uname -s); install nasm ${MINIMUM_MAJOR}.${MINIMUM_MINOR}+ by hand" >&2
			exit 1
			;;
		esac
	fi

	if ! nasm_is_new_enough; then
		echo "install-nasm.sh: nasm ${MINIMUM_MAJOR}.${MINIMUM_MINOR}+ is required; found: $(nasm -v 2>&1 || echo none)" >&2
		exit 1
	fi
	nasm -v
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
	main
fi
