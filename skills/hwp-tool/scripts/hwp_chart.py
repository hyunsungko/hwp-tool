import os
import re
import tempfile

PALETTE = ["#2F4C8F", "#C55A11", "#6B8E23", "#8C96A8", "#B8860B", "#4F81BD"]
FONT = "Malgun Gothic"
BASE = "#C00000"


def parse(spec):
    c = {"type": "bar", "series": [], "lines": [], "width_mm": 150, "height_mm": 60, "labels": True}
    for raw in spec.splitlines():
        if ":" not in raw:
            continue
        k, v = raw.split(":", 1)
        k, v = k.strip().lower(), v.strip()
        if k in ("type", "종류"):
            c["type"] = {"막대": "bar", "꺾은선": "line", "가로막대": "barh"}.get(v, v)
        elif k in ("title", "제목"):
            c["title"] = v
        elif k in ("x", "가로"):
            c["x"] = [re.sub(r"\s*~\s*", "~", t.strip()) for t in v.split(",")]
        elif k in ("y", "세로", "값"):
            name, vals = (v.split("=", 1) if "=" in v else ("", v))
            c["series"].append((name.strip(), [float(t.replace(",", "")) for t in re.split(r"[,\s]+", vals.strip()) if t]))
        elif k in ("xlabel", "가로이름"):
            c["xlabel"] = v
        elif k in ("ylabel", "세로이름"):
            c["ylabel"] = v
        elif k in ("line", "기준선"):
            at, _, label = v.partition("|")
            c["lines"].append((re.sub(r"\s*~\s*", "~", at.strip()), label.strip()))
        elif k in ("width_mm", "폭"):
            c["width_mm"] = float(v)
        elif k in ("height_mm", "높이"):
            c["height_mm"] = float(v)
        elif k in ("labels", "값표시"):
            c["labels"] = v.lower() not in ("no", "false", "0", "아니오", "끔")
    for raw in spec.splitlines():
        if ":" not in raw and "," in raw and "x" not in c:
            c["x"] = [t.strip() for t in raw.split(",")]
    if not c["series"] or not c.get("x"):
        raise ValueError("차트에는 x(가로 이름)와 y(값)가 있어야 합니다")
    return c


def render(c, out_png, palette=None):
    palette = palette or PALETTE
    import matplotlib
    matplotlib.use("Agg")
    import matplotlib.pyplot as plt
    plt.rcParams.update({"font.family": FONT, "font.size": 9, "axes.unicode_minus": False})
    fig, ax = plt.subplots(figsize=(c["width_mm"] / 25.4, c["height_mm"] / 25.4), dpi=200)
    xs = list(range(len(c["x"])))
    n = len(c["series"])
    for k, (name, ys) in enumerate(c["series"]):
        col = palette[k % len(palette)]
        if c["type"] == "line":
            ax.plot(xs, ys, marker="o", color=col, linewidth=1.8, label=name or None)
            pts = [(x, y) for x, y in zip(xs, ys)]
        else:
            w = 0.6 / n
            off = [x - 0.3 + w * (k + 0.5) for x in xs]
            ax.bar(off, ys, width=w * 0.92, color=col, label=name or None)
            pts = list(zip(off, ys))
        if c["labels"]:
            top = max(max(s[1]) for s in c["series"]) or 1
            for x, y in pts:
                ax.text(x, y + top * 0.015, f"{y:g}", ha="center", va="bottom", fontsize=8, color="#333333")
    top = max(max(s[1]) for s in c["series"]) or 1
    ax.set_ylim(0, top * 1.3)
    for at, label in c["lines"]:
        if at in c["x"]:
            x = c["x"].index(at) - 0.5
            ax.axvline(x, color=BASE, linestyle="--", linewidth=1.2)
            if label:
                ax.text(x - 0.08, ax.get_ylim()[1] * 0.98, label, color=BASE, ha="right", va="top", fontsize=8.5, bbox={"facecolor": "white", "edgecolor": "none", "pad": 1.5})
        else:
            y = float(at.replace(",", ""))
            ax.axhline(y, color=BASE, linestyle="--", linewidth=1.2)
            if label:
                ax.text(len(xs) - 0.5, y, label, color=BASE, ha="right", va="bottom", fontsize=8.5)
    ax.set_xticks(xs)
    ax.set_xticklabels(c["x"])
    for side in ("top", "right"):
        ax.spines[side].set_visible(False)
    ax.spines["left"].set_color("#999999")
    ax.spines["bottom"].set_color("#999999")
    ax.tick_params(colors="#333333", length=0)
    ax.grid(axis="y", color="#E5E5E5", linewidth=0.6)
    ax.set_axisbelow(True)
    if c.get("xlabel"):
        ax.set_xlabel(c["xlabel"], color="#333333")
    if c.get("ylabel"):
        ax.set_ylabel(c["ylabel"], color="#333333")
    if n > 1 or any(s[0] for s in c["series"]):
        ax.legend(frameon=False, fontsize=8.5)
    fig.tight_layout()
    fig.savefig(out_png)
    plt.close(fig)
    return out_png


def render_block(spec, base_dir=".", palette=None):
    c = parse(spec)
    out = os.path.join(tempfile.mkdtemp(prefix="hwpchart_"), "chart.png")
    render(c, out, palette)
    return out, c.get("title", ""), c["width_mm"]


if __name__ == "__main__":
    import sys
    src = open(sys.argv[1], encoding="utf-8").read()
    print(render(parse(src), sys.argv[2]))
