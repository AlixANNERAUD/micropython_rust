local function run()
    local total = 0
    for number = 0, 1999999 do total = total + number % 7 end
    report(total)
end
run()
