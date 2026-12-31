local function run()
    local size = 300000
    local prime = {}
    for number = 1, size do prime[number] = true end
    local count = 0
    for number = 2, size - 1 do
        if prime[number] then
            count = count + 1
            local multiple = number * number
            while multiple < size do
                prime[multiple] = false
                multiple = multiple + number
            end
        end
    end
    report(count)
end
run()
