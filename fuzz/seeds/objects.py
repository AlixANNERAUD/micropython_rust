t = host.thing(3)
with t as u:
    for x in u:
        break
with host.thing(1):
    raise ValueError
method = t.number
print(t, method(), t.size, t.apply(lambda o: o.number()), t in {t: 1})
print(next(t), 3 in t, sum(host.thing(4)))
try:
    t.apply(t.apply)
except TypeError:
    pass
