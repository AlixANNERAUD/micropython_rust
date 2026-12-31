def run():
    total = 0
    for number in range(2000000):
        total += number % 7
    report(total)


run()
