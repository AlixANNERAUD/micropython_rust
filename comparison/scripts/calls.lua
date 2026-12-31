local function fibonacci(number)
    if number < 2 then return number end
    return fibonacci(number - 1) + fibonacci(number - 2)
end
report(fibonacci(27))
