import ast, sys
src = open(sys.argv[1]).read()
tree = ast.parse(src)
d = ast.literal_eval(tree.body[-1].value)
items = sorted(d.items())
out = ["//! Symbol-font code points to Unicode, generated from mammoth's dingbats.py",
       "//! (originally from <https://github.com/mwilliamson/dingbat-to-unicode>).",
       "//! Regenerate rather than edit by hand.", "",
       "/// Sorted by (font, code point) for binary search.",
       "pub(crate) static DINGBATS: &[(&str, u32, u32)] = &["]
for (font, cp), uni in items:
    out.append(f"    ({font!r}, {cp}, {uni}),".replace("'", '"'))
out.append("];")
out.append("""
pub(crate) fn lookup(font: &str, code_point: u32) -> Option<u32> {
    DINGBATS
        .binary_search_by(|(f, cp, _)| (*f, *cp).cmp(&(font, code_point)))
        .ok()
        .map(|index| DINGBATS[index].2)
}""")
open(sys.argv[2], "w").write("\n".join(out) + "\n")
print(len(items))
