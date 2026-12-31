# Runs a script file with CPython. Prints the result of the script and the time in milliseconds.
import sys, time
source = open(sys.argv[1]).read()
start = time.perf_counter()
exec(compile(source, "script", "exec"), {"report": lambda value: print(value, end=" ")})
print(f"{(time.perf_counter() - start) * 1000:.1f}")
