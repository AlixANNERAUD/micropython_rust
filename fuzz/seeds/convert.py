class Value:
    def __str__(self):
        return "text"

    def __repr__(self):
        return host.name

    def __len__(self):
        return 2

    def __getitem__(self, index):
        return [index, 1.5][index]

    def __setitem__(self, index, value):
        self.last = value

    def __iter__(self):
        yield "a"
        yield b"b"


for value in (
    None,
    True,
    -1,
    2.5,
    1 << 70,
    "text",
    b"bytes",
    [1, [2]],
    (),
    {1: 2},
    {3},
    Value(),
):
    try:
        host.convert(value)
    except Exception as error:
        print(repr(error))
