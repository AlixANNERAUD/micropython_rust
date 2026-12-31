import os

os.mkdir("data")
with open("data/a", "w") as file:
    file.write("text")
print(os.listdir(), list(os.ilistdir("data")), os.stat("data/a"), os.stat("data"))
for name in os.listdir("."):
    try:
        os.rename(name, name + "x")
        os.remove(name + "x")
    except OSError as error:
        print(error)
os.rmdir("data")
