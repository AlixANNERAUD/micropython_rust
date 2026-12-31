#!/usr/bin/env bash
# Prints two Markdown tables: the flash, static RAM, heap and stack of a small script, and the
# flash cost of each feature. The programs are in `emulation/`, and the heap and stack searches run
# in QEMU. The Xtensa rows need `mise run install-esp` and the Espressif QEMU
# (`qemu-system-xtensa`); without them, the script leaves these rows out.
#
# MEASURE_JOBS: the number of builds that run at the same time (default 4).
# ESP_EXPORT, ESP_TOOLCHAIN: as for the task `cross-esp32s3`.
set -euo pipefail
cd "$(dirname "$0")/../emulation"

features=(import files float big-integers json math time sys input extended-language extended-methods random environment dynamic-modules bytecode struct collections asyncio array binascii hashlib heapq re interactive socket)
all=$(IFS=,; echo "${features[*]}")
# The features of the reference build of the specification.
reference=import,float,json,math,time,sys
targets=(thumbv7em-none-eabihf)
esp_export=${ESP_EXPORT:-$HOME/export-esp.sh}
if [ -f "$esp_export" ] && qemu-system-xtensa --version >/dev/null 2>&1; then
  targets+=(xtensa-esp32s3-none-elf)
else
  echo "No Espressif toolchain or QEMU: no Xtensa rows." >&2
fi
output=$PWD/../target/measure

# cargo_for <build|run> <target> <name of the build> <features> <other arguments>...
cargo_for() {
  local command=$1 target=$2 name=$3 list=$4
  shift 4
  local options=(--release --quiet --target "$target" --no-default-features --features "$list")
  # One target directory for each configuration: the builds can then run at the same time.
  if [[ $target == xtensa* ]]; then
    (
      . "$esp_export"
      export RUSTUP_TOOLCHAIN=${ESP_TOOLCHAIN:-esp}
      export CC_xtensa_esp32s3_none_elf=xtensa-esp32s3-elf-gcc
      export AR_xtensa_esp32s3_none_elf=xtensa-esp32s3-elf-ar
      CARGO_TARGET_DIR="$output/$target/$name" mbx "$command" "${options[@]}" -Zbuild-std=core "$@"
    )
  else
    CARGO_TARGET_DIR="$output/$target/$name" cargo "$command" "${options[@]}" "$@"
  fi
}
export -f cargo_for
export output esp_export

{
  for target in "${targets[@]}"; do
    echo "$target none '' --bin size --bin measure --bin empty --bin feature_cost"
    echo "$target reference $reference --bin size --bin measure"
    echo "$target all $all --bin size --bin measure"
    for feature in "${features[@]}"; do
      bins="--bin feature_cost"
      [ "$feature" = import ] && bins="$bins --bin size --bin measure"
      echo "$target $feature $feature $bins"
    done
  done
} | xargs -d '\n' -P "${MEASURE_JOBS:-4}" -I{} bash -c 'set -euo pipefail; eval "cargo_for build {}"'

# size_of <target> <name> <program>: flash and static RAM, in bytes.
size_of() {
  local size=arm-none-eabi-size
  [[ $1 == xtensa* ]] && size=xtensa-esp32s3-elf-size
  (
    [[ $1 == xtensa* ]] && . "$esp_export"
    "$size" "$output/$1/$2/$1/release/$3" | awk 'NR == 2 { print $1 + $2, $2 + $3 }'
  )
}

echo "| Target | Features | Flash | Static RAM | Heap | Stack | Smallest \`Limits::stack\` |"
echo "| --- | --- | --- | --- | --- | --- | --- |"
for target in "${targets[@]}"; do
  sizes=$(size_of "$target" none empty)
  read -r flash ram <<<"$sizes"
  echo "| $target | no interpreter | $flash | $ram | | | |"
  for name in none import reference all; do
    case $name in
      none) list= ;;
      import) list=import ;;
      reference) list=$reference ;;
      all) list=$all ;;
    esac
    sizes=$(size_of "$target" "$name" size)
    read -r flash ram <<<"$sizes"
    log=$(cargo_for run "$target" "$name" "$list" --bin measure 2>&1) &&
      result=$(grep -o 'heap=.*' <<<"$log") || { echo "$log" >&2; exit 1; }
    read -r heap stack limit <<<"$(sed 's/[a-z]*=//g' <<<"$result")"
    label=$name
    [ "$name" = none ] && label="no feature"
    [ "$name" = reference ] && label="${reference//,/, }"
    [ "$name" = all ] && label="all features"
    echo "| $target | $label | $flash | $ram | $heap | $stack | $limit |"
  done
done

echo
echo "The rows with \`import\` run a script that imports a module of 66 lines from the host. Their"
echo "additional heap comes from this module, not from the feature. Their flash also contains its source,"
echo "$(wc -c <src/module.py) bytes."
echo
echo "Flash of each feature, with the same script and no module in each build:"
echo
echo "| Feature |$(printf ' %s |' "${targets[@]}")"
echo "| --- |$(printf ' --- |%.0s' "${targets[@]}")"
for feature in "${features[@]}"; do
  row="| \`$feature\` |"
  for target in "${targets[@]}"; do
    sizes=$(size_of "$target" none feature_cost)
    read -r base _ <<<"$sizes"
    sizes=$(size_of "$target" "$feature" feature_cost)
    read -r flash _ <<<"$sizes"
    row="$row +$((flash - base)) |"
  done
  echo "$row"
done
