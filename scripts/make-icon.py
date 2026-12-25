"""Gera assets/kplayer.ico a partir de assets/KPlayer.svg e imprime o símbolo em grade 24x24 para icons.rs."""
import re, pathlib
from PIL import Image, ImageDraw
A = pathlib.Path(__file__).resolve().parent.parent / "assets"
svg = (A / "KPlayer.svg").read_text(encoding="utf8")
tok = re.findall(r"[MLHVCQZ]|-?\d+(?:\.\d+)?", re.search(r'<path[^>]* d="([^"]+)"', svg)[1])
segs, i, cur, cmd = [], 0, (0, 0), ""
def take(n):
    global i
    v = [float(t) for t in tok[i:i + n]]; i += n; return v
while i < len(tok):
    if tok[i].isalpha(): cmd = tok[i]; i += 1
    if cmd == "Z": segs.append(("Z",)); continue
    if cmd in "ML": p = take(2); segs.append((cmd, *p))
    elif cmd == "H": p = [take(1)[0], cur[1]]; segs.append(("L", *p))
    elif cmd == "V": p = [cur[0], take(1)[0]]; segs.append(("L", *p))
    elif cmd == "C": c = take(6); p = c[4:]; segs.append(("C", *c))
    elif cmd == "Q":
        q = take(4); p = q[2:]
        c = [cur[k] + 2 / 3 * (q[k] - cur[k]) for k in (0, 1)] + [p[k] + 2 / 3 * (q[k] - p[k]) for k in (0, 1)]
        segs.append(("C", *c, *p))
    cur = tuple(p)
poly = []
for s in segs:
    if s[0] in "ML": poly.append(s[1:])
    elif s[0] == "C":
        a = poly[-1]
        for n in range(1, 33):
            t = n / 32; u = 1 - t
            poly.append(tuple(u**3 * a[k] + 3 * u * u * t * s[1 + k] + 3 * u * t * t * s[3 + k] + t**3 * s[5 + k] for k in (0, 1)))
xs, ys = [p[0] for p in poly], [p[1] for p in poly]
cx, cy, k = (min(xs) + max(xs)) / 2, (min(ys) + max(ys)) / 2, 24 / max(max(xs) - min(xs), max(ys) - min(ys))
def g(v): return " ".join(f"{(v[n] - (cy if n % 2 else cx)) * k + 12:.3f}" for n in range(len(v)))
print("".join(s[0] + g(s[1:]) if len(s) > 1 else "Z" for s in segs))
big = Image.new("RGBA", (2560, 2560)); d = ImageDraw.Draw(big)
d.rounded_rectangle((160, 160, 2400, 2400), 448, "#0c0c0c"); d.polygon([(x * 2, y * 2) for x, y in poly], "#fff")
S = [16, 20, 24, 32, 40, 48, 64, 128, 256]
ims = [big.resize((s, s), Image.LANCZOS) for s in S]
ims[-1].save(A / "kplayer.ico", sizes=[(s, s) for s in S], append_images=ims[:-1])
ims[-1].save(A / "icon-256.png")
