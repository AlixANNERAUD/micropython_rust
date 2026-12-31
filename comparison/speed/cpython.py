# Runs a script file with CPython. Prints the result of the script and the time in milliseconds.
import sys
import time
from pathlib import Path

source = Path(sys.argv[1]).read_text()
start = time.perf_counter()
exec(  # noqa: S102 The script is ours.
    compile(source, "script", "exec"),
    {"report": lambda value: print(value, end=" ")},
)
print(f"{(time.perf_counter() - start) * 1000:.1f}")
