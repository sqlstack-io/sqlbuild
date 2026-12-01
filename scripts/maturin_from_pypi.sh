#!/usr/bin/env bash
# Builds with maturin installed from PyPI, for when PyO3/maturin-action cannot download maturin
# from GitHub releases. MATURIN_VERSION is the version the action is pinned to. Linux builds run in
# the manylinux image the action builds in, so the wheel carries the same platform tag; macOS and
# Windows build on the host.
# Usage: scripts/maturin_from_pypi.sh build|sdist [maturin arguments...]; builds read TARGET.
set -euo pipefail

: "${MATURIN_VERSION:?MATURIN_VERSION names the maturin version to install}"
command=$1
shift
echo "::warning::maturin-action failed twice; building with maturin ${MATURIN_VERSION} from PyPI"

if [[ "${RUNNER_OS}" == Linux && "${command}" == build ]]; then
	case "${TARGET}" in
		x86_64 | aarch64) triple="${TARGET}-unknown-linux-gnu" ;;
		*) echo "no manylinux fallback for ${TARGET}" >&2; exit 1 ;;
	esac
	# The action's container downloads this asset without -f, so its log never shows why a
	# download failed. Fetch it once more and log the status, and a short body if that is all it got.
	asset="https://github.com/PyO3/maturin/releases/download/v${MATURIN_VERSION}/maturin-${TARGET}-unknown-linux-musl.tar.gz"
	probe="$(mktemp)"
	# Only the host is logged: the final URL is a signed download link.
	curl -sSL -o "${probe}" -w 'maturin asset: HTTP %{http_code}, %{size_download} bytes from %{url_effective}\n' "${asset}" \
		| sed -E 's#(from https://[^/]+)/.*#\1#' || true
	(( $(wc -c < "${probe}") >= 4096 )) || head -c 600 "${probe}"
	echo
	rm -f "${probe}"
	# The build's own variables, such as the dist build's cargo limits and SQLBUILD_UI_REQUIRED.
	passed=()
	while IFS= read -r name; do
		passed+=(-e "${name}")
	done < <(compgen -e | grep -E '^(CARGO_|RUST|SQLBUILD_|MATURIN_|PYO3_)' | grep -vx CARGO_HOME)
	exec docker run --rm -v "${GITHUB_WORKSPACE}:${GITHUB_WORKSPACE}" -w "${PWD}" "${passed[@]}" \
		"quay.io/pypa/manylinux2014_${TARGET}:latest" bash -euo pipefail -c '
			curl --proto "=https" --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
			export PATH="${HOME}/.cargo/bin:/opt/python/cp312-cp312/bin:${PATH}"
			python3.12 -m pip install --disable-pip-version-check "maturin==${MATURIN_VERSION}"
			exec maturin "$@"' maturin build --target "${triple}" "$@"
fi

python=python
command -v python > /dev/null || python=python3
"${python}" -m venv "${RUNNER_TEMP}/maturin-pypi"
venv_python="${RUNNER_TEMP}/maturin-pypi/bin/python"
[[ -x "${venv_python}" ]] || venv_python="${RUNNER_TEMP}/maturin-pypi/Scripts/python.exe"
"${venv_python}" -m pip install --disable-pip-version-check "maturin==${MATURIN_VERSION}"

if [[ "${command}" == sdist ]]; then
	exec "${venv_python}" -m maturin sdist "$@"
fi
case "${RUNNER_OS}-${TARGET}" in
	macOS-x86_64) triple=x86_64-apple-darwin ;;
	macOS-aarch64) triple=aarch64-apple-darwin ;;
	Windows-x86_64) triple=x86_64-pc-windows-msvc ;;
	*) echo "no host fallback for ${RUNNER_OS} ${TARGET}" >&2; exit 1 ;;
esac
rustup target add "${triple}"
exec "${venv_python}" -m maturin build --target "${triple}" "$@"
