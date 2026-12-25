#!/usr/bin/env bash
# Roda kplayer-compat sobre samples/ em 4 processos paralelos. Uso: compat.sh [--sw]
cd "$(dirname "$0")/.." || exit 1
cargo build --release -q -p kplayer-compat || exit 1
T=$(mktemp -d)
mapfile -t F < <(find samples -maxdepth 1 -type f | sort | grep -vE '\.(srt|vtt|smi|sub|ass|ssa|txt)$')
for n in 0 1 2 3; do
  L=(); for i in "${!F[@]}"; do [ $((i%4)) = $n ] && L+=("${F[$i]}"); done
  timeout 55 target/release/kplayer-compat.exe $1 vendor/libmpv/libmpv-2.dll "${L[@]}" > "$T/$n" 2>&1 &
done; wait
echo "| Arquivo | Resultado | Vídeo | Formato | Decodificação | Áudio |"; echo "|---|---|---|---|---|---|"
sort "$T"/*; rm -r "$T"
