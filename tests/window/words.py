"""Every text of the window in every language: none is missing, none is left over, and each has the same parts in it.
It needs no window. By itself: python tests/window/words.py de"""
import html.parser
import json
import pathlib
import re
import sys

WINDOW = pathlib.Path(__file__).resolve().parents[2] / "src/window"


def string(t, i):
    """The JavaScript string that begins at i, and where it ends. In a template, ${...} becomes {0}, {1} and so on."""
    q, out, n, i, inner = t[i], "", 0, i + 1, []
    while t[i] != q:
        if t[i] == "\\":
            c = t[i + 1]
            if c == "u":
                m = re.match(r"u\{([0-9a-fA-F]+)\}|u([0-9a-fA-F]{4})", t[i + 1 :])
                out += chr(int(m[1] or m[2], 16))
                i += 1 + len(m[0])
                continue
            out += {"n": "\n", "t": "\t"}.get(c, c)
            i += 2
        elif q == "`" and t.startswith("${", i):
            start = i = i + 2
            depth = 1
            while depth:
                if t[i] in "'\"`":
                    i = string(t, i)[1]
                    continue
                depth += {"{": 1, "}": -1}.get(t[i], 0)
                i += 1
            inner.append(t[start : i - 1])
            out += "{%d}" % n
            n += 1
        else:
            out += t[i]
            i += 1
    return out, i + 1


def used(t):
    """What tr, word and many are called with."""
    found = []
    for m in re.finditer(r"(?<![\w.$])(?:(tr)(?=`)|(tr|word)\((?=['\"])|(many)\((?!\)))", t):
        i = m.end()
        if not m[3]:
            found.append(string(t, i)[0])
            continue
        depth, commas = 0, 0  # the number may be a whole expression
        while commas < 1 or depth:
            if t[i] in "'\"`":
                i = string(t, i)[1]
                continue
            depth += {"(": 1, "[": 1, "{": 1, ")": -1, "]": -1, "}": -1}.get(t[i], 0)
            commas += t[i] == "," and not depth
            i += 1
        for _ in range(2):
            while t[i] in " ,\n":
                i += 1
            if t[i] not in "'\"":
                found.append("many() needs two plain texts: " + t[m.start() : m.start() + 80])
                break
            text, i = string(t, i)
            found.append(text)
    return found


class Page(html.parser.HTMLParser):
    """The texts of index.html, as `still` in lang.js finds them."""

    found, off = (), 0

    def handle_starttag(self, tag, attrs):
        self.off = tag in ("script", "title", "style")
        self.found = [*self.found, *(v for k, v in attrs if k in ("title", "aria-label", "placeholder") and v)]

    def handle_endtag(self, tag):
        self.off = 0

    def handle_data(self, data):
        if not self.off and re.search(r"[^\W\d_]{2}", data):
            self.found = [*self.found, data.strip()]


def table(path, name):
    """One of the two tables in lang/XX.js. They are written as JSON."""
    return json.loads(re.search(name + r"\.\w+ = (\{.*?\n?\});", path.read_text(encoding="utf-8"), re.S)[1])


# A button in the squad's own column: the name may go where there is no room for it.
MAY_DROP = {"{0} code"}


def wrong(name):
    """What is not right in lang/NAME.js, and how many texts there are."""
    page, all, file = Page(), {}, WINDOW / f"lang/{name}.js"
    page.feed((WINDOW / "index.html").read_text(encoding="utf-8"))
    for key in page.found:
        all.setdefault(key, "index.html")
    for f in sorted(WINDOW.glob("*.js")):
        for key in used(re.sub(r"(?m)(^|\s)//.*", "", f.read_text(encoding="utf-8"))):
            all.setdefault(key, f.name)
    have, says = table(file, "WORDS"), table(file, "SAYS")
    parts = lambda text: sorted(set(re.findall(r"\{\d", text)))
    bad = [f"missing, from {where}: {key}" for key, where in all.items() if key not in have]
    bad += [f"not the same parts: {key} -> {to}" for key, to in [*have.items(), *says.items()] if parts(key) != parts(to) and key not in MAY_DROP]
    return bad + [f"not used any more: {key}" for key in have if key not in all], len(all)


def languages():
    return sorted(f.stem for f in (WINDOW / "lang").glob("*.js"))


if __name__ == "__main__":
    for name in sys.argv[1:] or languages():
        bad, n = wrong(name)
        print("\n".join([*bad, f"{name}: {n} texts, {len(bad)} wrong"]))
