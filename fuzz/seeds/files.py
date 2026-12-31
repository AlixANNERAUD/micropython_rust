import io, json

with open("data.txt", "w") as file:
    json.dump([1, "two"], file)
    print(file.write("\nline\n"), file.tell())
with open("data.txt", "r+b") as file:
    data = bytearray(4)
    print(file.readinto(data), data, file.seek(-3, 2), file.readline(), file.seek(0))
    print([line for line in file], file.readlines(), file.read(5))
file = io.open("data.txt", mode="a+", encoding="utf-8")
file.flush()
file.close()
try:
    file.read()
except OSError as error:
    print(error)
