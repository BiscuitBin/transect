# Positive control for just py-pyright: incompatible assignment must keep failing.
x: int = "a"


def needs_integer(value: int) -> int:
    return value


# Positive control for just py-pyright: wrong argument type must keep failing.
needs_integer("a")
