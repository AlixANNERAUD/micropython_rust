fn run() {
    let size = 300000;
    let prime = [];
    prime.pad(size, true);
    let count = 0;
    for number in 2..size {
        if prime[number] {
            count += 1;
            let multiple = number * number;
            while multiple < size {
                prime[multiple] = false;
                multiple += number;
            }
        }
    }
    report(count);
}
run();
