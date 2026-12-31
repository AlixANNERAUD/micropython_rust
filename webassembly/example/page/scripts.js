// The scripts that the page offers.
export const scripts = {
  "Call a Rust function": `# \`page\` is a module in Rust. Its function moves the progress bar.
import page

total = 0
for number in range(100000):
    total += number % 7
    if number % 1000 == 999:
        page.progress((number + 1) / 100000)
print("The total is", total)
`,
  "Draw the Mandelbrot set": `import page

WIDTH, HEIGHT, STEPS = 64, 24, 60

for row in range(HEIGHT):
    line = ""
    for column in range(WIDTH):
        real = column / WIDTH * 3 - 2.2
        imaginary = row / HEIGHT * 2.4 - 1.2
        x = y = 0.0
        step = 0
        while step < STEPS and x * x + y * y < 4:
            x, y = x * x - y * y + real, 2 * x * y + imaginary
            step += 1
        line += " .:-=+*#%@"[step * 9 // STEPS]
    print(line)
    page.progress((row + 1) / HEIGHT)
`,
  "Calculate with large integers": `def factorial(number):
    return 1 if number < 2 else number * factorial(number - 1)

for number in (10, 25, 50):
    print(f"{number}! = {factorial(number)}")
print("2 ** 200 =", 2 ** 200)
`,
  "Use classes, generators and JSON": `import json
import math

class Circle:
    def __init__(self, radius):
        self.radius = radius

    @property
    def area(self):
        return math.pi * self.radius ** 2

def circles(count):
    for radius in range(1, count + 1):
        yield Circle(radius)

areas = {f"circle {circle.radius}": round(circle.area, 2) for circle in circles(3)}
text = json.dumps(areas)
print(text)
print(json.loads(text) == areas)
`,
  "Raise an exception": `def divide(number, divisor):
    return number / divisor

try:
    divide(1, 0)
except ZeroDivisionError as error:
    print("The script caught:", error)

divide(2, 0)
`,
  "Run without an end": `# The Rust program stops this script after 5 seconds. The button Stop also works.
count = 0
while True:
    count += 1
    if count % 1000000 == 0:
        print(count)
`,
};
