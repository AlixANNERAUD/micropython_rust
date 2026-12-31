import hashlib
from heapq import *


class Item:
    def __lt__(self, other):
        heap.append(heap.pop())
        return True


heap = [5, 3, 8, 1]
heapify(heap)
heappush(heap, 2)
print(heappop(heap), heap)
heap = [Item(), Item(), Item()]
for call in (heapify, heappop):
    try:
        call(heap)
    except (RuntimeError, TypeError) as error:
        print(error)
h = hashlib.sha256(b"abc")
h.update("text" * 40)
print(h.digest())
