value = 2
print(host.run("result = value * 3"))
try:
    host.run("host.run('raise ValueError(value)')")
except ValueError as error:
    print(error)
host.run("raise SystemExit(3)")
