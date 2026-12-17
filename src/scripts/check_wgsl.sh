#!/usr/bin/env bash
# check_wgsl.sh — CPU-only WGSL syntax/type gate for the hand-written raw-gpu
# kernels (#1937).
#
# Why this exists:
#
#   The raw-gpu WGSL kernels (raw-gpu/src/*.wgsl) are compiled by naga at
#   runtime inside GpuContext's pipeline accessors — so a WGSL syntax or type
#   error is only caught when a GPU device actually compiles the shader, i.e.
#   on a local run or an Apple-side build. No CI step validated the shaders,
#   and the runtime raw-gpu tests need a GPU adapter that a stock Linux runner
#   doesn't have. This gate runs naga's WGSL front-end + validator on the CPU
#   with no GPU, so it catches shader breakage on every runner.
#
# What it checks:
#
#   naga has no `#include`, but the Rust pipeline accessors assemble several
#   kernels by PREPENDING generated header modules before compiling
#   (context_pipelines.rs / context_pipelines_helpers.rs):
#     * generated/color_matrices.wgsl   — the Oklab / Rec.2020<->sRGB mul_*
#                                          helpers (compile_with_matrices / _nr)
#     * generated/agx_coeffs.wgsl       — the AgX inset/outset matrices (agx only)
#     * generated/local_mask_wire.wgsl — the local mask composition wire constants
#     * generated/canvas_overlay.wgsl  — the overlay primitive tags + capacity
#   So validating a kernel that calls `mul_rec2020_to_srgb` standalone reports a
#   false "unknown identifier". To mirror the runtime concat without hard-coding
#   a per-kernel header map (which would drift from the Rust source), each kernel
#   is validated under a LADDER of header prefixes:
#       (a) standalone
#       (b) color_matrices + kernel
#       (c) color_matrices + agx_coeffs + kernel
#       (d) color_matrices + local_mask_wire + kernel
#       (e) present_chain + kernel (display histogram shares the display quantizer)
#       (f) color_matrices + present_chain + kernel (P3-to-scRGB presentation)
#       (g) canvas_overlay + kernel (canvas overlay surface)
#   A kernel PASSES if it validates under ANY rung (unused header helpers are
#   legal WGSL), and FAILS only if a genuine syntax/type error makes every rung
#   fail. The generated headers are themselves validated standalone (rung a).
#
# Usage:
#   src/scripts/check_wgsl.sh            # uses `naga` on PATH
#   NAGA=/path/to/naga src/scripts/check_wgsl.sh
#
# naga-cli install (CI): `cargo install naga-cli --locked`.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
WGSL_DIR="$REPO_ROOT/src/raw-pipeline/raw-gpu/src"
GEN_DIR="$WGSL_DIR/generated"

NAGA="${NAGA:-naga}"
if ! command -v "$NAGA" >/dev/null 2>&1; then
	echo "check_wgsl: naga not found (set NAGA=/path/to/naga or 'cargo install naga-cli --locked')" >&2
	exit 2
fi

COLOR_MATRICES="$GEN_DIR/color_matrices.wgsl"
AGX_COEFFS="$GEN_DIR/agx_coeffs.wgsl"
LOCAL_MASK_WIRE="$GEN_DIR/local_mask_wire.wgsl"
CANVAS_OVERLAY="$GEN_DIR/canvas_overlay.wgsl"
for f in "$COLOR_MATRICES" "$AGX_COEFFS" "$LOCAL_MASK_WIRE" "$CANVAS_OVERLAY"; do
	if [[ ! -f "$f" ]]; then
		echo "check_wgsl: generated header missing: $f (run tools/codegen.sh)" >&2
		exit 2
	fi
done

TMP="$(mktemp -d -t check-wgsl-XXXXXX)"
trap 'rm -rf "$TMP"' EXIT

# Validate one assembled module; returns 0 if naga accepts it. naga prints a
# WGSL diagnostic and exits non-zero on a parse/validation error; with only an
# input file (no output file) it performs validation only.
validate() {
	local src="$1"
	"$NAGA" "$src" >/dev/null 2>"$TMP/err"
}

fail=0
checked=0
# Every hand-written kernel plus the generated headers.
while IFS= read -r kernel; do
	checked=$((checked + 1))
	base="$(basename "$kernel")"
	assembled="$TMP/assembled.wgsl"

	# Mirror the runtime's explicit portable/native helper assembly. Validate
	# both subgroup widths as well as the portable module, independent of GPU.
	if [[ "$kernel" == "$WGSL_DIR/bm3d/"* && "$base" != "common.wgsl" && "$base" != "basis_uniform.wgsl" ]]; then
		shared=""
		portable=""
		native=""
		case "$base" in
		filter.wgsl | filter_helpers.wgsl | filter_portable.wgsl | filter_axes_subgroup.wgsl)
			module="filter.wgsl"
			shared="filter_helpers.wgsl"
			portable="filter_portable.wgsl"
			native="filter_axes_subgroup.wgsl"
			;;
		matching.wgsl | matching_portable.wgsl | matching_subgroup.wgsl)
			module="matching.wgsl"
			portable="matching_portable.wgsl"
			native="matching_subgroup.wgsl"
			;;
		scan_selected.wgsl | scan_selected_portable.wgsl | scan_subgroup.wgsl)
			module="scan_selected.wgsl"
			portable="scan_selected_portable.wgsl"
			native="scan_subgroup.wgsl"
			;;
		cache_hard.wgsl)
			module="cache_hard.wgsl"
			portable="cache_spectra_portable.wgsl"
			native="cache_subgroup.wgsl"
			;;
		cache_spectra.wgsl | cache_spectra_portable.wgsl | cache_subgroup.wgsl)
			module="cache_spectra.wgsl"
			portable="cache_spectra_portable.wgsl"
			native="cache_subgroup.wgsl"
			;;
		*) module="$base" ;;
		esac
		for variant in portable 32 64; do
			[[ "$variant" == portable || -n "$native" ]] || continue
			cat "$WGSL_DIR/bm3d/common.wgsl" "$WGSL_DIR/bm3d/basis_uniform.wgsl" >"$assembled"
			if [[ -n "$shared" ]]; then cat "$WGSL_DIR/bm3d/$shared" >>"$assembled"; fi
			if [[ "$variant" == portable ]]; then
				if [[ -n "$portable" ]]; then cat "$WGSL_DIR/bm3d/$portable" >>"$assembled"; fi
			else
				echo "const SUBGROUP_WIDTH: u32 = ${variant}u;" >>"$assembled"
				cat "$WGSL_DIR/bm3d/$native" >>"$assembled"
			fi
			cat "$WGSL_DIR/bm3d/$module" >>"$assembled"
			if validate "$assembled"; then
				echo "PASS  $base  (+bm3d/$variant)"
			else
				echo "FAIL  $base — BM3D $variant module does not validate:" >&2
				sed 's/^/    /' "$TMP/err" >&2
				fail=$((fail + 1))
			fi
		done
		continue
	fi

	if [[ "$base" == "basis_uniform.wgsl" ]]; then
		cat "$WGSL_DIR/bm3d/common.wgsl" "$kernel" >"$assembled"
		if validate "$assembled"; then echo "PASS  $base"; else
			fail=$((fail + 1))
			cat "$TMP/err" >&2
		fi
		continue
	fi

	# Display encode and Auto share libraries with the fused sRGB gamma + look
	# pass; validate each file inside the module gamma_look.rs assembles it into.
	look_module=()
	case "$base" in
	display_gamut_lib.wgsl | display_encode.wgsl)
		look_module=("$COLOR_MATRICES" "$WGSL_DIR/display_gamut_lib.wgsl" "$WGSL_DIR/display_encode.wgsl")
		;;
	auto_profile_curve_lib.wgsl | auto_profile_curve.wgsl)
		look_module=("$COLOR_MATRICES" "$WGSL_DIR/display_gamut_lib.wgsl" "$WGSL_DIR/auto_profile_curve_lib.wgsl" "$WGSL_DIR/auto_profile_curve.wgsl")
		;;
	residual_lut_lib.wgsl | residual_lut.wgsl)
		look_module=("$WGSL_DIR/residual_lut_lib.wgsl" "$WGSL_DIR/residual_lut.wgsl")
		;;
	gamma_look.wgsl)
		look_module=("$COLOR_MATRICES" "$WGSL_DIR/display_gamut_lib.wgsl" "$WGSL_DIR/auto_profile_curve_lib.wgsl" "$WGSL_DIR/residual_lut_lib.wgsl" "$WGSL_DIR/gamma_look.wgsl")
		;;
	esac
	if [[ ${#look_module[@]} -gt 0 ]]; then
		cat "${look_module[@]}" >"$assembled"
		if validate "$assembled"; then
			echo "PASS  $base  (+library module)"
		else
			echo "FAIL  $base — its assembled library module does not validate:" >&2
			sed 's/^/    /' "$TMP/err" >&2
			fail=$((fail + 1))
		fi
		continue
	fi

	# Rung (a): standalone.
	cp "$kernel" "$assembled"
	if validate "$assembled"; then
		echo "PASS  $base  (standalone)"
		continue
	fi

	# Rung (b): color_matrices + kernel.
	cat "$COLOR_MATRICES" "$kernel" >"$assembled"
	if validate "$assembled"; then
		echo "PASS  $base  (+color_matrices)"
		continue
	fi

	# Rung (c): color_matrices + agx_coeffs + kernel.
	cat "$COLOR_MATRICES" "$AGX_COEFFS" "$kernel" >"$assembled"
	if validate "$assembled"; then
		echo "PASS  $base  (+color_matrices+agx_coeffs)"
		continue
	fi

	# Rung (d): local adjustments share the generated mask wire layout.
	cat "$COLOR_MATRICES" "$LOCAL_MASK_WIRE" "$kernel" >"$assembled"
	if validate "$assembled"; then
		echo "PASS  $base  (+color_matrices+local_mask_wire)"
		continue
	fi

	# Rung (e): display histogram shares the present shader's quantization.
	cat "$WGSL_DIR/present_chain.wgsl" "$kernel" >"$assembled"
	if validate "$assembled"; then
		echo "PASS  $base  (+present_chain)"
		continue
	fi

	# Rung (f): float presentation shares the quantizer and core color matrices.
	cat "$COLOR_MATRICES" "$WGSL_DIR/present_chain.wgsl" "$kernel" >"$assembled"
	if validate "$assembled"; then
		echo "PASS  $base  (+color_matrices+present_chain)"
		continue
	fi

	# Rung (g): the overlay surface shares the generated primitive tags.
	cat "$CANVAS_OVERLAY" "$kernel" >"$assembled"
	if validate "$assembled"; then
		echo "PASS  $base  (+canvas_overlay)"
		continue
	fi

	# The Portra entry shares AgX's view functions and uniform layout.
	if [[ "$kernel" == "$WGSL_DIR/agx/portra400.wgsl" ]]; then
		cat "$COLOR_MATRICES" "$AGX_COEFFS" "$WGSL_DIR/agx.wgsl" \
			"$GEN_DIR/portra400.wgsl" "$kernel" >"$assembled"
		if validate "$assembled"; then
			echo "PASS  $base  (+agx+portra400 coefficients)"
			continue
		fi
	fi

	# Failed every rung — a real error. Show the richest-context diagnostic.
	echo "FAIL  $base — WGSL does not validate under any header prefix:" >&2
	sed 's/^/    /' "$TMP/err" >&2
	fail=$((fail + 1))
done < <(find "$WGSL_DIR" -type f -name '*.wgsl' | sort)

echo ""
echo "check_wgsl: $checked shader module(s) checked, $fail failure(s)"
[[ "$fail" -eq 0 ]]
