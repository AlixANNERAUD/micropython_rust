def run():
    size = 300000
    prime = [True] * size
    count = 0
    for number in range(2, size):
        if prime[number]:
            count += 1
            multiple = number * number
            while multiple < size:
                prime[multiple] = False
                multiple += number
    report(count)


run()
