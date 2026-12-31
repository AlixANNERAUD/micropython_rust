import os
import random

random.seed(os.urandom(1)[0])
print(random.randrange(1, 9, 2), random.randint(-5, 5), random.choice("abc"))
print(random.getrandbits(32), random.uniform(1, 2), random.random())
print(os.getenv("SCRIPT"), os.getenv("MISSING", 1))
