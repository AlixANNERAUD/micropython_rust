import re

kept = []


def replace(match):
    kept.append(match)
    return re.sub("b", "", match.group(0))


p = re.compile("(a|b)+?[^c-e\\d]*(?:x|y)?$")
m = p.search("--abz9x", 1)
if m:
    print(m.groups(), m.span(1), m.start(), m.end())
print(re.sub("(a.)", replace, "zabac"), re.sub("(a)(b)", "\\2\\g<1>", "abab", 1))
print([m.group(1) for m in kept], re.compile("[,;] *").split("a, b;c", 1))
for pattern in ("[a-", "(a", "a)", "*", "(a*)*", "[\\w-]+@", "é.", "\\"):
    try:
        print(re.match(pattern, "aaé@"))
        print(re.match(pattern, b"aa\xff@"))
    except (ValueError, RuntimeError) as error:
        print(error)
