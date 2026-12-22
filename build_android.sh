#!/usr/bin/env bash
# build_android.sh — build phira for Android on an arm64 Mac using Docker
# Usage:
#   ./build_android.sh                        # build arm64 .so + repack + sign APK (default: official miniquad, no ANGLE)
#   SIGN_APK=0 ./build_android.sh             # build .so only
#   TARGET=armv7-linux-androideabi ./build_android.sh
#   TARGET=ALL ./build_android.sh             # build arm64 + arm32 APKs
#
# Build-time matrix (4 combinations via MINIQUAD x ANGLE):
#   MINIQUAD=official ANGLE=0 ./build_android.sh  # official prpr-miniquad + system EGL  (default, pre-release #1)
#   MINIQUAD=official ANGLE=1 ./build_android.sh  # official prpr-miniquad + bundled ANGLE libs
#   MINIQUAD=angle    ANGLE=0 ./build_android.sh  # ANGLE prpr-miniquad    + system EGL
#   MINIQUAD=angle    ANGLE=1 ./build_android.sh  # ANGLE prpr-miniquad    + bundled ANGLE libs (pre-release #2)
#
# Optional overrides:
#   MINIQUAD_ANGLE_REPO=https://github.com/axycri7/prpr-miniquad
#   MINIQUAD_ANGLE_REV=f9a6fdb
#   MACROQUAD=official|angle (defaults to MINIQUAD)
#   MACROQUAD_ANGLE_REPO=https://github.com/axycri7/prpr-macroquad
#   MACROQUAD_ANGLE_REV=7510d40
#   ANGLE_RELEASE_REPO=axycri7/build-angle
#
# Outputs land in:
#   target/android-<arch>[suffix]/libphira.so
#   target/android-<arch>[suffix]/phira-unsigned.apk
#   target/android-<arch>[suffix]/phira-signed.apk
#   where [suffix] is: "" (official+0), "-official-angle" (official+1),
#                      "-angle-miniquad" (angle+0), "-angle" (angle+1)
#
# On first run a signing key is auto-generated in the "phira-keystore" volume.
# If ./apk/input.apk is absent, single-target builds download the base APK automatically.
# TARGET=ALL uses per-ABI caches: ./apk/input-arm64.apk and ./apk/input-arm32.apk.
set -euo pipefail

TARGET="${TARGET:-aarch64-linux-android}"
SIGN_APK="${SIGN_APK:-1}"
PKG_NAME="${PKG_NAME:-i7.axycr.phiradbg}"
MINIQUAD="${MINIQUAD:-official}"
MACROQUAD="${MACROQUAD:-${MINIQUAD}}"
ANGLE="${ANGLE:-0}"
MINIQUAD_ANGLE_REPO="${MINIQUAD_ANGLE_REPO:-https://github.com/axycri7/prpr-miniquad}"
MINIQUAD_ANGLE_REV="${MINIQUAD_ANGLE_REV:-f9a6fdb}"
MACROQUAD_ANGLE_REPO="${MACROQUAD_ANGLE_REPO:-https://github.com/axycri7/prpr-macroquad}"
MACROQUAD_ANGLE_REV="${MACROQUAD_ANGLE_REV:-7510d40}"
ANGLE_RELEASE_REPO="${ANGLE_RELEASE_REPO:-axycri7/build-angle}"

IMAGE="phira-android-builder"
CONTAINER_NAME="phira-android-build"
SUPPORTED_TARGETS=(
    "aarch64-linux-android"
    "armv7-linux-androideabi"
)

arch_label_for_target() {
    case "$1" in
        aarch64-linux-android)   echo "arm64" ;;
        armv7-linux-androideabi) echo "arm32" ;;
        *)
            echo "ERROR: unsupported TARGET=$1" >&2
            echo "Supported targets:" >&2
            echo "  aarch64-linux-android" >&2
            echo "  armv7-linux-androideabi" >&2
            echo "  ALL" >&2
            exit 1
            ;;
    esac
}

case "${MINIQUAD}" in
    official | angle) ;;
    *)
        echo "ERROR: unsupported MINIQUAD=${MINIQUAD}" >&2
        echo "Supported values: official, angle" >&2
        exit 1
        ;;
esac

case "${MACROQUAD}" in
    official | angle) ;;
    *)
        echo "ERROR: unsupported MACROQUAD=${MACROQUAD}" >&2
        echo "Supported values: official, angle" >&2
        exit 1
        ;;
esac

case "${ANGLE}" in
    0 | 1) ;;
    *)
        echo "ERROR: unsupported ANGLE=${ANGLE}" >&2
        echo "Supported values: 0, 1" >&2
        exit 1
        ;;
esac

if [[ "${TARGET}" == "ALL" ]]; then
    BUILD_TARGETS=("${SUPPORTED_TARGETS[@]}")
else
    # Validate early and normalize to an array so the rest of the script has one path.
    arch_label_for_target "${TARGET}" > /dev/null
    BUILD_TARGETS=("${TARGET}")
fi

if [[ "${ANGLE}" == "1" ]]; then
    for build_target in "${BUILD_TARGETS[@]}"; do
        if [[ "${build_target}" != "aarch64-linux-android" ]]; then
            echo "ERROR: ANGLE=1 currently supports only aarch64-linux-android, got ${build_target}" >&2
            exit 1
        fi
    done
fi

case "${MINIQUAD}:${ANGLE}" in
    official:0) OUT_SUFFIX="" ;;
    official:1) OUT_SUFFIX="-official-angle" ;;
    angle:0)    OUT_SUFFIX="-angle-miniquad" ;;
    angle:1)    OUT_SUFFIX="-angle" ;;
esac

# ── Volume names (persist across builds) ─────────────────────────────────────
VOL_CARGO_REGISTRY="phira-cargo-registry"
VOL_CARGO_GIT="phira-cargo-git"
VOL_RUST_TARGET="phira-rust-target"
VOL_ANDROID_SDK="phira-android-sdk"
VOL_ANDROID_NDK="phira-android-ndk"
VOL_KEYSTORE="phira-keystore"

# ── Build the Docker image ────────────────────────────────────────────────────
echo "=== Building Docker image (linux/amd64) ==="
docker buildx build \
    --platform linux/amd64 \
    --load \
    -f Dockerfile.android \
    -t "${IMAGE}" \
    .

# ── Auto-generate keystore on first run ──────────────────────────────────────
if [[ "${SIGN_APK}" == "1" ]]; then
    docker volume inspect "${VOL_KEYSTORE}" > /dev/null 2>&1 || docker volume create "${VOL_KEYSTORE}"
    KEYSTORE_EXISTS=$(docker run --rm --platform linux/amd64 \
        -v "${VOL_KEYSTORE}:/keystore" \
        --entrypoint bash \
        "${IMAGE}" \
        -c '[[ -f /keystore/keystore.jks ]] && echo yes || echo no')
    if [[ "${KEYSTORE_EXISTS}" != "yes" ]]; then
        echo "=== Generating signing keystore (first run) ==="
        docker run --rm --platform linux/amd64 \
            -v "${VOL_KEYSTORE}:/keystore" \
            --entrypoint bash \
            "${IMAGE}" \
            -c '
                set -e
                keytool -genkeypair \
                    -keystore /keystore/keystore.jks \
                    -alias phira \
                    -keyalg RSA -keysize 2048 -validity 10000 \
                    -storepass phira-build \
                    -keypass phira-build \
                    -dname "CN=Phira Build, O=Self-Signed, C=US"
                printf "export KEYSTORE_PASS=\"phira-build\"\nexport KEY_ALIAS=\"phira\"\nexport KEY_PASS=\"phira-build\"\n" \
                    > /keystore/keystore.env
                echo "Keystore generated."
            '
    fi
fi

# ── Create named volumes if they don't exist ──────────────────────────────────
for vol in \
    "${VOL_CARGO_REGISTRY}" \
    "${VOL_CARGO_GIT}" \
    "${VOL_RUST_TARGET}" \
    "${VOL_ANDROID_SDK}" \
    "${VOL_ANDROID_NDK}" \
    "${VOL_KEYSTORE}"; do
    docker volume inspect "${vol}" > /dev/null 2>&1 || docker volume create "${vol}"
done

run_android_build() {
    local build_target="$1"
    local arch_label
    local out_dir
    local apk_input

    arch_label="$(arch_label_for_target "${build_target}")"
    local out_name="android-${arch_label}${OUT_SUFFIX}"
    out_dir="$(pwd)/target/${out_name}"
    mkdir -p "${out_dir}"

    DOCKER_ARGS=(
        --rm
        --name "${CONTAINER_NAME}-${arch_label}"
        --platform linux/amd64
        -e "TARGET=${build_target}"
        -e "SIGN_APK=${SIGN_APK}"
        -e "PKG_NAME=${PKG_NAME}"
        -e "MINIQUAD=${MINIQUAD}"
        -e "MINIQUAD_ANGLE_REPO=${MINIQUAD_ANGLE_REPO}"
        -e "MINIQUAD_ANGLE_REV=${MINIQUAD_ANGLE_REV}"
        -e "MACROQUAD=${MACROQUAD}"
        -e "MACROQUAD_ANGLE_REPO=${MACROQUAD_ANGLE_REPO}"
        -e "MACROQUAD_ANGLE_REV=${MACROQUAD_ANGLE_REV}"
        -e "ANGLE=${ANGLE}"
        -e "ANGLE_RELEASE_REPO=${ANGLE_RELEASE_REPO}"

        -v "$(pwd):/src"
        -v "${VOL_CARGO_REGISTRY}:/cargo/registry"
        -v "${VOL_CARGO_GIT}:/cargo/git"
        -v "${VOL_RUST_TARGET}:/src/target"
        -v "${VOL_ANDROID_SDK}:/opt/android-sdk"
        -v "${VOL_ANDROID_NDK}:/opt/android-ndk-r27c"
        -v "${VOL_KEYSTORE}:/keystore"

        # Output dir: host target/android-<arch>/ ↔ container /out/<TARGET>/
        -v "${out_dir}:/out/${build_target}"
    )

    if [[ "${SIGN_APK}" == "1" ]]; then
        mkdir -p "$(pwd)/apk"
        if [[ "${TARGET}" == "ALL" ]]; then
            apk_input="/apk/input-${arch_label}.apk"
        else
            apk_input="/apk/input.apk"
        fi
        DOCKER_ARGS+=(
            -e "APK_INPUT=${apk_input}"
            -v "$(pwd)/apk:/apk"
        )
    fi

    echo "=== Starting build container for ${build_target} (${arch_label}, MINIQUAD=${MINIQUAD}, ANGLE=${ANGLE}) ==="
    docker run "${DOCKER_ARGS[@]}" "${IMAGE}"

    echo ""
    echo "=== Done: ${build_target} (MINIQUAD=${MINIQUAD}, ANGLE=${ANGLE}) ==="
    echo "    .so          → target/${out_name}/libphira.so"
    if [[ "${SIGN_APK}" == "1" ]]; then
        echo "    unsigned APK → target/${out_name}/phira-unsigned.apk"
        echo "    signed APK   → target/${out_name}/phira-signed.apk"
    fi
}

for build_target in "${BUILD_TARGETS[@]}"; do
    run_android_build "${build_target}"
done

if [[ "${TARGET}" == "ALL" ]]; then
    echo ""
    echo "=== All Android targets done ==="
fi
