#!/usr/bin/env bash
# BIMObras: regenera TODOS os ícones do app a partir de um SVG, num Mac sem rsvg, ImageMagick nem Inkscape. Usa o Chrome
# para desenhar o SVG (headless, fundo transparente), o sips para reduzir, o iconutil para o .icns e um pouco de Python
# (só a biblioteca padrão) para o .ico.
#
#   packaging/obras/icones.sh [arquivo.svg] [pasta]
#
# A fonte única do ícone é assets/app-icon/bimcraft.svg: sem argumentos, o script regenera tudo a partir dela. Com outro SVG,
# ele vira a fonte (é copiado para lá). A pasta é assets/app-icon quando não é dada; dê outra (uma pasta temporária) para
# ver o resultado antes de aplicar.
# Escreve, com os nomes que o código e os instaladores já leem:
#   bimcraft.svg                 o próprio SVG, a fonte (o README e o Linux usam)
#   bimcraft-1024.png, -256, -64 o ícone em PNG (o -256 é o da janela, `apps/bimcraft/src/main.rs`)
#   bimcraft-macos-1024.png      o do Mac, na grade da Apple: corpo de 824 px numa tela de 1024
#   bimcraft.icns                o do app do Mac (packaging/macos/package.sh), do 16 ao 1024, com os @2x
#   bimcraft.ico                 o do Windows (o bimcraft.exe, pelo apps/bimcraft/build.rs, e o instalador): 16 a 256 px
#   hicolor/<n>x<n>/apps/…png    os do Linux (16 a 512) e hicolor/scalable/apps/…svg
# A página inicial e a tela de entrada mostram o bimcraft-256.png (`brand::icone` em crates/ui-egui/src/brand.rs).
#
# O Chrome pode ser outro: CHROME=/caminho/do/chrome packaging/obras/icones.sh …
set -euo pipefail

if [ $# -gt 2 ] || [ "${1:-}" = "-h" ] || [ "${1:-}" = "--help" ]; then
  sed -n '2,20p' "$0"
  exit 2
fi
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
SVG="${1:-$ROOT/assets/app-icon/bimcraft.svg}"
OUT="${2:-$ROOT/assets/app-icon}"
CHROME="${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}"
# O nome que os ícones do Linux levam (o do .desktop do original, que o Linux ainda usa).
ID="io.github.ipedrax.bimcraft"

[ -f "$SVG" ] || { echo "erro: não achei o SVG $SVG" >&2; exit 1; }
[ -x "$CHROME" ] || { echo "erro: não achei o Chrome em $CHROME (defina CHROME)" >&2; exit 1; }
for tool in sips iconutil python3 base64; do
  command -v "$tool" >/dev/null || { echo "erro: falta $tool (este script é para o Mac)" >&2; exit 1; }
done
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
DATA="$(base64 -i "$SVG" | tr -d '\n')"

# desenha <tela> <corpo> <saída.png>: o SVG com <corpo> px de lado, no centro de uma tela quadrada de <tela> px, transparente.
desenha() {
  local tela="$1" corpo="$2" saida="$3" margem
  margem=$(((tela - corpo) / 2))
  cat >"$WORK/pagina.html" <<EOF
<!doctype html><html><head><style>
html,body{margin:0;padding:0;background:transparent;overflow:hidden}
img{display:block;width:${corpo}px;height:${corpo}px;margin:${margem}px}
</style></head><body><img src="data:image/svg+xml;base64,${DATA}"></body></html>
EOF
  # Um perfil só deste script, para não mexer no Chrome que estiver aberto.
  "$CHROME" --headless=new --user-data-dir="$WORK/perfil" --no-first-run --disable-gpu --hide-scrollbars \
    --force-device-scale-factor=1 --default-background-color=00000000 --window-size="$tela,$tela" \
    --screenshot="$saida" "file://$WORK/pagina.html" >/dev/null 2>&1
  [ -s "$saida" ] || { echo "erro: o Chrome não desenhou $saida" >&2; exit 1; }
}

# Cada tamanho desenhado do vetor, não reduzido de um grande: os pequenos saem nítidos.
for n in 16 24 32 48 64 128 256 512 1024; do
  desenha "$n" "$n" "$WORK/$n.png"
done
# O SVG pode já ser o da pasta (a fonte única): então não há o que copiar.
[ "$SVG" -ef "$OUT/bimcraft.svg" ] || cp "$SVG" "$OUT/bimcraft.svg"
for n in 1024 256 64; do
  cp "$WORK/$n.png" "$OUT/bimcraft-$n.png"
done

# O Mac: corpo de 824 px na tela de 1024, como o packaging/icons.sh do original (o desenho cheio iria a 960, então ele
# encolhe para 1024 × 824 / 960 = 878 px).
desenha 1024 878 "$OUT/bimcraft-macos-1024.png"
SET="$WORK/BIMObras.iconset"
mkdir -p "$SET"
for n in 16 32 128 256 512; do
  sips -z "$n" "$n" "$OUT/bimcraft-macos-1024.png" --out "$SET/icon_${n}x${n}.png" >/dev/null
  sips -z $((n * 2)) $((n * 2)) "$OUT/bimcraft-macos-1024.png" --out "$SET/icon_${n}x${n}@2x.png" >/dev/null
done
iconutil -c icns "$SET" -o "$OUT/bimcraft.icns"

# O Windows: um .ico com os PNG de 16 a 256 px dentro (o Windows lê PNG num .ico desde o Vista).
python3 - "$OUT/bimcraft.ico" "$WORK" <<'EOF'
import struct, sys
saida, pasta = sys.argv[1], sys.argv[2]
tamanhos = [16, 24, 32, 48, 64, 128, 256]
imagens = [open(f"{pasta}/{n}.png", "rb").read() for n in tamanhos]
cabeca = struct.pack("<HHH", 0, 1, len(imagens))
onde = 6 + 16 * len(imagens)
entradas, dados = b"", b""
for n, png in zip(tamanhos, imagens):
    lado = 0 if n >= 256 else n  # 0 quer dizer 256
    entradas += struct.pack("<BBBBHHII", lado, lado, 0, 0, 1, 32, len(png), onde + len(dados))
    dados += png
with open(saida, "wb") as f:
    f.write(cabeca + entradas + dados)
EOF

# O Linux (que ainda não é alvo do BIMObras, mas tem os seus no mesmo lugar).
for n in 16 24 32 48 64 128 256 512; do
  mkdir -p "$OUT/hicolor/${n}x${n}/apps"
  cp "$WORK/$n.png" "$OUT/hicolor/${n}x${n}/apps/$ID.png"
done
mkdir -p "$OUT/hicolor/scalable/apps"
cp "$SVG" "$OUT/hicolor/scalable/apps/$ID.svg"

echo "ícones escritos em $OUT"
