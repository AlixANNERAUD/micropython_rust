fn run() {
    let total = 0;
    for number in 0..2000000 { total += number % 7; }
    report(total);
}
run();
