import module
import sys
import time

time.sleep_ms(25)
print(time.time(), time.ticks_ms(), sys.argv, sys.path, input("name: "))
