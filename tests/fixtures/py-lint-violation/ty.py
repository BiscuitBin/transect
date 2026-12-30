# Positive control for just py-ty: incompatible assignment must keep failing.
x: int = "a"


def needs_integer(value: int) -> int:
    return value


# Positive control for just py-ty: wrong argument type must keep failing.
needs_integer("a")
