fn mean(values) {
    let total = 0;
    for value in values {
        total += value;
    }
    total / values.len()
}
let readings = [20, 22, 19, 25];
let highest = 0;
for value in readings {
    if value > highest { highest = value; }
}
let result = #{max: highest};
show(mean(readings), result.max);
